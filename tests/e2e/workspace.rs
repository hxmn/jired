//! The workspace every scenario starts from: jired on recorded fixtures.

use crate::sandbox;
use assert_cmd::Command;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Which product a workspace talks to. The same suite runs against both so a
/// change cannot pass on Cloud while quietly breaking Data Center.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deployment {
    Cloud,
    DataCenter,
}

impl Deployment {
    pub fn dir(self) -> &'static str {
        match self {
            Deployment::Cloud => "cloud",
            Deployment::DataCenter => "datacenter",
        }
    }

    pub fn project(self) -> &'static str {
        match self {
            Deployment::Cloud => "PROJ",
            Deployment::DataCenter => "DC",
        }
    }

    /// The issue every shared test edits.
    pub fn issue_file(self) -> &'static str {
        match self {
            Deployment::Cloud => "PROJ-0142. Fix login flow.md",
            Deployment::DataCenter => "DC-0077. Rotate the LDAP bind credential.md",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Deployment::Cloud => "PROJ-142",
            Deployment::DataCenter => "DC-77",
        }
    }

    /// Attachment contents the fixture server should serve, and their sizes.
    ///
    /// The sizes match the metadata in `issues.json`, because the download path
    /// verifies that what arrived is what was advertised.
    pub fn attachment_bodies(self) -> &'static [(&'static str, usize)] {
        match self {
            Deployment::Cloud => &[("login-trace.har", 2_200_000)],
            Deployment::DataCenter => &[("ldap-audit.log", 48_210)],
        }
    }

    /// The one attachment each fixture issue carries.
    pub fn attachment(self) -> &'static str {
        match self {
            Deployment::Cloud => "login-trace.har",
            Deployment::DataCenter => "ldap-audit.log",
        }
    }

    /// A line of the description that no lossy region covers, safe to edit.
    pub fn editable_line(self) -> &'static str {
        match self {
            Deployment::Cloud => "Steps to reproduce are below.",
            Deployment::DataCenter => "See DC-78 for the rollback plan.",
        }
    }
}

pub fn fixtures_for(deployment: Deployment) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(deployment.dir())
}

/// A workspace directory plus a `jired` invoker wired to the fixture server.
pub struct Ws {
    pub dir: TempDir,
    /// The user's home for this test's commands: see `common`.
    pub home: TempDir,
    pub fixtures: PathBuf,
    pub deployment: Deployment,
    /// How the workspace authenticates. Data Center defaults to a personal
    /// access token, which is what `init` recommends there — and which reaches
    /// the REST API only, so the one operation that needs a web page says so.
    pub auth: &'static str,
}

impl Ws {
    /// Each workspace gets its own copy of the fixtures so a test that mutates
    /// the "server" cannot leak into another test.
    pub fn of(deployment: Deployment) -> Self {
        let dir = TempDir::new().expect("tempdir");
        let fixtures = dir.path().join(".fixtures");
        std::fs::create_dir_all(&fixtures).unwrap();
        for entry in std::fs::read_dir(fixtures_for(deployment))
            .unwrap()
            .flatten()
        {
            std::fs::copy(entry.path(), fixtures.join(entry.file_name())).unwrap();
        }

        let bodies = fixtures.join("attachments");
        std::fs::create_dir_all(&bodies).unwrap();
        for (name, size) in deployment.attachment_bodies() {
            std::fs::write(bodies.join(name), vec![b'x'; *size]).unwrap();
        }
        Self {
            dir,
            home: TempDir::new().expect("tempdir"),
            fixtures,
            deployment,
            auth: "pat",
        }
    }

    /// The same workspace signed in another way. Only Data Center has a choice
    /// worth making: basic auth is what authenticates its web pages.
    pub fn with_auth(mut self, auth: &'static str) -> Self {
        self.auth = auth;
        self
    }

    pub fn new() -> Self {
        Self::of(Deployment::Cloud)
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn issue_file(&self) -> &'static str {
        self.deployment.issue_file()
    }

    pub fn cmd(&self, args: &[&str]) -> Command {
        Command::from_std(self.std_cmd(args))
    }

    /// [`Ws::cmd`] as a plain `std` command.
    pub fn std_cmd(&self, args: &[&str]) -> std::process::Command {
        let mut cmd = sandbox::jired_std(self.home.path());
        cmd.current_dir(self.path())
            .env("JIRED_FIXTURES", &self.fixtures)
            .env("JIRED_NO_KEYRING", "1")
            .env("JIRED_SECRET_KEY", "test-passphrase")
            .env("JIRED_TOKEN", "fixture-token")
            .env("JIRED_PROJECT", self.deployment.project())
            .env_remove("JIRED_LOG");

        match self.deployment {
            Deployment::Cloud => {
                cmd.env("JIRED_URL", "https://fixture.invalid")
                    .env("JIRED_EMAIL", "ilya@example.com");
            }
            Deployment::DataCenter => {
                cmd.env("JIRED_URL", "https://jira.corp.example/jira")
                    .env("JIRED_AUTH", self.auth);
                match self.auth {
                    "basic" => cmd.env("JIRED_EMAIL", "ilya"),
                    _ => cmd.env_remove("JIRED_EMAIL"),
                };
            }
        }
        cmd.args(args).arg("--no-input");
        cmd
    }

