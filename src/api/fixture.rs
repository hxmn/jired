//! Recorded-fixture client [M1.12].
//!
//! Replays a directory of scrubbed API responses so the whole CLI can be
//! exercised end to end without a server. Writes are not sent anywhere: they
//! are journaled (so tests can assert the *exact* request bodies, which is how
//! byte-identical lossy round-tripping is verified) and applied to an in-memory
//! copy of the fixture so a later read reflects them.
//!
//! Set `JIRED_FIXTURES=<dir>` to activate it for any command.

use crate::api::client::{
    Agile, ApiSpec, Catalog, Directory, Filters, Issues, Permissions, Projects, Roles, Screens,
    SearchPage, SearchQuery, Server, SpecModule, UserScope, Users,
};
use crate::api::model::*;
use crate::api::normalize::{self, FieldMap};
use crate::api::{Deployment, Markup};
use crate::error::{JiredError, Result};

/// Where a late write waits on the issue it is for; see `late.json`.
const LATE: &str = "_fixture_late";

/// Where the "server" keeps an issue's web links. Not where a real issue
/// payload has them — it has none — so every read of the issue strips it.
const REMOTE: &str = "_fixture_remotelinks";

/// An issue as the server would send it: without the fixture's own storage,
/// and with its `created` and `updated` rendered in the profile's zone.
///
/// A live Jira renders every timestamp in the zone it reads a JQL date in,
/// and jired learns that zone from what it renders. The committed fixtures
/// spell their stamps in more than one zone, and a test's own edit in `Z`, so
/// served as written they told jired a zone the fixture did not read in.
fn served(v: &Value, zone: chrono::FixedOffset) -> Value {
    let mut v = v.clone();
    if let Value::Object(map) = &mut v {
        map.remove(REMOTE);
    }
    for field in ["created", "updated"] {
        let Some(stamp) = v.pointer_mut(&format!("/fields/{field}")) else {
            continue;
        };
        if let Some(at) = stamp.as_str().and_then(parse_timestamp) {
            *stamp = json!(at
                .with_timezone(&zone)
                .format("%Y-%m-%dT%H:%M:%S%.3f%z")
                .to_string());
        }
    }
    v
}

/// What Smart Checklist stores for the text it is given, as far as a live
/// instance has shown it: a detail line is `> ` and the rest of that line, so
/// `>> text` — to the plugin a nested quote — comes back as `> > text`. And a
/// bare `[…]` ahead of an item's text is the name of a custom status; this
/// "instance" has none configured, so the plugin drops it, which is what took
/// the date off `- [03.11 18:00] Check the release` on a live one.
fn plugin_text(text: &str) -> String {
    text.lines()
        .map(|line| match line.trim_start().strip_prefix('>') {
            Some(rest) => format!("> {}\n", rest.trim_start()),
            None => format!("{}\n", without_custom_status(line)),
        })
        .collect()
}

fn without_custom_status(line: &str) -> String {
    let item = line
        .split_at_checked(2)
        .filter(|(marker, _)| matches!(marker.as_bytes(), [b'-' | b'+' | b'~' | b'x', b' ']));
    let Some((marker, text)) = item else {
        return line.to_string();
    };
    let status = text
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .filter(|(_, after)| after.starts_with(' ') && !after.trim().is_empty());
    match status {
        Some((_, after)) => format!("{marker}{}", after.trim_start()),
        None => line.to_string(),
    }
}

/// Every fixture failure points back at the directory that produced it.
///
/// `JIRED_FIXTURES` is how the end-to-end suite runs offline and how a bug can
/// be reproduced from a recording, in a build with the `fixtures` feature —
/// never in one `cargo install` makes. Its errors have to be as legible as any
/// other.
const FIXTURE_HINT: &str = "the fixture directory in JIRED_FIXTURES is incomplete; \
                            re-record it with `jired-record`, or unset the variable \
                            to talk to a real server";
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One recorded write, in the order it was attempted.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RecordedCall {
    pub method: String,
    pub path: String,
    pub body: Value,
}

pub struct FixtureClient {
    dir: PathBuf,
    deployment: Deployment,
    field_map: FieldMap,
    /// Issue payloads by key, mutated by recorded writes.
    issues: Mutex<BTreeMap<String, Value>>,
    calls: Mutex<Vec<RecordedCall>>,
    /// Scripted failures: `"PUT /rest/api/3/issue/PROJ-1" -> error`.
    faults: BTreeMap<String, FixtureFault>,
    /// Writes the "server" accepts and does not act on: `"PUT /issue/DC-77"`.
    ///
    /// The failure `faults.json` cannot express, and the one that cost a user
    /// their edit: Jira answers 204 to a payload it has no intention of
    /// applying — a sub-task's `parent` on Data Center, a sub-task in a board
    /// move — and nothing in the response says so.
    ignored: std::collections::BTreeSet<String>,
    /// Writes the "server" applies only some reads later: `"PUT /issue/DC-77/
    /// properties/…" -> 2` shows from the third read of the issue on.
    ///
    /// Smart Checklist takes its property up on its own schedule — a minute,
    /// on the instance that reported it — and a push that re-read once called
    /// the write unapplied. Counted in reads rather than seconds, so a test
    /// waits only as long as jired's own back-off does.
    late: BTreeMap<String, u64>,
    next_id: Mutex<u64>,
    /// Calls answered so far per fault with an `after`.
    answered: Mutex<BTreeMap<String, usize>>,
    /// `search-page.json`'s `{"max": N}`: the most issues a search page
    /// holds, as a server that clamps `maxResults` answers.
    page_size: Option<usize>,
    /// `profile-zone.json`'s `{"offset": "-08:00"}`: the zone the profile
    /// asking is in, which a live Jira reads a JQL date literal in. UTC when
    /// absent, which is where every committed fixture's timestamps are.
    zone: chrono::FixedOffset,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct FixtureFault {
    pub kind: String,
    pub message: String,
    /// The server does the work and the answer never arrives: a timeout, or a
    /// proxy's 502, after Jira has acted. Only the create call honours it,
    /// since that is the one a push has to reconcile.
    #[serde(default)]
    pub lost: bool,
    /// Answer this many calls first, then fail: the network dropping part
    /// way through a walk of pages.
    #[serde(default)]
    pub after: usize,
}

impl FixtureClient {
    pub fn open(dir: &Path, deployment: Deployment) -> Result<Self> {
        if !dir.is_dir() {
            return Err(JiredError::usage(format!(
                "fixture directory {} does not exist",
                dir.display()
            )));
        }
        let fields: Vec<FieldMeta> = read_json(dir, "fields.json")
            .map(|v| serde_json::from_value(v).unwrap_or_default())
            .unwrap_or_default();

        let mut issues = BTreeMap::new();
        for value in read_json(dir, "issues.json")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
        {
            if let Some(key) = value.get("key").and_then(Value::as_str) {
                issues.insert(key.to_string(), value.clone());
            }
        }
        let issue_dir = dir.join("issue");
        if issue_dir.is_dir() {
            for entry in std::fs::read_dir(&issue_dir)?.flatten() {
                let text = std::fs::read_to_string(entry.path())?;
                let value: Value = serde_json::from_str(&text)
                    .map_err(|e| JiredError::usage(format!("{}: {e}", entry.path().display())))?;
                if let Some(key) = value.get("key").and_then(Value::as_str) {
                    issues.insert(key.to_string(), value);
                }
            }
        }

        let faults = read_json(dir, "faults.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let ignored = read_json(dir, "ignored.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let late = read_json(dir, "late.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();

        // Past every id the "server" already holds, as a real counter would
        // be: each `jired` is a new process, and starting from the same number
        // every time gave the second issue created in a test the first one's
        // key.
        let first_id = issues
            .values()
            .filter_map(|v| v.get("id").and_then(Value::as_str))
            .filter_map(|id| id.parse::<u64>().ok())
            .chain(
                issues
                    .values()
                    .filter_map(|v| v.get(REMOTE).and_then(Value::as_array))
                    .flatten()
                    .filter_map(|l| l.get("id").and_then(Value::as_u64)),
            )
            // Filters and their shares draw on the same counter, and outlive
            // the process that made them just as issues do.
            .chain(
                read_json(dir, "filters.json")
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|f| {
                        let shares = f["sharePermissions"].as_array().cloned();
                        std::iter::once(f.clone()).chain(shares.unwrap_or_default())
                    })
                    .filter_map(|v| v.get("id").map(id_text))
                    .filter_map(|id| id.parse::<u64>().ok()),
            )
            .max()
            .unwrap_or(0)
            .max(90000);
        Ok(Self {
            dir: dir.to_path_buf(),
            deployment,
            field_map: FieldMap::from_meta(&fields),
            issues: Mutex::new(issues),
            calls: Mutex::new(Vec::new()),
            faults,
            ignored,
            late,
            next_id: Mutex::new(first_id),
            answered: Mutex::new(BTreeMap::new()),
            page_size: read_json(dir, "search-page.json")
                .and_then(|v| v.get("max").and_then(Value::as_u64))
                .map(|n| n as usize),
            zone: read_json(dir, "profile-zone.json")
                .and_then(|v| v.get("offset").and_then(Value::as_str).map(str::to_string))
                .and_then(|o| o.parse().ok())
                .unwrap_or_else(|| chrono::FixedOffset::east_opt(0).expect("zero is an offset")),
        })
    }

    pub fn calls(&self) -> Vec<RecordedCall> {
        self.calls.lock().expect("fixture lock").clone()
    }

    fn record(&self, method: &str, path: &str, body: Value) -> Result<()> {
        self.calls.lock().expect("fixture lock").push(RecordedCall {
            method: method.to_string(),
            path: path.to_string(),
            body,
        });
        // Journaling to disk lets an end-to-end test inspect the calls a
        // separate `jired` process made.
        if let Ok(journal) = std::env::var("JIRED_FIXTURE_JOURNAL") {
            let line = serde_json::to_string(
                self.calls
                    .lock()
                    .expect("fixture lock")
                    .last()
                    .expect("just pushed"),
            )?;
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(journal)?;
            writeln!(f, "{line}")?;
        }
        self.check_fault(method, path)
    }

    fn check_fault(&self, method: &str, path: &str) -> Result<()> {
        let key = format!("{method} {path}");
        let Some(fault) = self.faults.get(&key) else {
            return Ok(());
        };
        if fault.lost {
            return Ok(());
        }
        if fault.after > 0 {
            let mut seen = self.answered.lock().expect("fixture lock");
            let n = seen.entry(key).or_insert(0);
            if *n < fault.after {
                *n += 1;
                return Ok(());
            }
        }
        Err(match fault.kind.as_str() {
            "auth" => JiredError::auth(fault.message.clone()),
            "network" => JiredError::network(fault.message.clone()),
            "conflict" => JiredError::conflict(fault.message.clone()),
            _ => JiredError::generic(fault.message.clone()),
        })
    }

    /// A `lost` fault, raised after the work is done, as the HTTP client
    /// reports a POST whose answer did not come.
    fn lost_answer(&self, method: &str, path: &str) -> Result<()> {
        match self.faults.get(&format!("{method} {path}")) {
            Some(fault) if fault.lost => {
                Err(JiredError::network(fault.message.clone()).with_detail("outcome", "unknown"))
            }
            _ => Ok(()),
        }
    }

    /// Whether this write is one the "server" acts on, or one it only answers.
    ///
    /// The call is still recorded either way — what was sent is exactly what a
    /// test asserting this behaviour needs to see.
    fn applies(&self, method: &str, path: &str) -> bool {
        !self.ignored.contains(&format!("{method} {path}"))
    }

    fn markup(&self) -> Markup {
        self.deployment.markup()
    }

    /// Ask for the rest of anything the payload paged, as the real client does.
    ///
    /// This client stands in for [`crate::api::rest::Rest`], and completion is
    /// something a client does rather than something a server sends — so
    /// without it here, no end-to-end test could ever observe it. A recording
    /// poses the case by giving an issue a `comment.total` larger than the
    /// comments in it, and a `comments-{key}.json` holding the rest.
    fn complete(&self, issue: &mut RemoteIssue) {
        let markup = self.markup();
        if crate::api::comments_are_paged(issue) {
            crate::api::set_comments(issue, self.comment_values(&issue.key), markup);
        }
        if crate::api::worklogs_are_paged(issue) {
            crate::api::set_worklogs(issue, self.worklog_values(&issue.key), markup);
        }
    }

    /// The recorded comment listing for an issue, or the issue's own.
    fn comment_values(&self, key: &str) -> Vec<Value> {
        if let Some(v) = read_json(&self.dir, &format!("comments-{key}.json")) {
            return values_of(&v, "comments");
        }
        self.issue_value(key)
            .ok()
            .map(|i| {
                values_of(
                    i.pointer("/fields/comment").unwrap_or(&Value::Null),
                    "comments",
                )
            })
            .unwrap_or_default()
    }

    /// The recorded worklog listing for an issue, or the issue's own.
    fn worklog_values(&self, key: &str) -> Vec<Value> {
        if let Some(v) = read_json(&self.dir, &format!("worklogs-{key}.json")) {
            return values_of(&v, "worklogs");
        }
        self.issue_value(key)
            .ok()
            .map(|i| {
                values_of(
                    i.pointer("/fields/worklog").unwrap_or(&Value::Null),
                    "worklogs",
                )
            })
            .unwrap_or_default()
    }

    fn issue_value(&self, key: &str) -> Result<Value> {
        self.issues
            .lock()
            .expect("fixture lock")
            .get(key)
            .cloned()
            .ok_or_else(|| {
                JiredError::usage(format!("fixture has no issue {key}"))
                    .with_hint(FIXTURE_HINT)
                    .with_detail("status", 404)
            })
    }

    /// Add or remove the caller from an issue's watchers.
    ///
    /// The count moves with the flag and only when the flag moves, so a test
    /// that watches an issue twice sees one watcher rather than two — which is
    /// what a real server does, watchers being a set.
    fn set_watching(&self, key: &str, user_id: &str, watching: bool) -> Result<()> {
        let path = format!("/issue/{key}/watchers");
        let method = if watching { "POST" } else { "DELETE" };
        self.record(method, &path, json!(user_id))?;
        if !self.applies(method, &path) {
            return Ok(());
        }
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            let Some(issue) = issues.get_mut(key) else {
                return Err(JiredError::generic(format!("{key} is not on this server")));
            };
            let watches = issue["fields"]["watches"].clone();
            let was = watches.get("isWatching").and_then(Value::as_bool) == Some(true);
            let count = watches
                .get("watchCount")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let count = match (was, watching) {
                (false, true) => count + 1,
                (true, false) => count.saturating_sub(1),
                _ => count,
            };
            issue["fields"]["watches"] = json!({
                "isWatching": watching,
                "watchCount": count,
            });
        }
        // Deliberately no `bump_updated`: watching an issue is not an edit to
        // it, and a real server does not move `updated` for one.
        self.persist();
        Ok(())
    }