    /// Run a command expecting success, returning parsed JSON stdout.
    pub fn json(&self, args: &[&str]) -> Value {
        let out = self.cmd(args).arg("--json").output().expect("run");
        assert!(
            out.status.success(),
            "`jired {}` failed with {:?}\nstderr: {}",
            args.join(" "),
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "stdout of `jired {}` is not JSON: {e}\n{}",
                args.join(" "),
                String::from_utf8_lossy(&out.stdout)
            )
        })
    }

    /// Run a command expecting a specific exit code, returning the JSON result
    /// document from stdout.
    ///
    /// For the outcomes a command reports rather than errors on: a push where
    /// one issue failed still produces a full report, and the exit code names
    /// the kind of failure.
    pub fn json_code(&self, args: &[&str], code: i32) -> Value {
        let out = self.cmd(args).arg("--json").output().expect("run");
        assert_eq!(
            out.status.code(),
            Some(code),
            "`jired {}` exit code\nstdout: {}\nstderr: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "stdout of `jired {}` is not JSON: {e}\n{}",
                args.join(" "),
                String::from_utf8_lossy(&out.stdout)
            )
        })
    }

    /// Run a command expecting a specific exit code, returning the JSON error.
    pub fn json_err(&self, args: &[&str], code: i32) -> Value {
        let out = self.cmd(args).arg("--json").output().expect("run");
        assert_eq!(
            out.status.code(),
            Some(code),
            "`jired {}` exit code\nstdout: {}\nstderr: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stderr).unwrap_or_else(|e| {
            panic!(
                "stderr of `jired {}` is not JSON: {e}\n{}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr)
            )
        })
    }

    pub fn init(&self) -> Value {
        self.json(&["init", "--no-pull"])
    }

    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path().join(name)).unwrap_or_else(|e| {
            let listing: Vec<String> = std::fs::read_dir(self.path()).map_or_default(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            });
            panic!("cannot read {name}: {e}\nworkspace contains: {listing:?}")
        })
    }

    pub fn write(&self, name: &str, text: &str) {
        std::fs::write(self.path().join(name), text).unwrap();
    }

    /// Replace one of the "server's" files, for a test that needs a shape the
    /// shared fixture does not have — three boards, say. Each workspace has its
    /// own copy, so this cannot reach another test.
    pub fn write_fixture(&self, name: &str, value: &Value) {
        std::fs::write(
            self.fixtures.join(name),
            serde_json::to_string_pretty(value).unwrap(),
        )
        .unwrap();
    }

    /// Change an issue on the "server" so the next fetch sees it move.
    ///
    /// The `updated` stamp is set to now rather than to a date written into the
    /// test: a fetch is incremental against the last one, so a fixed timestamp
    /// stops being "after the last fetch" the moment the calendar passes it, and
    /// the test quietly starts asserting nothing.
    pub fn mutate_remote(&self, key: &str, f: impl Fn(&mut Value)) {
        let path = self.fixtures.join("issues.json");
        let mut issues: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for issue in issues.as_array_mut().unwrap() {
            if issue["key"] == key {
                f(issue);
                issue["fields"]["updated"] = now_rfc3339().into();
            }
        }
        std::fs::write(&path, serde_json::to_string_pretty(&issues).unwrap()).unwrap();
    }

    /// Stamp an issue's `updated` on the "server" to now, milliseconds and all.
    ///
    /// Which is how a real Jira reports it, and the precision `mutate_remote`
    /// does not reproduce because it writes whole seconds.
    pub fn touch_remote_with_millis(&self, key: &str) -> String {
        let stamp = now_rfc3339().replace('Z', ".480Z");
        let path = self.fixtures.join("issues.json");
        let mut issues: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for issue in issues.as_array_mut().unwrap() {
            if issue["key"] == key {
                issue["fields"]["updated"] = stamp.clone().into();
            }
        }
        std::fs::write(&path, serde_json::to_string_pretty(&issues).unwrap()).unwrap();
        stamp
    }
}

pub const ISSUE_FILE: &str = "PROJ-0142. Fix login flow.md";

/// Now, the way the server spells it: UTC, in whole seconds.
pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

pub fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Run one scenario against each deployment, labelling any failure with which.
pub fn for_each_deployment(scenario: impl Fn(&Ws)) {
    for deployment in [Deployment::Cloud, Deployment::DataCenter] {
        let ws = Ws::of(deployment);
        ws.init();
        ws.json(&["pull"]);
        scenario(&ws);
    }
}

/// Break what jired keeps of some issues so their conversion fails: the
/// snapshot loses `updated`, without which no issue can be read.
pub fn break_snapshots(ws: &Ws, column: &str, keys: &[&str]) {
    let db = rusqlite::Connection::open(ws.path().join(".jired/state.db")).unwrap();
    for key in keys {
        let raw: String = db
            .query_row(
                &format!("SELECT {column} FROM issue WHERE key = ?1"),
                [key],
                |r| r.get(0),
            )
            .unwrap();
        let mut raw: Value = serde_json::from_str(&raw).unwrap();
        raw["fields"].as_object_mut().unwrap().remove("updated");
        db.execute(
            &format!("UPDATE issue SET {column} = ?1 WHERE key = ?2"),
            [raw.to_string(), key.to_string()],
        )
        .unwrap();
    }
}