    fn bump_updated(&self, key: &str) {
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                // A real server advances `updated` on every write; the fixture
                // must too, or the optimistic-concurrency check would never be
                // exercised.
                let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
                issue["fields"]["updated"] = json!(now);
            }
        }
        self.persist();
    }

    /// Write the mutated issues back to disk.
    ///
    /// Every `jired` invocation is a separate process with a fresh client, so
    /// without this the "server" would forget each write as soon as the command
    /// that made it exited — and a multi-command test would silently assert
    /// against stale state.
    /// One read of an issue, or of every issue for a search: a late write
    /// counts it down, and lands once there is nothing left to count.
    fn read_once(&self, key: Option<&str>) {
        let mut changed = false;
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            for (k, issue) in issues.iter_mut() {
                if key.is_some_and(|key| key != k) || issue.get(LATE).is_none() {
                    continue;
                }
                let reads = issue[LATE]["reads"].as_u64().unwrap_or(0);
                if reads > 0 {
                    issue[LATE]["reads"] = json!(reads - 1);
                    changed = true;
                    continue;
                }
                let late = issue
                    .as_object_mut()
                    .and_then(|o| o.remove(LATE))
                    .unwrap_or_default();
                if let Some(field) = late["field"].as_str() {
                    issue["fields"][field] = late["value"].clone();
                }
                // The plugin's own write moves `updated`, as any write does.
                let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
                issue["fields"]["updated"] = json!(now);
                changed = true;
            }
        }
        if changed {
            self.persist();
        }
    }

    fn persist(&self) {
        let issues = self.issues.lock().expect("fixture lock");
        let all: Vec<&Value> = issues.values().collect();
        if let Ok(text) = serde_json::to_string_pretty(&all) {
            let _ = std::fs::write(self.dir.join("issues.json"), text);
        }
    }

    fn next_id(&self) -> String {
        let mut n = self.next_id.lock().expect("fixture lock");
        *n += 1;
        n.to_string()
    }

    /// Which of Jira's three buckets a transition's target status falls in,
    /// declared beside the transition in the fixture's `transitions.json`.
    ///
    /// Read off the raw file rather than through [`Transition`], which carries
    /// no category: the model has no use for one, and a fixture does.
    fn status_category(&self, transition_id: &str) -> String {
        read_json(&self.dir, "transitions.json")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .find(|t| t.get("id").and_then(Value::as_str) == Some(transition_id))
            .and_then(|t| t.get("to_status_category").and_then(Value::as_str))
            .unwrap_or("indeterminate")
            .to_string()
    }

    /// The sprint pool as it stands, including anything this run has written.
    fn stored_sprints(&self) -> Vec<Sprint> {
        read_json(&self.dir, "sprints.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    /// Put the pool back on disk, so the next `jired` process in the same test
    /// sees what this one did rather than the recording it started from.
    fn save_sprints(&self, sprints: &[Sprint]) {
        if let Ok(text) = serde_json::to_string_pretty(sprints) {
            let _ = std::fs::write(self.dir.join("sprints.json"), text);
        }
    }
}

impl FixtureClient {
    /// The project's versions as they stand, in the server's own shape on disk
    /// so a recording can be pasted in from a real answer.
    fn stored_versions(&self) -> Vec<Version> {
        read_json(&self.dir, "versions.json")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(crate::api::rest::version_from_json)
            .collect()
    }

    fn save_versions(&self, versions: &[Version]) {
        let wire: Vec<Value> = versions.iter().map(version_to_json).collect();
        if let Ok(text) = serde_json::to_string_pretty(&wire) {
            let _ = std::fs::write(self.dir.join("versions.json"), text);
        }
    }
}

impl FixtureClient {
    /// The saved filters, in the server's own shape on disk, as `versions.json`
    /// keeps versions.
    fn stored_filters(&self) -> Vec<Value> {
        read_json(&self.dir, "filters.json")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    fn save_filters(&self, filters: &[Value]) {
        if let Ok(text) = serde_json::to_string_pretty(filters) {
            let _ = std::fs::write(self.dir.join("filters.json"), text);
        }
    }

    /// Record one planned call, and act on it the way the server would.
    fn apply_filter_call(&self, call: &crate::api::filter::Call) -> Result<()> {
        self.record(call.method, &call.path, call.body.clone())?;
        if !self.applies(call.method, &call.path) {
            return Ok(());
        }
        let rest = call
            .path
            .strip_prefix(self.deployment.api_prefix())
            .and_then(|p| p.strip_prefix("/filter/"))
            .unwrap_or_default();
        let mut parts = rest.split('/');
        let id = parts.next().unwrap_or_default().to_string();
        let mut all = self.stored_filters();
        let Some(at) = all.iter().position(|f| filter_id(f) == id) else {
            return Err(unavailable_filter());
        };
        match (call.method, parts.next(), parts.next()) {
            ("PUT", None, _) => {
                if let Value::Object(changes) = &call.body {
                    for (k, v) in changes {
                        all[at][k] = v.clone();
                    }
                }
            }
            ("DELETE", None, _) => {
                all.remove(at);
            }
            ("PUT", Some("favourite"), _) => all[at]["favourite"] = json!(true),
            ("DELETE", Some("favourite"), _) => all[at]["favourite"] = json!(false),
            ("POST", Some("permission"), _) => {
                let share = self.share_as_served(&call.body)?;
                let shares = all[at]["sharePermissions"].as_array().cloned();
                let mut shares = shares.unwrap_or_default();
                // As the server documents: sharing with everyone replaces
                // every other share.
                if share["type"] == "global" {
                    shares.clear();
                }
                shares.push(share);
                all[at]["sharePermissions"] = json!(shares);
            }
            ("DELETE", Some("permission"), Some(pid)) => {
                let shares = all[at]["sharePermissions"].as_array_mut();
                let Some(shares) = shares else {
                    return Err(bad_request("No share permission with that id"));
                };
                let before = shares.len();
                shares.retain(|p| p.get("id").map(id_text) != Some(pid.to_string()));
                if shares.len() == before {
                    return Err(bad_request("No share permission with that id"));
                }
            }
            _ => {}
        }
        self.save_filters(&all);
        Ok(())
    }

    /// A share as the server answers with it, out of what was sent.
    fn share_as_served(&self, body: &Value) -> Result<Value> {
        let id = self.next_id();
        let kind = body["type"].as_str().unwrap_or_default();
        Ok(match kind {
            "project" => {
                let project_id = body["projectId"].as_str().unwrap_or_default();
                let key = read_json(&self.dir, "projects.json")
                    .and_then(|v| v.as_array().cloned())
                    .unwrap_or_default()
                    .into_iter()
                    .find(|p| p.get("id").map(id_text).as_deref() == Some(project_id))
                    .and_then(|p| p.get("key").and_then(Value::as_str).map(str::to_string))
                    .ok_or_else(|| bad_request(&format!("No project with id {project_id}")))?;
                json!({ "id": id, "type": "project", "project": { "id": project_id, "key": key } })
            }
            "group" => json!({ "id": id, "type": "group", "group": { "name": body["groupname"] } }),
            "user" => {
                let who = body
                    .get("accountId")
                    .or_else(|| body.get("username"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let field = match self.deployment {
                    Deployment::Cloud => "accountId",
                    Deployment::DataCenter => "name",
                };
                json!({ "id": id, "type": "user", "user": { field: who, "displayName": who } })
            }
            "authenticated" => json!({ "id": id, "type": "loggedin" }),
            "global" => json!({ "id": id, "type": "global" }),
            other => return Err(bad_request(&format!("Unknown share type {other}"))),
        })
    }
}

fn filter_id(v: &Value) -> String {
    v.get("id").map(id_text).unwrap_or_default()
}

fn id_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// What the server answers a 400 with, in the shape the HTTP client gives it:
/// the message, the status beside it.
fn bad_request(message: &str) -> JiredError {
    JiredError::generic(format!("{message} (HTTP 400)")).with_detail("status", 400)
}

/// Jira's own words for a filter id that is not there, or not the caller's to
/// see: the two are one answer, and a 400 rather than a 404.
fn unavailable_filter() -> JiredError {
    bad_request(
        "The selected filter is not available to you, perhaps it has been deleted \
         or had its permissions changed.",
    )
}

/// The JQL mistakes a fixture can see without a parser: a bracket or a quote
/// left open. A server refuses those with a 400, and so does this.
fn jql_error(jql: &str) -> Option<&'static str> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for c in jql.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return Some("Error in the JQL Query: ')' is unexpected.");
        }
    }
    if quote.is_some() {
        return Some("Error in the JQL Query: The quoted string has not been completed.");
    }
    (depth > 0).then_some("Error in the JQL Query: Expecting ')' before the end of the query.")
}

/// A version back in the server's shape — what `versions.json` holds, and what
/// `jired-record` writes there.
pub fn version_to_json(v: &Version) -> Value {
    json!({
        "id": v.id,
        "name": v.name,
        "projectId": v.project_id.as_deref().and_then(|p| p.parse::<i64>().ok()),
        "description": v.description,
        "released": v.released,
        "archived": v.archived,
        "startDate": v.start_date.as_ref().map(format_day),
        "releaseDate": v.release_date.as_ref().map(format_day),
    })
}

/// Which custom field this fixture's issues keep their sprint in.
///
/// Recognized by shape, the way `normalize` recognizes it, because `/field`
/// recordings do not always name it.
fn sprint_field(issue: &Value) -> Option<String> {
    issue
        .get("fields")?
        .as_object()?
        .iter()
        .find(|(k, v)| {
            k.starts_with("customfield_")
                && v.as_array()
                    .is_some_and(|a| a.first().is_some_and(|first| first.get("state").is_some()))
        })
        .map(|(k, _)| k.clone())
}

fn read_json(dir: &Path, name: &str) -> Option<Value> {
    let text = std::fs::read_to_string(dir.join(name)).ok()?;
    serde_json::from_str(&text).ok()
}

#[async_trait]
impl Server for FixtureClient {
    /// What `web-access.json` says — `{"keeps_session", "admin_page":
    /// "open"|"websudo"|"bounced"}` — or nothing, which is what a recording of
    /// REST calls knows about web pages.
    async fn web_access(&self, admin: bool) -> Result<Option<WebAccess>> {
        let Some(v) = read_json(&self.dir, "web-access.json") else {
            return Ok(None);
        };
        let admin_page = match (admin, v["admin_page"].as_str()) {
            (true, Some("open")) => Some(AdminPage::Open),
            (true, Some("websudo")) => Some(AdminPage::WebSudo),
            (true, Some("bounced")) => Some(AdminPage::Bounced),
            _ => None,
        };
        Ok(Some(WebAccess {
            keeps_session: v["keeps_session"].as_bool().unwrap_or(true),
            admin_page,
        }))
    }

    fn deployment(&self) -> Deployment {
        self.deployment
    }

    fn base_url(&self) -> &str {
        "https://fixture.invalid"
    }

    async fn server_info(&self) -> Result<ServerInfo> {
        let v = read_json(&self.dir, "serverInfo.json").unwrap_or(json!({}));
        // Report the recorded deploymentType, exactly as a real server would;
        // echoing back the assumption would make `init`'s detection untestable.
        let deployment = v
            .get("deploymentType")
            .and_then(Value::as_str)
            .and_then(|d| match d.to_ascii_lowercase().as_str() {
                "cloud" => Some(Deployment::Cloud),
                "server" | "datacenter" | "data center" => Some(Deployment::DataCenter),
                _ => None,
            });
        Ok(ServerInfo {
            deployment: Some(deployment.unwrap_or(self.deployment)),
            version: v.get("version").and_then(Value::as_str).map(str::to_string),
            title: v
                .get("serverTitle")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }

    fn spec_modules(&self) -> Vec<SpecModule> {
        crate::api::spec_modules(self.deployment)
    }

    /// A recording describes whichever modules were captured beside it, as
    /// `spec-<module>.<ext>`. One that was not replays the answer a server that
    /// does not serve it gives, so both halves of the command are exercised
    /// from the same fixture.
    async fn api_spec(&self, module: &SpecModule) -> Result<Option<ApiSpec>> {
        let file = self
            .dir
            .join(format!("spec-{}.{}", module.name, module.extension));
        let Ok(bytes) = std::fs::read(&file) else {
            return Ok(None);
        };
        Ok(Some(ApiSpec {
            module: module.clone(),
            media_type: "application/vnd.sun.wadl+xml".to_string(),
            bytes,
        }))
    }

    async fn fields(&self) -> Result<Vec<FieldMeta>> {
        Ok(read_json(&self.dir, "fields.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }
}

#[async_trait]
impl Users for FixtureClient {
    /// What `mypermissions.json` says; neither permission when it is not
    /// recorded, which is what most accounts hold.
    async fn my_global_permissions(&self) -> Result<GlobalPermissions> {
        Ok(read_json(&self.dir, "mypermissions.json")
            .map(|v| crate::api::permissions::global_permissions_from_json(&v))
            .unwrap_or_default())
    }

    /// What `mypermissions-{project}.json` says, or `mypermissions.json`;
    /// no when neither is recorded.
    async fn may_edit_quietly(&self, project: &str) -> Result<bool> {
        self.check_fault("GET", &format!("/mypermissions?projectKey={project}"))?;
        Ok(
            read_json(&self.dir, &format!("mypermissions-{project}.json"))
                .or_else(|| read_json(&self.dir, "mypermissions.json"))
                .is_some_and(|v| crate::api::permissions::may_edit_quietly(&v)),
        )
    }

    async fn myself(&self) -> Result<Myself> {
        let v = read_json(&self.dir, "myself.json").ok_or_else(|| {
            JiredError::auth("fixture has no myself.json").with_hint(FIXTURE_HINT)
        })?;
        Ok(Myself {
            account_id: v
                .get("accountId")
                .or_else(|| v.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("fixture-user")
                .to_string(),
            display_name: v
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::to_string),
            email: v
                .get("emailAddress")
                .and_then(Value::as_str)
                .map(str::to_string),
            time_zone: v
                .get("timeZone")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }

    /// The users a scope permits, from the narrowest recording that exists.
    ///
    /// `assignable-{key}.json`, then `assignable-{project}.json`, then
    /// `users.json` — the same falling-back the sprints listing does. A fixture
    /// that records only `users.json` therefore answers every scope with it,
    /// which is what keeps a recording that predates the assignable search
    /// working; a test that cares about the difference writes the narrower file.
    async fn search_users(&self, query: &str, scope: UserScope<'_>) -> Result<Vec<UserRef>> {
        let mut names: Vec<String> = Vec::new();
        match scope {
            UserScope::Any => {}
            UserScope::Issue(key) => {
                names.push(format!("assignable-{key}.json"));
                if let Some((project, _)) = key.rsplit_once('-') {
                    names.push(format!("assignable-{project}.json"));
                }
            }
            UserScope::Project(project) => names.push(format!("assignable-{project}.json")),
        }
        names.push("users.json".to_string());

        let users: Vec<UserRef> = names
            .iter()
            .find_map(|name| read_json(&self.dir, name))
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        let q = query.to_lowercase();
        Ok(users
            .into_iter()
            .filter(|u| {
                u.display_name.to_lowercase().contains(&q) || u.id.to_lowercase().contains(&q)
            })
            .collect())
    }
}

#[async_trait]
impl Issues for FixtureClient {
    async fn search(&self, query: &SearchQuery) -> Result<SearchPage> {
        self.check_fault("POST", "/search")?;
        if let Some(message) = jql_error(&query.jql) {
            return Err(bad_request(message));
        }
        self.read_once(None);
        let issues = self.issues.lock().expect("fixture lock").clone();
        let mut matching: Vec<Value> = issues
            .values()
            .filter(|v| jql_matches(&query.jql, v, self.zone))
            .cloned()
            .collect();
        // Deterministic ordering: fixtures must not depend on map iteration.
        // By `updated` where the query asks for that, as fetch does: a walk
        // that resumes from the newest it stored relies on it.
        let by_updated = query.jql.to_lowercase().contains("order by updated");
        matching.sort_by_key(|v| {
            let key = v
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let updated = if by_updated {
                v.pointer("/fields/updated")
                    .and_then(Value::as_str)
                    .and_then(parse_timestamp)
            } else {
                None
            };
            (updated, key)
        });

        let total = matching.len();
        let page: Vec<Value> = matching
            .into_iter()
            .skip(query.start_at)
            .take(query.max_results.min(self.page_size.unwrap_or(usize::MAX)))
            .collect();

        let mut parsed = page
            .iter()
            .map(|v| {
                normalize::issue_from_json(&served(v, self.zone), self.markup(), &self.field_map)
            })
            .collect::<Result<Vec<_>>>()?;
        for issue in &mut parsed {
            self.complete(issue);
        }

        Ok(SearchPage {
            issues: parsed,
            start_at: query.start_at,
            total,
            next_page_token: None,
        })
    }

    async fn issue(&self, key: &str) -> Result<RemoteIssue> {
        self.check_fault("GET", &format!("/issue/{key}"))?;
        self.read_once(Some(key));
        let v = served(&self.issue_value(key)?, self.zone);
        let mut issue = normalize::issue_from_json(&v, self.markup(), &self.field_map)?;
        self.complete(&mut issue);
        Ok(issue)
    }

    async fn issue_updated(&self, key: &str) -> Result<DateTime<Utc>> {
        let v = self.issue_value(key)?;
        v.get("fields")
            .and_then(|f| f.get("updated"))
            .and_then(Value::as_str)
            .and_then(parse_timestamp)
            .ok_or_else(|| {
                JiredError::usage(format!("fixture issue {key} has no `updated` field"))
                    .with_hint(FIXTURE_HINT)
            })
    }

    async fn changelog(&self, key: &str) -> Result<Vec<ChangelogEntry>> {
        Ok(read_json(&self.dir, &format!("changelog-{key}.json"))
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }

    async fn transitions(&self, key: &str) -> Result<Vec<Transition>> {
        Ok(read_json(&self.dir, &format!("transitions-{key}.json"))
            .or_else(|| read_json(&self.dir, "transitions.json"))
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }

    async fn update_fields(&self, key: &str, fields: Value, notify: bool) -> Result<()> {
        // The query is part of the path recorded, as it is of the one sent: a
        // test reads whether the edit went out quietly from the journal, and
        // a fault scripted for the quiet call is not the loud one's.
        let path = match notify {
            true => format!("/issue/{key}"),
            false => format!("/issue/{key}?notifyUsers=false"),
        };
        self.record("PUT", &path, json!({ "fields": fields }))?;
        // A server that takes the payload and does nothing leaves `updated`
        // alone too, which is how the reported case was spotted from outside.
        if !self.applies("PUT", &path) {
            return Ok(());
        }
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                if let Some(obj) = fields.as_object() {
                    for (k, v) in obj {
                        issue["fields"][k] = v.clone();
                    }
                }
            }
        }
        self.bump_updated(key);
        Ok(())
    }

    /// A recorded edit screen, or nothing.
    ///
    /// Absent means the server described none, which is how a recording that
    /// predates screen checks keeps working: unknown is not "no fields", and
    /// nothing is refused on the strength of a file that is not there.
    async fn edit_meta(&self, key: &str) -> Result<Option<ScreenMeta>> {
        Ok(read_json(&self.dir, &format!("editmeta-{key}.json"))
            .map(|v| normalize::screen_from_json(&v)))
    }

    /// A recorded create screen, keyed by project and the type's name.
    ///
    /// By name rather than by id because that is what a file carries and what a
    /// test writes; the real client turns one into the other with a call this
    /// stands in for.
    async fn create_meta(&self, project: &str, issue_type: &str) -> Result<Option<ScreenMeta>> {
        Ok(read_json(
            &self.dir,
            &format!("createmeta-{project}-{issue_type}.json"),
        )
        .map(|v| normalize::screen_from_json(&v)))
    }

    async fn link_types(&self) -> Result<Vec<IssueLinkType>> {
        Ok(read_json(&self.dir, "linkTypes.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }

    /// Applied to both ends, the way the server stores one record and shows it
    /// twice: the inward issue gains an `outwardIssue` entry and vice versa,
    /// so a re-read of either renders the link from its own side.
    async fn create_link(&self, type_name: &str, inward: &str, outward: &str) -> Result<()> {
        self.record(
            "POST",
            "/issueLink",
            json!({
                "type": { "name": type_name },
                "inwardIssue": { "key": inward },
                "outwardIssue": { "key": outward },
            }),
        )?;
        let link_type = self
            .link_types()
            .await?
            .into_iter()
            .find(|t| t.name.eq_ignore_ascii_case(type_name))
            .ok_or_else(|| {
                JiredError::usage(format!("fixture has no link type `{type_name}`"))
                    .with_hint(FIXTURE_HINT)
            })?;
        let id = self.next_id();
        let type_json = json!({
            "id": link_type.id, "name": link_type.name,
            "inward": link_type.inward, "outward": link_type.outward,
        });
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            for (own_key, role, other_key) in [
                (inward, "outwardIssue", outward),
                (outward, "inwardIssue", inward),
            ] {
                // An end outside the recording — a link to an issue the
                // fixture never held — is simply not reflected, as a pull
                // that never fetches it would never see it either.
                let Some(issue) = issues.get_mut(own_key) else {
                    continue;
                };
                let entry = json!({
                    "id": id, "type": type_json,
                    role: { "key": other_key },
                });
                match issue["fields"]["issuelinks"].as_array_mut() {
                    Some(list) => list.push(entry),
                    None => issue["fields"]["issuelinks"] = json!([entry]),
                }
            }
        }
        self.bump_updated(inward);
        self.bump_updated(outward);
        Ok(())
    }

    async fn delete_link(&self, link_id: &str) -> Result<()> {
        self.record("DELETE", &format!("/issueLink/{link_id}"), Value::Null)?;
        let mut touched = Vec::new();
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            for (key, issue) in issues.iter_mut() {
                if let Some(list) = issue["fields"]["issuelinks"].as_array_mut() {
                    let before = list.len();
                    list.retain(|l| l.get("id").and_then(Value::as_str) != Some(link_id));
                    if list.len() != before {
                        touched.push(key.clone());
                    }
                }
            }
        }
        for key in touched {
            self.bump_updated(&key);
        }
        Ok(())
    }

    /// Kept on the issue under a key the issue reads strip, so they survive
    /// from one `jired` process to the next and still arrive only through
    /// this call, as they do from a real server.
    async fn remote_links(&self, key: &str) -> Result<Vec<Value>> {
        let v = self.issue_value(key)?;
        Ok(v.get(REMOTE)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    async fn create_remote_link(&self, key: &str, url: &str, title: &str) -> Result<()> {
        let path = format!("/issue/{key}/remotelink");
        let body = crate::api::rest::remote_link_body(url, title);
        self.record("POST", &path, body.clone())?;
        if !self.applies("POST", &path) {
            return Ok(());
        }
        let id = self.next_id();
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            let issue = issues.get_mut(key).ok_or_else(|| {
                JiredError::generic(format!("{key} is not on this server"))
                    .with_detail("status", 404)
            })?;
            let entry = json!({"id": id.parse::<u64>().unwrap_or(0), "object": body["object"]});
            match issue[REMOTE].as_array_mut() {
                Some(list) => list.push(entry),
                None => issue[REMOTE] = json!([entry]),
            }
        }
        self.bump_updated(key);
        Ok(())
    }

    async fn delete_remote_link(&self, key: &str, link_id: &str) -> Result<()> {
        let path = format!("/issue/{key}/remotelink/{link_id}");
        self.record("DELETE", &path, Value::Null)?;
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(list) = issues.get_mut(key).and_then(|i| i[REMOTE].as_array_mut()) {
                // Jira gives the id as a number; the path carries it as text.
                list.retain(|l| {
                    l.get("id")
                        .map(|v| v.to_string().trim_matches('"').to_string())
                        != Some(link_id.to_string())
                });
            }
        }
        self.bump_updated(key);
        Ok(())
    }

    /// The dedicated assignee route, recorded under its own path.
    ///
    /// Its own recording is the point: a test can tell an assignee that was
    /// sent through the route from one that was smuggled into a field payload,
    /// and `ignored.json` can make this "server" answer it and do nothing,
    /// which is the failure the real one is capable of.
    /// Kept under the issue's `properties`, and — for Smart Checklist's own
    /// property only — copied into the checklist's text field, which is what
    /// the plugin does on a real server and the only way a re-read can see the
    /// write. `ignored.json` stands in for an instance where nothing listens:
    /// another checklist app, or Smart Checklist switched off for the project.
    async fn set_issue_property(&self, key: &str, property: &str, value: Value) -> Result<()> {
        let path = format!("/issue/{key}/properties/{property}");
        self.record("PUT", &path, value.clone())?;
        if !self.applies("PUT", &path) {
            return Ok(());
        }
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                issue["properties"][property] = value.clone();
                if property == crate::api::checklist::PROPERTY {
                    if let Some(field) = &self.field_map.checklist_text {
                        let stored = match value.as_str() {
                            Some("") | None => Value::Null,
                            Some(text) => json!(plugin_text(text)),
                        };
                        match self.late.get(&format!("PUT {path}")) {
                            // Kept on the issue rather than in memory, so a
                            // later process — the pull after the push — sees
                            // the plugin catch up too.
                            Some(reads) => {
                                issue[LATE] =
                                    json!({"reads": reads, "field": field, "value": stored})
                            }
                            None => issue["fields"][field] = stored,
                        }
                    }
                }
            }
        }
        self.bump_updated(key);
        Ok(())
    }

    async fn assign(&self, key: &str, user_id: Option<&str>) -> Result<()> {
        let path = format!("/issue/{key}/assignee");
        let body = crate::api::assignee_body(self.deployment, user_id);
        self.record("PUT", &path, body)?;
        if !self.applies("PUT", &path) {
            return Ok(());
        }
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                issue["fields"]["assignee"] = match user_id {
                    Some(id) => {
                        // The display name a recorded directory gives this user,
                        // so the re-read renders the name a file would show.
                        let users: Vec<UserRef> = read_json(&self.dir, "users.json")
                            .and_then(|v| serde_json::from_value(v).ok())
                            .unwrap_or_default();
                        let display = users
                            .iter()
                            .find(|u| u.id == id)
                            .map(|u| u.display_name.clone())
                            .unwrap_or_else(|| id.to_string());
                        let field = match self.deployment {
                            Deployment::Cloud => "accountId",
                            Deployment::DataCenter => "name",
                        };
                        json!({ field: id, "displayName": display })
                    }
                    None => Value::Null,
                };
            }
        }
        self.bump_updated(key);
        Ok(())
    }

    async fn create_issue(&self, fields: Value) -> Result<(String, String)> {
        self.record("POST", "/issue", json!({ "fields": fields }))?;
        let project = fields
            .get("project")
            .and_then(|p| p.get("key"))
            .and_then(Value::as_str)
            .unwrap_or("NEW")
            .to_string();
        let id = self.next_id();
        // The whole id, as a real server's counter would give it. Its last
        // three digits made `PROJ-001`, a key no Jira hands out: the file is
        // named `PROJ-0001`, which reads back as `PROJ-1`, so the scan never
        // matched a created issue's file to its row and `status` called every
        // edit to one clean.
        let key = format!("{project}-{id}");
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
        let mut issue = json!({"id": id, "key": key, "fields": fields});
        issue["fields"]["created"] = json!(now);
        issue["fields"]["updated"] = json!(now);
        issue["fields"]["status"] = json!({"name": "To Do", "id": "1"});
        // A real server answers with the type it resolved the name to, flag
        // and all, and the flag is what says whether `parent` makes this a
        // sub-task. The fixture knows its types by name only.
        if let Some(t) = issue["fields"]["issuetype"].as_object_mut() {
            let name = t.get("name").and_then(Value::as_str).unwrap_or("");
            let subtask = name
                .to_ascii_lowercase()
                .replace('-', "")
                .contains("subtask");
            t.entry("subtask").or_insert(json!(subtask));
        }
        self.issues
            .lock()
            .expect("fixture lock")
            .insert(key.clone(), issue);
        self.persist();
        self.lost_answer("POST", "/issue")?;
        Ok((key, id))
    }

    async fn do_transition(
        &self,
        key: &str,
        transition_id: &str,
        fields: Option<Value>,
    ) -> Result<()> {
        self.record(
            "POST",
            &format!("/issue/{key}/transitions"),
            json!({"transition": {"id": transition_id}, "fields": fields}),
        )?;
        let target = self
            .transitions(key)
            .await?
            .into_iter()
            .find(|t| t.id == transition_id);
        if let Some(t) = target {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                issue["fields"]["status"] = json!({
                    "name": t.to_status,
                    "id": t.to_status_id.unwrap_or_default(),
                    // A real server never returns a status without its category,
                    // and the category is what jired reads for "is this
                    // finished" — `list --category`, `sprint close`. Leaving it
                    // off would let a transitioned issue pass here in a shape no
                    // server sends, and only those two commands would notice.
                    "statusCategory": { "key": self.status_category(&t.id) },
                });
            }
        }
        self.bump_updated(key);
        Ok(())
    }

    /// Recorded under the path the wizard's own step posts to, so a test can
    /// tell a move that was sent from one that was only planned — and so
    /// `ignored.json` can make this "server" answer it and do nothing, which
    /// is the failure the real one is capable of.
    async fn move_subtask_parent(&self, key: &str, parent: &str) -> Result<()> {
        let path = "/secure/MoveSubTaskParent.jspa";
        self.record("POST", path, json!({ "id": key, "parentIssue": parent }))?;
        if !self.applies("POST", path) {
            return Ok(());
        }
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            let Some(issue) = issues.get_mut(key) else {
                return Err(JiredError::usage(format!("fixture has no issue {key}"))
                    .with_hint(FIXTURE_HINT)
                    .with_detail("status", 404));
            };
            // Keep the shape a real payload has: the id and summary of the
            // parent travel with the key, and the renderer reads all three.
            issue["fields"]["parent"] = json!({ "key": parent });
        }
        self.bump_updated(key);
        Ok(())
    }

    async fn worklogs(&self, key: &str) -> Result<Vec<RemoteWorklog>> {
        let values = self.worklog_values(key);
        Ok(normalize::worklogs_from(Some(&json!(values)), self.markup()).0)
    }

    async fn add_worklog(&self, key: &str, worklog: &WorklogInput) -> Result<RemoteWorklog> {
        self.record("POST", &format!("/issue/{key}/worklog"), worklog.to_body())?;
        let id = self.next_id();
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
        let entry = json!({
            "id": id,
            "author": {"accountId": "fixture-user", "displayName": "Fixture User"},
            "started": worklog.started.as_ref().map(format_worklog_started).unwrap_or_else(|| now.clone()),
            "created": now, "updated": now,
            "timeSpent": worklog.time_spent,
            "timeSpentSeconds": crate::value::parse_duration(&worklog.time_spent).unwrap_or(0),
            "comment": worklog.comment.to_field_value(),
        });
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                match issue["fields"]["worklog"]["worklogs"].as_array_mut() {
                    Some(list) => {
                        list.push(entry.clone());
                        let n = list.len();
                        issue["fields"]["worklog"]["total"] = json!(n);
                    }
                    None => {
                        issue["fields"]["worklog"] = json!({"startAt": 0, "maxResults": 20, "total": 1,
                                   "worklogs": [entry.clone()]})
                    }
                }
            }
        }
        self.bump_updated(key);
        normalize::one_worklog(&entry, self.markup())
            .ok_or_else(|| JiredError::generic("fixture produced an unreadable worklog"))
    }