/// The calls a command made, out of the fixture journal it wrote.
pub fn journaled(ws: &Ws, args: &[&str]) -> (Value, Vec<Value>) {
    let journal = ws.path().join("calls.jsonl");
    let _ = std::fs::remove_file(&journal);
    let out = ws
        .cmd(args)
        .arg("--json")
        .env("JIRED_FIXTURE_JOURNAL", &journal)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "`jired {}` failed\nstdout: {}\nstderr: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let calls = std::fs::read_to_string(&journal)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect();
    (serde_json::from_slice(&out.stdout).unwrap(), calls)
}

/// Put the workspace into the state a conflicting pull leaves behind.
pub fn conflicted(ws: &Ws) {
    let text = ws
        .read(ISSUE_FILE)
        .replace("summary: Fix login flow", "summary: Ours");
    ws.write(ISSUE_FILE, &text);

    ws.mutate_remote("PROJ-142", |issue| {
        issue["fields"]["summary"] = "Theirs".into();
    });

    let out = ws.cmd(&["pull", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(5), "the setup must conflict");
}

/// Ignore a field the way a hand edit of the config does, which reaches no
/// issue file: the drift `config add` puts right, left standing.
pub fn ignore_by_hand(ws: &Ws, id: &str) {
    let path = ws.path().join(".jired").join("config.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        format!("ignored_custom_fields = [\"{id}\"]\n{config}"),
    )
    .unwrap();
}

/// The writes among the calls a command journaled; the fixture journals only
/// writes, so this is all of them.
pub fn writes(calls: &[Value]) -> Vec<String> {
    calls
        .iter()
        .map(|c| {
            format!(
                "{} {}",
                c["method"].as_str().unwrap(),
                c["path"].as_str().unwrap()
            )
        })
        .collect()
}

pub const SCHEME_FILE: &str = "permission-scheme.toml";

/// The scheme the shared fixtures do not record, for a test that wants one:
/// without it the "server" refuses to show the scheme, as most servers refuse
/// most accounts.
pub fn with_permission_scheme(ws: &Ws) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/permission-scheme")
        .join(ws.deployment.dir());
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        std::fs::copy(entry.path(), ws.fixtures.join(entry.file_name())).unwrap();
    }
}

pub fn validate_against(name: &str, doc: &Value) {
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("schemas/{name}.json")),
        )
        .unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = validator.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(
        errors.is_empty(),
        "jired/{name}/1 violated: {errors:?}\n{doc:#}"
    );
}

/// Run a command expecting `code`, with the calls it sent.
pub fn journaled_code(ws: &Ws, args: &[&str], code: i32) -> (Value, Vec<Value>) {
    let journal = ws.path().join("calls.jsonl");
    let _ = std::fs::remove_file(&journal);
    let out = ws
        .cmd(args)
        .arg("--json")
        .env("JIRED_FIXTURE_JOURNAL", &journal)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(code),
        "`jired {}`\nstdout: {}\nstderr: {}",
        args.join(" "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let calls = std::fs::read_to_string(&journal)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect();
    (
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        calls,
    )
}

/// A pulled scheme workspace with the file edited by `edit`.
pub fn edited_scheme(ws: &Ws, edit: impl Fn(&str) -> String) {
    ws.json(&["pull"]);
    let text = edit(&ws.read(SCHEME_FILE));
    ws.write(SCHEME_FILE, &text);
}

/// Users get Create Issues; the reporter loses Edit Issues.
pub fn grant_and_revoke(text: &str) -> String {
    text.replace(
        "CREATE_ISSUES = [\n",
        "CREATE_ISSUES = [\n    \"projectRole:Users\",\n",
    )
    .replace("    \"reporter\",\n", "")
}

pub fn scheme_calls(calls: &[Value]) -> Vec<&Value> {
    calls
        .iter()
        .filter(|c| c["path"].as_str().unwrap().contains("/permissionscheme/"))
        .collect()
}

/// The roles and their members the shared fixtures do not record. Apply it
/// after `with_permission_scheme` when a test wants both: each copies a
/// `roles.json`, and this one's four roles are the ones that must stay.
pub fn with_project_roles(ws: &Ws) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/project-roles")
        .join(ws.deployment.dir());
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        std::fs::copy(entry.path(), ws.fixtures.join(entry.file_name())).unwrap();
    }
}

pub const ROLES_FILE: &str = "admin/roles.toml";

/// The `name` of each item of `doc[key]`, in order.
pub fn names_in(doc: &Value, key: &str) -> Vec<String> {
    doc[key]
        .as_array()
        .unwrap_or_else(|| panic!("no `{key}` in {doc:#}"))
        .iter()
        .map(|v| v["name"].as_str().unwrap().to_string())
        .collect()
}