    async fn update_worklog(
        &self,
        key: &str,
        id: &str,
        worklog: &WorklogInput,
    ) -> Result<RemoteWorklog> {
        self.record(
            "PUT",
            &format!("/issue/{key}/worklog/{id}"),
            worklog.to_body(),
        )?;
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
        let mut updated = json!(null);
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                if let Some(list) = issue["fields"]["worklog"]["worklogs"].as_array_mut() {
                    for w in list.iter_mut() {
                        if w.get("id").and_then(Value::as_str) != Some(id) {
                            continue;
                        }
                        w["timeSpent"] = json!(worklog.time_spent);
                        w["timeSpentSeconds"] =
                            json!(crate::value::parse_duration(&worklog.time_spent).unwrap_or(0));
                        w["comment"] = worklog.comment.to_field_value();
                        if let Some(started) = &worklog.started {
                            w["started"] = json!(format_worklog_started(started));
                        }
                        w["updated"] = json!(now);
                        updated = w.clone();
                    }
                }
            }
        }
        if updated.is_null() {
            return Err(JiredError::generic(format!(
                "fixture has no worklog {id} on {key}"
            )));
        }
        self.bump_updated(key);
        normalize::one_worklog(&updated, self.markup())
            .ok_or_else(|| JiredError::generic("fixture produced an unreadable worklog"))
    }

    async fn delete_worklog(&self, key: &str, id: &str) -> Result<()> {
        self.record("DELETE", &format!("/issue/{key}/worklog/{id}"), Value::Null)?;
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                if let Some(list) = issue["fields"]["worklog"]["worklogs"].as_array_mut() {
                    list.retain(|w| w.get("id").and_then(Value::as_str) != Some(id));
                    let n = list.len();
                    issue["fields"]["worklog"]["total"] = json!(n);
                }
            }
        }
        self.bump_updated(key);
        Ok(())
    }

    /// A recorded comment listing if there is one, else the issue's own.
    ///
    /// `comments-{key}.json` is how a fixture poses the case this call exists
    /// for: an issue payload whose `comment.total` exceeds the comments in it.
    async fn comments(&self, key: &str) -> Result<Vec<RemoteComment>> {
        let values = self.comment_values(key);
        Ok(normalize::comments_from(Some(&json!(values)), self.markup()).0)
    }

    async fn add_comment(&self, key: &str, body: &RichText) -> Result<RemoteComment> {
        self.record(
            "POST",
            &format!("/issue/{key}/comment"),
            json!({ "body": body.to_field_value() }),
        )?;
        let id = self.next_id();
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
        let comment = json!({
            "id": id,
            "author": {"accountId": "fixture-user", "displayName": "Fixture User"},
            "created": now, "updated": now,
            "body": body.to_field_value(),
        });
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                let list = issue["fields"]["comment"]["comments"]
                    .as_array_mut()
                    .map(|a| {
                        a.push(comment.clone());
                    });
                if list.is_none() {
                    issue["fields"]["comment"] = json!({"comments": [comment.clone()]});
                }
            }
        }
        self.bump_updated(key);
        normalize::comments_from(Some(&json!([comment])), self.markup())
            .0
            .into_iter()
            .next()
            .ok_or_else(|| {
                JiredError::usage("fixture produced an unreadable comment").with_hint(FIXTURE_HINT)
            })
    }

    async fn update_comment(&self, key: &str, id: &str, body: &RichText) -> Result<RemoteComment> {
        self.record(
            "PUT",
            &format!("/issue/{key}/comment/{id}"),
            json!({ "body": body.to_field_value() }),
        )?;
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false);
        let mut updated = json!(null);
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                if let Some(list) = issue["fields"]["comment"]["comments"].as_array_mut() {
                    for c in list.iter_mut() {
                        if c.get("id").and_then(Value::as_str) == Some(id) {
                            c["body"] = body.to_field_value();
                            c["updated"] = json!(now);
                            updated = c.clone();
                        }
                    }
                }
            }
        }
        if updated.is_null() {
            return Err(JiredError::generic(format!(
                "fixture has no comment {id} on {key}"
            )));
        }
        self.bump_updated(key);
        normalize::comments_from(Some(&json!([updated])), self.markup())
            .0
            .into_iter()
            .next()
            .ok_or_else(|| {
                JiredError::usage("fixture produced an unreadable comment").with_hint(FIXTURE_HINT)
            })
    }

    async fn delete_comment(&self, key: &str, id: &str) -> Result<()> {
        self.record("DELETE", &format!("/issue/{key}/comment/{id}"), Value::Null)?;
        let mut issues = self.issues.lock().expect("fixture lock");
        if let Some(issue) = issues.get_mut(key) {
            if let Some(list) = issue["fields"]["comment"]["comments"].as_array_mut() {
                list.retain(|c| c.get("id").and_then(Value::as_str) != Some(id));
            }
        }
        drop(issues);
        self.bump_updated(key);
        Ok(())
    }

    async fn upload_attachment(
        &self,
        key: &str,
        filename: &str,
        bytes: Vec<u8>,
    ) -> Result<RemoteAttachment> {
        self.record(
            "POST",
            &format!("/issue/{key}/attachments"),
            json!({"filename": filename, "size": bytes.len()}),
        )?;
        let attachment = RemoteAttachment {
            id: self.next_id(),
            filename: filename.to_string(),
            size: bytes.len() as u64,
            mime: Some(
                mime_guess::from_path(filename)
                    .first_or_octet_stream()
                    .to_string(),
            ),
            created: Some(chrono::Utc::now()),
            author: Some("Fixture User".into()),
            content_url: format!("fixture://{key}/{filename}"),
        };

        // A real server lists the file on the issue from now on. Without this
        // the next read still shows it missing, and jired would keep offering
        // to upload it.
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            if let Some(issue) = issues.get_mut(key) {
                let entry = json!({
                    "id": attachment.id,
                    "filename": attachment.filename,
                    "size": attachment.size,
                    "mimeType": attachment.mime,
                    "created": attachment.created.map(|c| c.to_rfc3339()),
                    "author": {"displayName": "Fixture User"},
                    "content": attachment.content_url,
                });
                match issue["fields"]["attachment"].as_array_mut() {
                    Some(list) => list.push(entry),
                    None => issue["fields"]["attachment"] = json!([entry]),
                }
            }
        }
        self.bump_updated(key);
        Ok(attachment)
    }

    async fn download_attachment(&self, attachment: &RemoteAttachment) -> Result<Vec<u8>> {
        let path = self.dir.join("attachments").join(&attachment.filename);
        std::fs::read(&path)
            .map_err(|e| JiredError::network(format!("fixture attachment {}: {e}", path.display())))
    }

    /// Watching is recorded on the issue itself, in the shape a real payload
    /// carries it: `fields.watches.isWatching` is what `jired watch` reads back
    /// and what the `watcher = currentUser()` clause below filters on.
    async fn watch(&self, key: &str, user_id: &str) -> Result<()> {
        self.set_watching(key, user_id, true)
    }

    async fn unwatch(&self, key: &str, user_id: &str) -> Result<()> {
        self.set_watching(key, user_id, false)
    }
}

#[async_trait]
impl Agile for FixtureClient {
    async fn boards(&self, _project: Option<&str>) -> Result<Vec<Board>> {
        Ok(read_json(&self.dir, "boards.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }

    async fn board_columns(&self, board_id: &str) -> Result<Vec<BoardColumn>> {
        Ok(
            read_json(&self.dir, &format!("board-{board_id}-columns.json"))
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
        )
    }

    async fn board_project(&self, board_id: &str) -> Result<Option<String>> {
        let located =
            read_json(&self.dir, &format!("board-{board_id}-config.json")).and_then(|v| {
                v.get("location")
                    .and_then(|l| l.get("projectKey").or_else(|| l.get("key")))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            });
        if located.is_some() {
            return Ok(located);
        }
        // The Data Center shape: no `location` in the configuration, and the
        // answer on the board's project listing instead. Read through the same
        // function the real client uses, so a fixture cannot pass on a reading
        // the server would not give.
        Ok(
            read_json(&self.dir, &format!("board-{board_id}-projects.json"))
                .as_ref()
                .and_then(crate::api::rest::single_project),
        )
    }

    async fn sprints(&self, board_id: &str) -> Result<Vec<Sprint>> {
        // Boards that share a sprint pool answer identically, which is what the
        // single `sprints.json` stands for; a board with a pool of its own gets
        // a file of its own.
        Ok(read_json(&self.dir, &format!("sprints-{board_id}.json"))
            .or_else(|| read_json(&self.dir, "sprints.json"))
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }

    async fn create_sprint(&self, input: &SprintInput) -> Result<Sprint> {
        self.record("POST", "/rest/agile/1.0/sprint", input.to_body())?;
        let sprint = Sprint {
            id: self.next_id(),
            name: input.name.clone(),
            // Jira decides this, and a sprint nobody has started yet is future.
            state: SprintState::Future,
            board_id: Some(input.board_id.clone()),
            start_date: input.start,
            end_date: input.end,
            goal: input.goal.clone(),
        };
        // Written back to the fixture directory, so the next process to run —
        // a `jired sprints` in the same test — sees the sprint that was just
        // created rather than the recording it started from.
        let mut all: Vec<Sprint> = read_json(&self.dir, "sprints.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        all.push(sprint.clone());
        self.save_sprints(&all);
        Ok(sprint)
    }

    async fn sprint(&self, id: &str) -> Result<Sprint> {
        self.stored_sprints()
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| {
                JiredError::usage(format!("no sprint with id {id}")).with_hint(FIXTURE_HINT)
            })
    }

    async fn update_sprint(&self, id: &str, update: &SprintUpdate) -> Result<Sprint> {
        let path = format!("/rest/agile/1.0/sprint/{id}");
        self.record("POST", &path, update.to_body())?;

        let mut all = self.stored_sprints();
        let found = all.iter_mut().find(|s| s.id == id).ok_or_else(|| {
            JiredError::usage(format!("no sprint with id {id}")).with_hint(FIXTURE_HINT)
        })?;
        if !self.applies("POST", &path) {
            return Ok(found.clone());
        }
        // Merged, not replaced, exactly as the endpoint behind it merges: a
        // fixture that overwrote the unmentioned fields would let a caller that
        // forgot to send one pass here and lose it against a real server.
        if let Some(name) = &update.name {
            found.name = name.clone();
        }
        if let Some(goal) = &update.goal {
            found.goal = Some(goal.clone()).filter(|g| !g.is_empty());
        }
        if update.start.is_some() {
            found.start_date = update.start;
        }
        if update.end.is_some() {
            found.end_date = update.end;
        }
        if let Some(state) = &update.state {
            found.state = state.clone();
        }
        let updated = found.clone();
        self.save_sprints(&all);
        Ok(updated)
    }

    async fn move_to_sprint(&self, sprint: Option<&str>, keys: &[String]) -> Result<()> {
        let path = match sprint {
            Some(id) => format!("/rest/agile/1.0/sprint/{id}/issue"),
            None => "/rest/agile/1.0/backlog/issue".to_string(),
        };
        self.record("POST", &path, json!({ "issues": keys }))?;
        if !self.applies("POST", &path) {
            return Ok(());
        }

        // Reflect the move the way the server would, so the next fetch sees it.
        let named = sprint.and_then(|id| {
            read_json(&self.dir, "sprints.json")
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default()
                .into_iter()
                .find(|s| {
                    s.get("id")
                        .map(|i| i.to_string().trim_matches('"').to_string())
                        == Some(id.to_string())
                })
        });
        {
            let mut issues = self.issues.lock().expect("fixture lock");
            // An issue that has never been in a sprint has no such field to
            // recognize, and a real server would still put one there. Borrowing
            // the id from an issue that does have one is what lets a move onto
            // an untouched issue be seen afterwards — without it the "server"
            // accepted every such move and recorded none of them, which is
            // precisely the silence this fixture now exists to catch.
            let fallback = issues.values().find_map(sprint_field);
            for key in keys {
                let Some(issue) = issues.get_mut(key) else {
                    continue;
                };
                let field = sprint_field(issue).or_else(|| fallback.clone());
                match (&field, &named) {
                    (Some(field), Some(sprint)) => issue["fields"][field] = json!([sprint]),
                    (Some(field), None) => issue["fields"][field] = Value::Null,
                    (None, _) => {}
                }
            }
        }
        for key in keys {
            self.bump_updated(key);
        }
        Ok(())
    }
}

#[async_trait]
impl Projects for FixtureClient {
    async fn projects(&self) -> Result<Vec<Project>> {
        Ok(read_json(&self.dir, "projects.json")
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default())
    }

    async fn project(&self, key: &str) -> Result<Project> {
        self.projects()
            .await?
            .into_iter()
            .find(|p| p.key.eq_ignore_ascii_case(key))
            .ok_or_else(|| {
                JiredError::usage(format!("no project with key {key}")).with_hint(FIXTURE_HINT)
            })
    }

    async fn versions(&self, project: &str) -> Result<Vec<Version>> {
        // A recording without the file is one that never asked, which is not
        // the same answer as a project with no versions: an empty list here
        // would have push refusing every name in `fix_versions:`.
        if !self.dir.join("versions.json").is_file() {
            return Err(JiredError::usage("versions.json was not recorded").with_hint(FIXTURE_HINT));
        }
        let id = self.project(project).await.ok().map(|p| p.id);
        Ok(self
            .stored_versions()
            .into_iter()
            // A recorded version that names no project belongs to whichever
            // one is asked about: the fixture has one project worth asking.
            .filter(|v| v.project_id.is_none() || v.project_id == id)
            .collect())
    }

    async fn version(&self, id: &str) -> Result<Version> {
        self.stored_versions()
            .into_iter()
            .find(|v| v.id == id)
            .ok_or_else(|| {
                JiredError::usage(format!("no version with id {id}")).with_hint(FIXTURE_HINT)
            })
    }

    async fn create_version(&self, input: &VersionInput) -> Result<Version> {
        let path = format!("{}/version", self.deployment.api_prefix());
        self.record("POST", &path, input.to_body())?;
        let mut all = self.stored_versions();
        // Jira refuses a second version of one name in a project, and a fixture
        // that took it would let a duplicate through to a real server.
        if all.iter().any(|v| {
            v.name.eq_ignore_ascii_case(&input.name)
                && v.project_id.as_deref() == Some(input.project_id.as_str())
        }) {
            return Err(JiredError::generic(format!(
                "A version with this name already exists in this project: {}",
                input.name
            )));
        }
        // Above every id already on disk rather than from a counter: each
        // `jired` run is a fresh process, and a counter would start again.
        let next = all
            .iter()
            .filter_map(|v| v.id.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            .max(90000)
            + 1;
        let version = Version {
            id: next.to_string(),
            name: input.name.clone(),
            project_id: Some(input.project_id.clone()),
            description: input.description.clone(),
            released: false,
            archived: false,
            start_date: input.start,
            release_date: input.release,
        };
        all.push(version.clone());
        self.save_versions(&all);
        Ok(version)
    }

    async fn update_version(&self, id: &str, update: &VersionUpdate) -> Result<Version> {
        let path = format!("{}/version/{id}", self.deployment.api_prefix());
        self.record("PUT", &path, update.to_body())?;
        let mut all = self.stored_versions();
        let found = all.iter_mut().find(|v| v.id == id).ok_or_else(|| {
            JiredError::usage(format!("no version with id {id}")).with_hint(FIXTURE_HINT)
        })?;
        if !self.applies("PUT", &path) {
            return Ok(found.clone());
        }
        // Merged, as the endpoint merges.
        if let Some(name) = &update.name {
            found.name = name.clone();
        }
        if let Some(text) = &update.description {
            found.description = Some(text.clone()).filter(|t| !t.is_empty());
        }
        if update.start.is_some() {
            found.start_date = update.start;
        }
        if update.release.is_some() {
            found.release_date = update.release;
        }
        if let Some(released) = update.released {
            found.released = released;
        }
        if let Some(archived) = update.archived {
            found.archived = archived;
        }
        let updated = found.clone();
        self.save_versions(&all);
        Ok(updated)
    }
}

#[async_trait]
impl Filters for FixtureClient {
    async fn filters(&self, listing: FilterListing<'_>) -> Result<Vec<Filter>> {
        let all: Vec<Filter> = self
            .stored_filters()
            .iter()
            .filter_map(crate::api::filter::filter_from_json)
            .collect();
        Ok(match self.deployment {
            // The same narrowing the Data Center client does, so a test on
            // that deployment meets the server's limits rather than this one's.
            Deployment::DataCenter => crate::api::filter::narrow(
                listing,
                all.into_iter().filter(|f| f.favourite).collect(),
            ),
            Deployment::Cloud => all
                .into_iter()
                .filter(|f| match listing {
                    FilterListing::Favourites => f.favourite,
                    FilterListing::Owned(me) => f.owner.as_ref().is_some_and(|o| o.id == me),
                    FilterListing::Named(name) => f.name.eq_ignore_ascii_case(name.trim()),
                })
                .collect(),
        })
    }

    async fn filter(&self, id: &str) -> Result<Filter> {
        self.stored_filters()
            .iter()
            .find(|f| filter_id(f) == id)
            .and_then(crate::api::filter::filter_from_json)
            .ok_or_else(unavailable_filter)
    }

    async fn create_filter(&self, input: &FilterInput) -> Result<Filter> {
        let plan = crate::api::filter::create(self.deployment, input, crate::api::filter::NEW);
        self.record(plan[0].method, &plan[0].path, plan[0].body.clone())?;
        let owner = read_json(&self.dir, "myself.json").unwrap_or(Value::Null);
        let me = normalize::user_ref(Some(&owner)).map(|u| u.id);
        let mut all = self.stored_filters();
        // Jira keeps one filter of a name per owner.
        let clash = all.iter().any(|f| {
            f.get("name").and_then(Value::as_str).map(str::to_lowercase)
                == Some(input.name.to_lowercase())
                && normalize::user_ref(f.get("owner")).map(|u| u.id) == me
        });
        if clash {
            return Err(bad_request("Filter with same name already exists."));
        }
        let id = self.next_id();
        let mut made = plan[0].body.clone();
        made["id"] = json!(id);
        made["owner"] = owner;
        made["favourite"] = json!(made.get("favourite").and_then(Value::as_bool) == Some(true));
        made["sharePermissions"] = json!([]);
        all.push(made);
        self.save_filters(&all);
        for call in &crate::api::filter::create(self.deployment, input, &id)[1..] {
            self.apply_filter_call(call)?;
        }
        self.filter(&id).await
    }

    async fn update_filter(&self, current: &Filter, update: &FilterUpdate) -> Result<Filter> {
        for call in crate::api::filter::update(self.deployment, current, update) {
            self.apply_filter_call(&call)?;
        }
        self.filter(&current.id).await
    }

    async fn delete_filter(&self, id: &str) -> Result<()> {
        self.apply_filter_call(&crate::api::filter::delete(self.deployment, id))
    }

    async fn add_filter_share(&self, id: &str, share: &ShareInput) -> Result<()> {
        self.apply_filter_call(&crate::api::filter::add_share(self.deployment, id, share))
    }

    async fn delete_filter_share(&self, id: &str, permission_id: &str) -> Result<()> {
        self.apply_filter_call(&crate::api::filter::remove_share(
            self.deployment,
            id,
            permission_id,
        ))
    }
}

/// What a recording without the scheme files answers: the account may not
/// read them, which is what most accounts are told. The shared fixtures record
/// none, so every test that does not ask for a scheme pulls without one.
fn scheme_refused(file: &str) -> JiredError {
    JiredError::auth(format!(
        "{file} was not recorded: the account may not read the permission scheme (HTTP 403)"
    ))
    .with_detail("status", 403)
    .with_hint(FIXTURE_HINT)
}

impl FixtureClient {
    /// The groups on record: the directory's, when this recording has one, so
    /// that the group commands and the permission scheme see the same groups;
    /// otherwise `groups.json`, written as names (Data Center) or as
    /// `{name, id}` (Cloud).
    fn stored_groups(&self) -> Vec<GroupRef> {
        if let Some(dir) = read_json(&self.dir, "directory.json") {
            return dir["groups"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|g| {
                    Some(GroupRef {
                        name: g.get("name")?.as_str()?.to_string(),
                        id: g.get("id").and_then(Value::as_str).map(str::to_string),
                    })
                })
                .collect();
        }
        read_json(&self.dir, "groups.json")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|g| match g {
                Value::String(name) => Some(GroupRef {
                    name: name.clone(),
                    id: None,
                }),
                other => Some(GroupRef {
                    name: other.get("name")?.as_str()?.to_string(),
                    id: other.get("id").and_then(Value::as_str).map(str::to_string),
                }),
            })
            .collect()
    }

    /// A grant's holder as the server would answer it: the role's name, the
    /// group, the user beside the parameter that names them. One that names
    /// nothing the recording has is refused as the server refuses it.
    fn expand_holder(&self, holder: &mut Value) -> Result<()> {
        let parameter = holder["parameter"].as_str().unwrap_or_default().to_string();
        let kind = holder["type"].as_str().unwrap_or_default().to_string();
        match kind.as_str() {
            "group" => {
                if !self
                    .stored_groups()
                    .iter()
                    .any(|g| g.name.eq_ignore_ascii_case(&parameter))
                {
                    return Err(bad_request(&format!("Group {parameter} does not exist.")));
                }
                holder["group"] = json!({ "name": parameter });
            }
            "projectRole" => {
                let roles = read_json(&self.dir, "roles.json")
                    .map(|v| crate::api::permissions::roles_from_json(&v))
                    .unwrap_or_default();
                let Some(role) = roles.iter().find(|r| r.id == parameter) else {
                    return Err(bad_request(&format!(
                        "Project role {parameter} does not exist."
                    )));
                };
                holder["projectRole"] =
                    json!({ "id": role.id.parse::<u64>().ok(), "name": role.name });
            }
            "user" => {
                let user = self
                    .stored_holder_users()
                    .into_iter()
                    .find(|u| u.key.as_deref() == Some(parameter.as_str()) || u.id == parameter);
                let Some(user) = user else {
                    return Err(bad_request(&format!("User {parameter} does not exist.")));
                };
                holder["user"] = match self.deployment {
                    Deployment::DataCenter => {
                        json!({ "name": user.id, "key": user.key, "displayName": user.display_name })
                    }
                    Deployment::Cloud => {
                        json!({ "accountId": user.id, "displayName": user.display_name })
                    }
                };
            }
            _ => {}
        }
        Ok(())
    }

    /// Every scheme on record, each as the server sends one with its grants.
    fn stored_schemes(&self) -> Result<Vec<Value>> {
        read_json(&self.dir, "permissionschemes.json")
            .and_then(|v| v.as_array().cloned())
            .ok_or_else(|| scheme_refused("permissionschemes.json"))
    }

    /// Put the scheme back on disk, so the next `jired` in the same test reads
    /// what this one wrote — in the list of every scheme too, when this
    /// recording has one, so that the two never disagree.
    fn save_scheme(&self, scheme: &Value) {
        if let Ok(text) = serde_json::to_string_pretty(scheme) {
            let _ = std::fs::write(self.dir.join("permissionscheme.json"), text);
        }
        if let Ok(mut all) = self.stored_schemes() {
            for s in all.iter_mut().filter(|s| s["id"] == scheme["id"]) {
                *s = scheme.clone();
            }
            self.save_schemes(&all);
        }
    }

    fn save_schemes(&self, all: &[Value]) {
        if let Ok(text) = serde_json::to_string_pretty(all) {
            let _ = std::fs::write(self.dir.join("permissionschemes.json"), text);
        }
    }

    /// Record a planned scheme call, and the schemes to change if it is
    /// carried out.
    fn scheme_write(&self, call: &crate::api::filter::Call) -> Result<Option<Vec<Value>>> {
        self.record(call.method, &call.path, call.body.clone())?;
        if !self.applies(call.method, &call.path) {
            return Ok(None);
        }
        self.stored_schemes().map(Some)
    }

    fn scheme_index(all: &[Value], id: &str) -> Result<usize> {
        all.iter()
            .position(|s| crate::api::filter::id_of(&s["id"]).as_deref() == Some(id))
            .ok_or_else(|| no_such_scheme(id))
    }

    /// The id of the scheme the project uses, as `permissionscheme.json` says.
    fn assigned_scheme_id(&self) -> Option<String> {
        read_json(&self.dir, "permissionscheme.json")
            .and_then(|v| crate::api::filter::id_of(&v["id"]))
    }

    /// The people a `user` holder can name: `{id, key, display_name}`.
    fn stored_holder_users(&self) -> Vec<HolderUser> {
        read_json(&self.dir, "permission-users.json")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|u| {
                let field = |name: &str| u.get(name).and_then(Value::as_str).map(str::to_string);
                Some(HolderUser {
                    id: field("id")?,
                    key: field("key"),
                    display_name: field("display_name"),
                })
            })
            .collect()
    }
}

#[async_trait]
impl Permissions for FixtureClient {
    async fn permission_scheme(&self, _project: &str) -> Result<PermissionScheme> {
        let v = read_json(&self.dir, "permissionscheme.json")
            .ok_or_else(|| scheme_refused("permissionscheme.json"))?;
        crate::api::permissions::scheme_from_json(&v)
            .ok_or_else(|| JiredError::usage("permissionscheme.json is not a scheme"))
    }

    async fn permission_schemes(&self) -> Result<Vec<SchemeSummary>> {
        let list = json!({ "permissionSchemes": self.stored_schemes()? });
        Ok(crate::api::permissions::scheme_list_from_json(&list))
    }

    async fn permission_scheme_by_id(&self, id: &str) -> Result<PermissionScheme> {
        self.stored_schemes()?
            .iter()
            .find(|s| crate::api::filter::id_of(&s["id"]).as_deref() == Some(id))
            .and_then(crate::api::permissions::scheme_from_json)
            .ok_or_else(|| no_such_scheme(id))
    }

    async fn permission_catalog(&self) -> Result<Vec<PermissionDef>> {
        let v = read_json(&self.dir, "permissions.json")
            .ok_or_else(|| scheme_refused("permissions.json"))?;
        Ok(crate::api::permissions::catalog_from_json(&v))
    }

    async fn project_roles(&self, _project: &str) -> Result<Vec<ProjectRole>> {
        let v = read_json(&self.dir, "roles.json").ok_or_else(|| scheme_refused("roles.json"))?;
        Ok(crate::api::permissions::roles_from_json(&v))
    }

    async fn find_group(&self, name: &str) -> Result<Option<GroupRef>> {
        Ok(self
            .stored_groups()
            .into_iter()
            .find(|g| g.name.eq_ignore_ascii_case(name)))
    }

    async fn find_user(&self, id: &str) -> Result<Option<HolderUser>> {
        Ok(self.stored_holder_users().into_iter().find(|u| u.id == id))
    }

    /// Added to `permissionscheme.json` the way the server would hold it,
    /// expanded, so the next read names the holder as a real one does.
    async fn add_permission_grant(&self, scheme_id: &str, grant: &GrantInput) -> Result<()> {
        let call = crate::api::permissions::add_grant(self.deployment, scheme_id, grant);
        self.record(call.method, &call.path, call.body.clone())?;
        if !self.applies(call.method, &call.path) {
            return Ok(());
        }
        let mut scheme = read_json(&self.dir, "permissionscheme.json")
            .ok_or_else(|| scheme_refused("permissionscheme.json"))?;
        let mut holder = call.body["holder"].clone();
        self.expand_holder(&mut holder)?;
        let grants = scheme["permissions"]
            .as_array_mut()
            .ok_or_else(|| JiredError::usage("permissionscheme.json has no permissions"))?;
        let same = |g: &Value| {
            g["permission"] == call.body["permission"]
                && g["holder"]["type"] == holder["type"]
                && g["holder"].get("parameter") == holder.get("parameter")
        };
        if !grants.iter().any(same) {
            let id: u64 = self.next_id().parse().unwrap_or_default();
            grants.push(json!({ "id": id, "holder": holder, "permission": grant.permission }));
        }
        self.save_scheme(&scheme);
        Ok(())
    }

    async fn delete_permission_grant(&self, scheme_id: &str, grant_id: &str) -> Result<()> {
        let call = crate::api::permissions::delete_grant(self.deployment, scheme_id, grant_id);
        self.record(call.method, &call.path, Value::Null)?;
        if !self.applies(call.method, &call.path) {
            return Ok(());
        }
        let mut scheme = read_json(&self.dir, "permissionscheme.json")
            .ok_or_else(|| scheme_refused("permissionscheme.json"))?;
        let grants = scheme["permissions"]
            .as_array_mut()
            .ok_or_else(|| JiredError::usage("permissionscheme.json has no permissions"))?;
        let before = grants.len();
        grants.retain(|g| {
            g.get("id").and_then(crate::api::filter::id_of).as_deref() != Some(grant_id)
        });
        if grants.len() == before {
            return Err(JiredError::usage(format!("no grant with id {grant_id}"))
                .with_detail("status", 404)
                .with_hint(FIXTURE_HINT));
        }
        self.save_scheme(&scheme);
        Ok(())
    }

    async fn create_permission_scheme(
        &self,
        name: &str,
        description: Option<&str>,
        grants: &[Value],
    ) -> Result<()> {
        let call =
            crate::api::permissions::create_scheme(self.deployment, name, description, grants);
        let Some(mut all) = self.scheme_write(&call)? else {
            return Ok(());
        };
        if all.iter().any(|s| {
            s["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        }) {
            return Err(bad_request(&format!(
                "A permission scheme with name '{name}' already exists."
            )));
        }
        // Stored as a server answers it, not as it was sent: a copied role
        // grant reads back with the role's name, as the source's does.
        let mut stored = Vec::new();
        for g in call.body["permissions"].as_array().into_iter().flatten() {
            let mut holder = g["holder"].clone();
            self.expand_holder(&mut holder)?;
            let id: u64 = self.next_id().parse().unwrap_or_default();
            stored.push(json!({ "id": id, "holder": holder, "permission": g["permission"] }));
        }
        let id: u64 = self.next_id().parse().unwrap_or_default();
        all.push(json!({
            "id": id,
            "name": name,
            "description": description,
            "permissions": stored,
        }));
        self.save_schemes(&all);
        Ok(())
    }

    /// As a server does: a `permissions` member in the body replaces every
    /// grant, which is why jired never sends one.
    async fn update_permission_scheme(
        &self,
        id: &str,
        name: &str,
        description: Option<&str>,
    ) -> Result<()> {
        let call = crate::api::permissions::update_scheme(self.deployment, id, name, description);
        let Some(mut all) = self.scheme_write(&call)? else {
            return Ok(());
        };
        let i = Self::scheme_index(&all, id)?;
        all[i]["name"] = call.body["name"].clone();
        all[i]["description"] = call.body["description"].clone();
        if let Some(grants) = call.body.get("permissions") {
            all[i]["permissions"] = grants.clone();
        }
        let scheme = all[i].clone();
        self.save_schemes(&all);
        if self.assigned_scheme_id().as_deref() == Some(id) {
            if let Ok(text) = serde_json::to_string_pretty(&scheme) {
                let _ = std::fs::write(self.dir.join("permissionscheme.json"), text);
            }
        }
        Ok(())
    }

    async fn delete_permission_scheme(&self, id: &str) -> Result<()> {
        let call = crate::api::permissions::delete_scheme(self.deployment, id);
        let Some(mut all) = self.scheme_write(&call)? else {
            return Ok(());
        };
        let i = Self::scheme_index(&all, id)?;
        if self.assigned_scheme_id().as_deref() == Some(id) {
            return Err(bad_request("the scheme is used by a project"));
        }
        all.remove(i);
        self.save_schemes(&all);
        Ok(())
    }

    async fn assign_permission_scheme(&self, project: &str, id: &str) -> Result<()> {
        let call = crate::api::permissions::assign_scheme(self.deployment, project, id);
        let Some(all) = self.scheme_write(&call)? else {
            return Ok(());
        };
        let i = Self::scheme_index(&all, id)?;
        if let Ok(text) = serde_json::to_string_pretty(&all[i]) {
            let _ = std::fs::write(self.dir.join("permissionscheme.json"), text);
        }
        Ok(())
    }
}

/// The rows of a listing, which a fixture may write as the server's wrapper
/// object or as a bare array.
fn values_of(v: &Value, field: &str) -> Vec<Value> {
    match v {
        Value::Object(o) => o
            .get(field)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        Value::Array(a) => a.clone(),
        _ => Vec::new(),
    }
}

/// Evaluate the small JQL subset jired itself generates.
///
/// Deliberately not a JQL engine: it understands `project`, `key in (...)` and
/// `updated >=`, which is exactly what fetch builds, and matches everything else
/// so a hand-written fixture query is never silently empty.
fn jql_matches(jql: &str, issue: &Value, zone: chrono::FixedOffset) -> bool {
    let key = issue.get("key").and_then(Value::as_str).unwrap_or("");
    let lower = jql.to_lowercase();

    if let Some(rest) = lower.split("project = ").nth(1) {
        let want = rest
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches(|c| c == '"' || c == '\'');
        let project = key.split('-').next().unwrap_or("");
        if !want.is_empty() && !project.eq_ignore_ascii_case(want) {
            return false;
        }
    }

    if let Some(start) = lower.find("key in (") {
        let rest = &jql[start + "key in (".len()..];
        if let Some(end) = rest.find(')') {
            let wanted: Vec<String> = rest[..end]
                .split(',')
                .map(|k| k.trim().trim_matches('"').to_uppercase())
                .collect();
            if !wanted.iter().any(|w| w == key) {
                return false;
            }
        }
    }

    // `watcher = currentUser()` is how `jired watch` asks which issues it
    // already watches; the fixture answers from the flag its own watch call set.
    if lower.contains("watcher = currentuser()") {
        let watching = issue
            .pointer("/fields/watches/isWatching")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if !watching {
            return false;
        }
    }

    if let Some(start) = lower.find("updated >= ") {
        let rest = jql[start + "updated >= ".len()..].trim_start();
        let quoted = rest.trim_start_matches('"');
        if let Some(end) = quoted.find('"') {
            if let Some(since) = parse_since(&quoted[..end], zone) {
                let updated = issue
                    .get("fields")
                    .and_then(|f| f.get("updated"))
                    .and_then(Value::as_str)
                    .and_then(parse_timestamp);
                if let Some(u) = updated {
                    if u < since {
                        return false;
                    }
                }
            }
        }
    }
    true
}

/// A JQL date literal, read as a live Jira reads it: a bare wall time is in
/// the zone of the profile asking.
fn parse_since(s: &str, zone: chrono::FixedOffset) -> Option<DateTime<Utc>> {
    parse_timestamp(s).or_else(|| {
        chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M")
            .ok()
            .and_then(|dt| dt.and_local_timezone(zone).single())
            .map(|dt| dt.with_timezone(&Utc))
    })
}

impl FixtureClient {
    /// The roles on record with their members, as the server sends each.
    fn stored_project_roles(&self) -> Result<Vec<Value>> {
        read_json(&self.dir, "project-roles.json")
            .and_then(|v| v.as_array().cloned())
            .ok_or_else(|| scheme_refused("project-roles.json"))
    }

    /// Put the roles back on disk, and `roles.json` — the project's listing,
    /// name → URL — in step with them, since the permission scheme reads that.
    fn save_project_roles(&self, roles: &[Value]) {
        let listing: serde_json::Map<String, Value> = roles
            .iter()
            .filter_map(|r| Some((r["name"].as_str()?.to_string(), r["self"].clone())))
            .collect();
        for (name, value) in [
            ("project-roles.json", Value::Array(roles.to_vec())),
            ("roles.json", Value::Object(listing)),
        ] {
            if let Ok(text) = serde_json::to_string_pretty(&value) {
                let _ = std::fs::write(self.dir.join(name), text);
            }
        }
    }

    /// Record a planned role call, and the roles to change if it is carried out.
    fn role_write(&self, call: &crate::api::filter::Call) -> Result<Option<Vec<Value>>> {
        self.record(call.method, &call.path, call.body.clone())?;
        if !self.applies(call.method, &call.path) {
            return Ok(None);
        }
        self.stored_project_roles().map(Some)
    }

    fn role_index(roles: &[Value], id: &str) -> Result<usize> {
        roles
            .iter()
            .position(|r| crate::api::filter::id_of(&r["id"]).as_deref() == Some(id))
            .ok_or_else(|| {
                JiredError::usage(format!("No project role with id {id} (HTTP 404)"))
                    .with_detail("status", 404)
            })
    }

    /// Whether an actor in a role's payload is this member.
    fn is_actor(actor: &Value, member: &RoleMember) -> bool {
        let user = actor["type"] == "atlassian-user-role-actor";
        match member.kind {
            RoleMemberKind::User => {
                user && (actor["name"].as_str() == Some(member.name.as_str())
                    || actor
                        .pointer("/actorUser/accountId")
                        .and_then(Value::as_str)
                        == Some(member.name.as_str()))
            }
            RoleMemberKind::Group => {
                !user
                    && (actor["name"].as_str() == Some(member.name.as_str())
                        || member.group_id.is_some()
                            && actor.pointer("/actorGroup/groupId").and_then(Value::as_str)
                                == member.group_id.as_deref())
            }
        }
    }

    /// An actor in the server's shape for this deployment.
    fn actor_for(&self, member: &RoleMember) -> Result<Value> {
        let id: u64 = self.next_id().parse().unwrap_or_default();
        match member.kind {
            RoleMemberKind::User => {
                let user = self
                    .stored_holder_users()
                    .into_iter()
                    .find(|u| u.id == member.name)
                    .ok_or_else(|| {
                        bad_request(&format!("User '{}' does not exist.", member.name))
                    })?;
                let shown = user.display_name.unwrap_or_else(|| user.id.clone());
                Ok(match self.deployment {
                    Deployment::DataCenter => json!({"id": id, "displayName": shown,
                        "type": "atlassian-user-role-actor", "name": user.id}),
                    Deployment::Cloud => json!({"id": id, "displayName": shown,
                        "type": "atlassian-user-role-actor", "actorUser": {"accountId": user.id}}),
                })
            }
            RoleMemberKind::Group => {
                let group = self
                    .stored_groups()
                    .into_iter()
                    .find(|g| {
                        g.name.eq_ignore_ascii_case(&member.name)
                            || (member.group_id.is_some() && g.id == member.group_id)
                    })
                    .ok_or_else(|| {
                        bad_request(&format!("Group '{}' does not exist.", member.name))
                    })?;
                Ok(match self.deployment {
                    Deployment::DataCenter => json!({"id": id, "displayName": group.name,
                        "type": "atlassian-group-role-actor", "name": group.name}),
                    Deployment::Cloud => json!({"id": id, "displayName": group.name,
                        "type": "atlassian-group-role-actor", "name": group.name,
                        "actorGroup": {"name": group.name, "displayName": group.name,
                                       "groupId": group.id}}),
                })
            }
        }
    }
}

#[async_trait]
impl Roles for FixtureClient {
    async fn roles(&self) -> Result<Vec<ProjectRole>> {
        let list = Value::Array(self.stored_project_roles()?);
        Ok(crate::api::roles::role_list_from_json(&list))
    }

    async fn role_members(&self, _project: &str, role_id: &str) -> Result<RoleMembers> {
        self.stored_project_roles()?
            .iter()
            .find(|r| crate::api::filter::id_of(&r["id"]).as_deref() == Some(role_id))
            .and_then(crate::api::roles::role_members_from_json)
            .ok_or_else(|| {
                JiredError::usage(format!("No project role with id {role_id} (HTTP 404)"))
                    .with_detail("status", 404)
            })
    }

    async fn create_role(&self, name: &str, description: Option<&str>) -> Result<()> {
        let call = crate::api::roles::create_role(self.deployment, name, description);
        let Some(mut roles) = self.role_write(&call)? else {
            return Ok(());
        };
        if roles.iter().any(|r| {
            r["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        }) {
            return Err(bad_request(&format!(
                "A project role with name '{name}' already exists."
            )));
        }
        let id = self.next_id();
        // The new role's URL is shaped as its neighbours' are.
        let base = roles
            .first()
            .and_then(|r| r["self"].as_str())
            .and_then(|s| s.rsplit_once('/'))
            .map(|(head, _)| head.to_string())
            .unwrap_or_default();
        roles.push(json!({
            "self": format!("{base}/{id}"),
            "name": name,
            "id": id.parse::<u64>().unwrap_or_default(),
            "description": description,
            "actors": [],
        }));
        self.save_project_roles(&roles);
        Ok(())
    }

    async fn update_role(
        &self,
        id: &str,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<()> {
        let call = crate::api::roles::update_role(self.deployment, id, name, description);
        let Some(mut roles) = self.role_write(&call)? else {
            return Ok(());
        };
        let i = Self::role_index(&roles, id)?;
        if let Some(name) = name {
            roles[i]["name"] = json!(name);
        }
        if let Some(text) = description {
            roles[i]["description"] = json!(text);
        }
        self.save_project_roles(&roles);
        Ok(())
    }

    /// The swap moves nothing here: members are per project, and what it hands
    /// over — a place in schemes — is not something this recording holds.
    async fn delete_role(&self, id: &str, swap: Option<&str>) -> Result<()> {
        let call = crate::api::roles::delete_role(self.deployment, id, swap);
        let Some(mut roles) = self.role_write(&call)? else {
            return Ok(());
        };
        let i = Self::role_index(&roles, id)?;
        roles.remove(i);
        self.save_project_roles(&roles);
        Ok(())
    }

    async fn add_role_member(
        &self,
        project: &str,
        role_id: &str,
        member: &RoleMember,
    ) -> Result<()> {
        let call = crate::api::roles::add_member(self.deployment, project, role_id, member);
        let Some(mut roles) = self.role_write(&call)? else {
            return Ok(());
        };
        let i = Self::role_index(&roles, role_id)?;
        let actor = self.actor_for(member)?;
        let actors = roles[i]["actors"]
            .as_array_mut()
            .ok_or_else(|| JiredError::usage("project-roles.json: a role without actors"))?;
        if !actors.iter().any(|a| Self::is_actor(a, member)) {
            actors.push(actor);
        }
        self.save_project_roles(&roles);
        Ok(())
    }

    async fn remove_role_member(
        &self,
        project: &str,
        role_id: &str,
        member: &RoleMember,
    ) -> Result<()> {
        let call = crate::api::roles::remove_member(self.deployment, project, role_id, member);
        let Some(mut roles) = self.role_write(&call)? else {
            return Ok(());
        };
        let i = Self::role_index(&roles, role_id)?;
        let actors = roles[i]["actors"]
            .as_array_mut()
            .ok_or_else(|| JiredError::usage("project-roles.json: a role without actors"))?;
        let before = actors.len();
        actors.retain(|a| !Self::is_actor(a, member));
        if actors.len() == before {
            return Err(JiredError::usage(format!(
                "{} is not in project role {role_id} (HTTP 404)",
                member.spelling()
            ))
            .with_detail("status", 404));
        }
        self.save_project_roles(&roles);
        Ok(())
    }
}

fn no_such_scheme(id: &str) -> JiredError {
    JiredError::usage(format!("No permission scheme with id {id} (HTTP 404)"))
        .with_detail("status", 404)
}

impl FixtureClient {
    /// The screens on record, in jired's own normal form: the snapshot's
    /// `scheme`, `screen_schemes` and `screens`, and the `available` fields.
    fn stored_screens(&self) -> Result<Value> {
        read_json(&self.dir, "screens.json").ok_or_else(|| scheme_refused("screens.json"))
    }

    fn save_screens(&self, v: &Value) {
        if let Ok(text) = serde_json::to_string_pretty(v) {
            let _ = std::fs::write(self.dir.join("screens.json"), text);
        }
    }

    /// Record a planned screen call, and the recording and the screen's index
    /// in it, if the call is carried out.
    fn screen_write(
        &self,
        call: &crate::api::filter::Call,
        screen_id: &str,
    ) -> Result<Option<(Value, usize)>> {
        self.record(call.method, &call.path, call.body.clone())?;
        if !self.applies(call.method, &call.path) {
            return Ok(None);
        }
        let v = self.stored_screens()?;
        let i = v["screens"]
            .as_array()
            .and_then(|a| a.iter().position(|s| s["id"].as_str() == Some(screen_id)))
            .ok_or_else(|| {
                JiredError::usage(format!("No screen with id {screen_id} (HTTP 404)"))
                    .with_detail("status", 404)
            })?;
        Ok(Some((v, i)))
    }

    fn tab_index(screen: &Value, tab_id: &str) -> Result<usize> {
        screen["tabs"]
            .as_array()
            .and_then(|a| a.iter().position(|t| t["id"].as_str() == Some(tab_id)))
            .ok_or_else(|| {
                JiredError::usage(format!("No tab with id {tab_id} (HTTP 404)"))
                    .with_detail("status", 404)
            })
    }

    fn stored_screen(&self, id: &str) -> Result<Screen> {
        let v = self.stored_screens()?;
        v["screens"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["id"].as_str() == Some(id))
            .and_then(|s| serde_json::from_value(s.clone()).ok())
            .ok_or_else(|| {
                JiredError::usage(format!("No screen with id {id} (HTTP 404)"))
                    .with_detail("status", 404)
            })
    }
}

#[async_trait]
impl Screens for FixtureClient {
    async fn screen_wiring(&self, _project: &str) -> Result<ScreenWiring> {
        let v = self.stored_screens()?;
        let bad = || JiredError::usage("screens.json is not in the shape a snapshot has");
        let screen_names = v["screens"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                Some((
                    s["id"].as_str()?.to_string(),
                    s["name"].as_str()?.to_string(),
                ))
            })
            .collect();
        Ok(ScreenWiring {
            scheme: serde_json::from_value(v["scheme"].clone()).map_err(|_| bad())?,
            screen_schemes: serde_json::from_value(v["screen_schemes"].clone())
                .map_err(|_| bad())?,
            screen_names,
        })
    }

    async fn screen_tabs(&self, screen_id: &str) -> Result<Vec<ScreenTab>> {
        Ok(self.stored_screen(screen_id)?.tabs)
    }

    async fn screen_available_fields(&self, screen_id: &str) -> Result<Vec<ScreenField>> {
        self.stored_screen(screen_id)?;
        Ok(serde_json::from_value(self.stored_screens()?["available"].clone()).unwrap_or_default())
    }

    async fn add_screen_tab(&self, screen_id: &str, name: &str) -> Result<ScreenTab> {
        let call = crate::api::screens::add_tab(self.deployment, screen_id, name);
        let id = self.next_id();
        let tab = ScreenTab {
            id: id.clone(),
            name: name.to_string(),
            fields: Vec::new(),
        };
        let Some((mut v, i)) = self.screen_write(&call, screen_id)? else {
            return Ok(tab);
        };
        let tabs = v["screens"][i]["tabs"]
            .as_array_mut()
            .expect("a screen has tabs");
        if tabs.iter().any(|t| t["name"].as_str() == Some(name)) {
            return Err(bad_request(&format!(
                "Screen already has a tab named '{name}'."
            )));
        }
        tabs.push(json!({ "id": id, "name": name, "fields": [] }));
        self.save_screens(&v);
        Ok(tab)
    }

    async fn rename_screen_tab(&self, screen_id: &str, tab_id: &str, name: &str) -> Result<()> {
        let call = crate::api::screens::rename_tab(self.deployment, screen_id, tab_id, name);
        let Some((mut v, i)) = self.screen_write(&call, screen_id)? else {
            return Ok(());
        };
        let t = Self::tab_index(&v["screens"][i], tab_id)?;
        let taken = v["screens"][i]["tabs"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|x| x["name"].as_str() == Some(name) && x["id"].as_str() != Some(tab_id));
        if taken {
            return Err(bad_request(&format!(
                "Screen already has a tab named '{name}'."
            )));
        }
        v["screens"][i]["tabs"][t]["name"] = json!(name);
        self.save_screens(&v);
        Ok(())
    }

    /// The fields on a deleted tab are off the screen with it, and can be
    /// added again.
    async fn delete_screen_tab(&self, screen_id: &str, tab_id: &str) -> Result<()> {
        let call = crate::api::screens::delete_tab(self.deployment, screen_id, tab_id);
        let Some((mut v, i)) = self.screen_write(&call, screen_id)? else {
            return Ok(());
        };
        let t = Self::tab_index(&v["screens"][i], tab_id)?;
        if v["screens"][i]["tabs"].as_array().map_or(0, Vec::len) == 1 {
            return Err(bad_request("A screen must have at least one tab."));
        }
        let gone = v["screens"][i]["tabs"]
            .as_array_mut()
            .expect("a screen has tabs")
            .remove(t);
        if let Some(available) = v["available"].as_array_mut() {
            available.extend(gone["fields"].as_array().into_iter().flatten().cloned());
        }
        self.save_screens(&v);
        Ok(())
    }

    async fn move_screen_tab(&self, screen_id: &str, tab_id: &str, pos: usize) -> Result<()> {
        let call = crate::api::screens::move_tab(self.deployment, screen_id, tab_id, pos);
        let Some((mut v, i)) = self.screen_write(&call, screen_id)? else {
            return Ok(());
        };
        let t = Self::tab_index(&v["screens"][i], tab_id)?;
        let tabs = v["screens"][i]["tabs"]
            .as_array_mut()
            .expect("a screen has tabs");
        let tab = tabs.remove(t);
        tabs.insert(pos.min(tabs.len()), tab);
        self.save_screens(&v);
        Ok(())
    }

    /// Only a field the screen can take, and not one it already has: a field
    /// is on a screen once, on one tab.
    async fn add_screen_field(&self, screen_id: &str, tab_id: &str, field_id: &str) -> Result<()> {
        let call = crate::api::screens::add_field(self.deployment, screen_id, tab_id, field_id);
        let Some((mut v, i)) = self.screen_write(&call, screen_id)? else {
            return Ok(());
        };
        let t = Self::tab_index(&v["screens"][i], tab_id)?;
        let on_screen = v["screens"][i]["tabs"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|x| x["fields"].as_array().into_iter().flatten())
            .any(|f| f["id"].as_str() == Some(field_id));
        if on_screen {
            return Err(bad_request(&format!(
                "Field '{field_id}' is already on the screen."
            )));
        }
        let available = v["available"].as_array_mut();
        let Some(k) = available
            .as_ref()
            .and_then(|a| a.iter().position(|f| f["id"].as_str() == Some(field_id)))
        else {
            return Err(bad_request(&format!(
                "Field '{field_id}' cannot be added to the screen."
            )));
        };
        let field = v["available"].as_array_mut().expect("checked").remove(k);
        v["screens"][i]["tabs"][t]["fields"]
            .as_array_mut()
            .expect("a tab has fields")
            .push(field);
        self.save_screens(&v);
        Ok(())
    }

    async fn remove_screen_field(
        &self,
        screen_id: &str,
        tab_id: &str,
        field_id: &str,
    ) -> Result<()> {
        let call = crate::api::screens::remove_field(self.deployment, screen_id, tab_id, field_id);
        let Some((mut v, i)) = self.screen_write(&call, screen_id)? else {
            return Ok(());
        };
        let t = Self::tab_index(&v["screens"][i], tab_id)?;
        let fields = v["screens"][i]["tabs"][t]["fields"]
            .as_array_mut()
            .expect("a tab has fields");
        let Some(k) = fields
            .iter()
            .position(|f| f["id"].as_str() == Some(field_id))
        else {
            return Err(JiredError::usage(format!(
                "Field '{field_id}' is not on tab {tab_id} (HTTP 404)"
            ))
            .with_detail("status", 404));
        };
        let field = fields.remove(k);
        if let Some(available) = v["available"].as_array_mut() {
            available.push(field);
        }
        self.save_screens(&v);
        Ok(())
    }

    async fn move_screen_field(
        &self,
        screen_id: &str,
        tab_id: &str,
        field_id: &str,
        place: &crate::api::screens::FieldPlace,
    ) -> Result<()> {
        let call =
            crate::api::screens::move_field(self.deployment, screen_id, tab_id, field_id, place);
        let Some((mut v, i)) = self.screen_write(&call, screen_id)? else {
            return Ok(());
        };
        let t = Self::tab_index(&v["screens"][i], tab_id)?;
        let fields = v["screens"][i]["tabs"][t]["fields"]
            .as_array_mut()
            .expect("a tab has fields");
        let Some(k) = fields
            .iter()
            .position(|f| f["id"].as_str() == Some(field_id))
        else {
            return Err(bad_request(&format!(
                "Field '{field_id}' is not on the tab."
            )));
        };
        let field = fields.remove(k);
        let at = match place {
            crate::api::screens::FieldPlace::First => 0,
            crate::api::screens::FieldPlace::After(other) => {
                match fields
                    .iter()
                    .position(|f| f["id"].as_str() == Some(other.as_str()))
                {
                    Some(p) => p + 1,
                    None => {
                        return Err(bad_request(&format!("Field '{other}' is not on the tab.")))
                    }
                }
            }
        };
        fields.insert(at, field);
        self.save_screens(&v);
        Ok(())
    }
}

/// What a recording without `directory.json` answers: the account may not
/// browse users and groups. The shared fixtures record none, so every test that
/// does not ask for the directory sees the refusal most accounts get.
fn directory_refused() -> JiredError {
    JiredError::auth("this account may not browse users and groups")
        .with_detail("status", 403)
        .with_hint(FIXTURE_HINT)
}

impl FixtureClient {
    fn stored_directory(&self) -> Result<Value> {
        read_json(&self.dir, "directory.json").ok_or_else(directory_refused)
    }

    /// Put the directory back on disk, so the next `jired` in the same test
    /// reads what this one wrote.
    fn save_directory(&self, dir: &Value) {
        if let Ok(text) = serde_json::to_string_pretty(dir) {
            let _ = std::fs::write(self.dir.join("directory.json"), text);
        }
    }

    /// Record a planned call and say whether to carry it out: `Ok(None)` when
    /// the recording ignores it, the directory when it does not.
    fn directory_write(&self, call: &crate::api::filter::Call) -> Result<Option<Value>> {
        self.record(call.method, &call.path, call.body.clone())?;
        if !self.applies(call.method, &call.path) {
            return Ok(None);
        }
        self.stored_directory().map(Some)
    }

    /// Where a group is in `directory.json`: by id on Cloud when there is one,
    /// by name otherwise.
    fn group_index(&self, dir: &Value, group: &GroupRef) -> Option<usize> {
        dir["groups"].as_array()?.iter().position(|g| {
            match (self.deployment, group.id.as_deref()) {
                (Deployment::Cloud, Some(id)) => g["id"].as_str() == Some(id),
                _ => g["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&group.name)),
            }
        })
    }

    fn user_index(dir: &Value, id: &str) -> Option<usize> {
        dir["users"]
            .as_array()?
            .iter()
            .position(|u| u["id"].as_str() == Some(id))
    }

    /// A user of `directory.json` as the server would describe them; their
    /// groups only when `with_groups`, as only a lookup of one user says.
    fn directory_user(dir: &Value, u: &Value, with_groups: bool) -> Option<DirectoryUser> {
        let field = |name: &str| u.get(name).and_then(Value::as_str).map(str::to_string);
        let id = field("id")?;
        let groups = if with_groups {
            dir["groups"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|g| {
                    g["members"]
                        .as_array()
                        .is_some_and(|m| m.iter().any(|m| m.as_str() == Some(id.as_str())))
                })
                .filter_map(|g| g["name"].as_str().map(str::to_string))
                .collect()
        } else {
            Vec::new()
        };
        let application_roles = if with_groups {
            u["application_roles"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| r.as_str().map(str::to_string))
                .collect()
        } else {
            Vec::new()
        };
        Some(DirectoryUser {
            display_name: field("display_name").unwrap_or_else(|| id.clone()),
            key: field("key"),
            email: field("email"),
            active: u["active"].as_bool().unwrap_or(true),
            groups,
            application_roles,
            id,
        })
    }
}

/// The recording of one catalogue listing, or the refusal a server gives for
/// a project it does not have.
///
/// `issuetypes.json` is what `GET issuetype` answered; `issuetypes-KEY.json`
/// what the project's listing did. Each is the server's own payload, so the
/// parsers that read a server read it.
fn catalog_file(dir: &Path, base: &str, project: Option<&str>) -> Result<Value> {
    let name = match project {
        Some(p) => format!("{base}-{p}.json"),
        None => format!("{base}.json"),
    };
    read_json(dir, &name).ok_or_else(|| match project {
        Some(p) => JiredError::usage(format!(
            "No project could be found with key '{p}'. (HTTP 404)"
        ))
        .with_detail("status", 404),
        None => JiredError::generic(format!("fixture has no {name}")).with_hint(FIXTURE_HINT),
    })
}

#[async_trait]
impl Catalog for FixtureClient {
    async fn issue_types(&self, project: Option<&str>) -> Result<Vec<IssueType>> {
        let v = catalog_file(&self.dir, "issuetypes", project)?;
        Ok(crate::api::catalog::issue_types_from(
            &crate::api::catalog::items(&v),
        ))
    }

    async fn statuses(&self, project: Option<&str>) -> Result<StatusListing> {
        let v = catalog_file(&self.dir, "statuses", project)?;
        Ok(match project {
            Some(_) => crate::api::catalog::project_statuses_from(&v),
            None => StatusListing {
                statuses: crate::api::catalog::statuses_from(&crate::api::catalog::items(&v)),
                by_issue_type: None,
            },
        })
    }

    async fn priorities(&self) -> Result<Vec<Priority>> {
        let v = catalog_file(&self.dir, "priorities", None)?;
        Ok(crate::api::catalog::priorities_from(
            &crate::api::catalog::items(&v),
        ))
    }

    async fn resolutions(&self) -> Result<Vec<Resolution>> {
        let v = catalog_file(&self.dir, "resolutions", None)?;
        Ok(crate::api::catalog::resolutions_from(
            &crate::api::catalog::items(&v),
        ))
    }
}

#[async_trait]
impl Directory for FixtureClient {
    async fn user(&self, id: &str) -> Result<Option<DirectoryUser>> {
        let dir = self.stored_directory()?;
        Ok(dir["users"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|u| u["id"].as_str() == Some(id))
            .and_then(|u| Self::directory_user(&dir, u, true)))
    }

    async fn find_users(&self, text: &str, limit: usize) -> Result<Vec<DirectoryUser>> {
        let dir = self.stored_directory()?;
        let needle = text.to_lowercase();
        Ok(dir["users"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|u| Self::directory_user(&dir, u, false))
            .filter(|u| {
                [Some(&u.id), Some(&u.display_name), u.email.as_ref()]
                    .into_iter()
                    .flatten()
                    .any(|f| f.to_lowercase().contains(&needle))
            })
            .take(limit)
            .collect())
    }

    async fn groups(&self, text: &str) -> Result<Vec<GroupRef>> {
        self.stored_directory()?;
        let needle = text.to_lowercase();
        Ok(self
            .stored_groups()
            .into_iter()
            .filter(|g| g.name.to_lowercase().contains(&needle))
            .collect())
    }

    async fn group_members(
        &self,
        group: &GroupRef,
        start: usize,
        limit: usize,
    ) -> Result<GroupPage> {
        let dir = self.stored_directory()?;
        let found = dir["groups"].as_array().into_iter().flatten().find(|g| {
            match (self.deployment, group.id.as_deref()) {
                (Deployment::Cloud, Some(id)) => g["id"].as_str() == Some(id),
                _ => g["name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&group.name)),
            }
        });
        let Some(found) = found else {
            return Err(no_such_group(&group.name));
        };
        let members: Vec<DirectoryUser> = found["members"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| {
                dir["users"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|u| u["id"] == *id)
            })
            .filter_map(|u| Self::directory_user(&dir, u, false))
            .collect();
        Ok(GroupPage {
            total: members.len(),
            members: members.into_iter().skip(start).take(limit).collect(),
        })
    }

    async fn create_user(&self, user: &NewUser) -> Result<()> {
        let call = crate::api::directory::create_user(self.deployment, user);
        let Some(mut dir) = self.directory_write(&call)? else {
            return Ok(());
        };
        let users = dir["users"].as_array().cloned().unwrap_or_default();
        let entry = match self.deployment {
            Deployment::DataCenter => {
                let name = user.username.clone().unwrap_or_default();
                if users
                    .iter()
                    .any(|u| u["id"].as_str() == Some(name.as_str()))
                {
                    return Err(bad_request("A user with that username already exists."));
                }
                json!({
                    "id": name,
                    "key": format!("JIRAUSER{}", self.next_id()),
                    "display_name": user.display_name,
                    "email": user.email,
                    "active": true,
                    "application_roles": [],
                })
            }
            // An invitation: the site makes the account, and the person names
            // themselves later, so the display name is the address's local part.
            Deployment::Cloud => {
                if users
                    .iter()
                    .any(|u| u["email"].as_str() == Some(user.email.as_str()))
                {
                    return Err(bad_request(
                        "A user with that email address already exists.",
                    ));
                }
                let local = user.email.split('@').next().unwrap_or_default();
                json!({
                    "id": format!("5b{}{local}", self.next_id()),
                    "key": null,
                    "display_name": local,
                    "email": user.email,
                    "active": true,
                    "application_roles": ["Jira Software"],
                })
            }
        };
        match dir["users"].as_array_mut() {
            Some(list) => list.push(entry),
            None => dir["users"] = json!([entry]),
        }
        self.save_directory(&dir);
        Ok(())
    }

    async fn update_user(&self, id: &str, update: &UserUpdate) -> Result<()> {
        let call = crate::api::directory::update_user(self.deployment, id, update);
        let Some(mut dir) = self.directory_write(&call)? else {
            return Ok(());
        };
        let Some(i) = Self::user_index(&dir, id) else {
            return Err(no_such_user(id));
        };
        let user = &mut dir["users"][i];
        if let Some(v) = &update.display_name {
            user["display_name"] = json!(v);
        }
        if let Some(v) = &update.email {
            user["email"] = json!(v);
        }
        if let Some(v) = update.active {
            user["active"] = json!(v);
        }
        if let Some(new) = &update.username {
            user["id"] = json!(new);
            // A rename moves every membership with it, as it does on a server.
            for g in dir["groups"].as_array_mut().into_iter().flatten() {
                for m in g["members"].as_array_mut().into_iter().flatten() {
                    if m.as_str() == Some(id) {
                        *m = json!(new);
                    }
                }
            }
        }
        self.save_directory(&dir);
        Ok(())
    }

    async fn remove_user(&self, id: &str) -> Result<()> {
        let call = crate::api::directory::remove_user(self.deployment, id);
        let Some(mut dir) = self.directory_write(&call)? else {
            return Ok(());
        };
        let Some(i) = Self::user_index(&dir, id) else {
            return Err(no_such_user(id));
        };
        dir["users"].as_array_mut().expect("indexed").remove(i);
        for g in dir["groups"].as_array_mut().into_iter().flatten() {
            if let Some(m) = g["members"].as_array_mut() {
                m.retain(|m| m.as_str() != Some(id));
            }
        }
        self.save_directory(&dir);
        Ok(())
    }

    async fn create_group(&self, name: &str) -> Result<()> {
        let call = crate::api::directory::create_group(self.deployment, name);
        let Some(mut dir) = self.directory_write(&call)? else {
            return Ok(());
        };
        if self
            .stored_groups()
            .iter()
            .any(|g| g.name.eq_ignore_ascii_case(name))
        {
            return Err(bad_request("Group already exists."));
        }
        let id = match self.deployment {
            Deployment::DataCenter => Value::Null,
            Deployment::Cloud => json!(format!("00000000-0000-4000-8000-{:012}", self.next_id())),
        };
        let entry = json!({ "name": name, "id": id, "members": [] });
        match dir["groups"].as_array_mut() {
            Some(list) => list.push(entry),
            None => dir["groups"] = json!([entry]),
        }
        self.save_directory(&dir);
        Ok(())
    }

    async fn remove_group(&self, group: &GroupRef, swap: Option<&GroupRef>) -> Result<()> {
        let call = crate::api::directory::remove_group(self.deployment, group, swap);
        let Some(mut dir) = self.directory_write(&call)? else {
            return Ok(());
        };
        let Some(i) = self.group_index(&dir, group) else {
            return Err(no_such_group(&group.name));
        };
        let removed = dir["groups"].as_array_mut().expect("indexed").remove(i);
        if let Some(swap) = swap {
            let Some(j) = self.group_index(&dir, swap) else {
                return Err(no_such_group(&swap.name));
            };
            let members = dir["groups"][j]["members"]
                .as_array_mut()
                .expect("a group has members");
            for m in removed["members"].as_array().into_iter().flatten() {
                if !members.contains(m) {
                    members.push(m.clone());
                }
            }
        }
        self.save_directory(&dir);
        Ok(())
    }

    async fn add_group_member(&self, group: &GroupRef, user_id: &str) -> Result<()> {
        let call = crate::api::directory::add_member(self.deployment, group, user_id);
        let Some(mut dir) = self.directory_write(&call)? else {
            return Ok(());
        };
        let Some(i) = self.group_index(&dir, group) else {
            return Err(bad_request(&format!(
                "Group {} does not exist.",
                group.name
            )));
        };
        if Self::user_index(&dir, user_id).is_none() {
            return Err(bad_request(&format!("User {user_id} does not exist.")));
        }
        let members = dir["groups"][i]["members"]
            .as_array_mut()
            .expect("a group has members");
        if members.iter().any(|m| m.as_str() == Some(user_id)) {
            return Err(bad_request(&format!(
                "Cannot add user. User is already a member of {}",
                group.name
            )));
        }
        members.push(json!(user_id));
        self.save_directory(&dir);
        Ok(())
    }

    async fn remove_group_member(&self, group: &GroupRef, user_id: &str) -> Result<()> {
        let call = crate::api::directory::remove_member(self.deployment, group, user_id);
        let Some(mut dir) = self.directory_write(&call)? else {
            return Ok(());
        };
        let Some(i) = self.group_index(&dir, group) else {
            return Err(no_such_group(&group.name));
        };
        let members = dir["groups"][i]["members"]
            .as_array_mut()
            .expect("a group has members");
        let before = members.len();
        members.retain(|m| m.as_str() != Some(user_id));
        if members.len() == before {
            return Err(bad_request(&format!(
                "User {user_id} is not a member of {}",
                group.name
            )));
        }
        self.save_directory(&dir);
        Ok(())
    }
}

fn no_such_user(id: &str) -> JiredError {
    JiredError::usage(format!("The user named '{id}' does not exist (HTTP 404)"))
        .with_detail("status", 404)
}

fn no_such_group(name: &str) -> JiredError {
    JiredError::usage(format!("Specified group does not exist: {name} (HTTP 404)"))
        .with_detail("status", 404)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc() -> chrono::FixedOffset {
        chrono::FixedOffset::east_opt(0).unwrap()
    }

    #[test]
    fn jql_project_filter() {
        let a = json!({"key": "PROJ-1", "fields": {}});
        let b = json!({"key": "OTHER-1", "fields": {}});
        assert!(jql_matches("project = PROJ", &a, utc()));
        assert!(!jql_matches("project = PROJ", &b, utc()));
        assert!(jql_matches("project = \"PROJ\" ORDER BY key", &a, utc()));
    }

    #[test]
    fn jql_key_list_filter() {
        let a = json!({"key": "PROJ-1", "fields": {}});
        assert!(jql_matches("key in (PROJ-1, PROJ-2)", &a, utc()));
        assert!(!jql_matches("key in (PROJ-3)", &a, utc()));
    }

    #[test]
    fn jql_incremental_filter() {
        let old = json!({"key": "PROJ-1", "fields": {"updated": "2026-01-01T00:00:00.000+0000"}});
        let new = json!({"key": "PROJ-2", "fields": {"updated": "2026-08-16T00:00:00.000+0000"}});
        let q = "project = PROJ AND updated >= \"2026-06-01 00:00\"";
        assert!(!jql_matches(q, &old, utc()));
        assert!(jql_matches(q, &new, utc()));
    }

    #[test]
    fn jql_left_open_is_refused_as_the_server_refuses_it() {
        assert!(jql_error("project = TSK AND (labels IS EMPTY OR labels != regular)").is_none());
        assert!(jql_error("summary !~ \"RELEASE (draft\"").is_none());
        assert!(jql_error("project = TSK AND (labels IS EMPTY").is_some());
        assert!(jql_error("summary ~ \"RELEASE").is_some());
        assert!(jql_error("project = TSK)").is_some());
    }

    #[test]
    fn unknown_jql_matches_everything_rather_than_nothing() {
        let a = json!({"key": "PROJ-1", "fields": {}});
        assert!(jql_matches("labels = urgent AND cf[123] ~ x", &a, utc()));
    }
}
