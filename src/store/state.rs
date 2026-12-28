//! `.jired/state.db` — base snapshot, remote-tracking snapshot, push journal.
//!
//! Everything here except [`pending_op`](StateStore::pending_ops) is a cache:
//! deleting the file and re-running `jired fetch` must always recover, which is
//! why nothing irreplaceable is stored in it (decision D17).

use crate::api::model::{parse_timestamp, RemoteIssue};
use crate::api::{Markup, RichText};
use crate::convert::ast::RawBlock;
use crate::error::{JiredError, Result};
use crate::store::{migrate, now_rfc3339, open_db, Migration};
use crate::workspace::Workspace;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeMap;

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: r#"
CREATE TABLE workspace (key TEXT PRIMARY KEY, value TEXT);

CREATE TABLE issue (
  key             TEXT PRIMARY KEY,
  id              TEXT NOT NULL,
  base_raw        TEXT,
  base_updated    TEXT,
  base_desc       TEXT,
  base_md_hash    TEXT,
  remote_raw      TEXT,
  remote_updated  TEXT,
  remote_fetched_at TEXT,
  file_path       TEXT,
  parent_key      TEXT,
  deleted_remote  INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX issue_remote_updated ON issue(remote_updated);
CREATE INDEX issue_parent ON issue(parent_key);

CREATE TABLE comment (
  id            TEXT NOT NULL,
  issue_key     TEXT NOT NULL,
  author        TEXT,
  author_id     TEXT,
  created       TEXT,
  base_updated  TEXT,
  base_body     TEXT,
  remote_updated TEXT,
  remote_body   TEXT,
  deleted_remote INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (issue_key, id)
);

CREATE TABLE attachment (
  id          TEXT NOT NULL,
  issue_key   TEXT NOT NULL,
  filename    TEXT NOT NULL,
  size        INTEGER NOT NULL DEFAULT 0,
  mime        TEXT,
  sha256      TEXT,
  author      TEXT,
  created     TEXT,
  content_url TEXT,
  downloaded  INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (issue_key, id)
);

CREATE TABLE raw_block (
  id         TEXT NOT NULL,
  issue_key  TEXT NOT NULL,
  container  TEXT NOT NULL,
  ordinal    INTEGER NOT NULL,
  node_json  TEXT NOT NULL,
  approx_md  TEXT NOT NULL,
  label      TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (issue_key, container, id)
);

CREATE TABLE pending_op (
  id         INTEGER PRIMARY KEY,
  issue_key  TEXT NOT NULL,
  kind       TEXT NOT NULL,
  payload    TEXT NOT NULL,
  status     TEXT NOT NULL DEFAULT 'pending'
             CHECK (status IN ('pending','done','failed')),
  error      TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX pending_op_issue ON pending_op(issue_key, status);

CREATE TABLE conflict (
  id         INTEGER PRIMARY KEY,
  issue_key  TEXT NOT NULL,
  field      TEXT NOT NULL,
  base_val   TEXT,
  ours_val   TEXT,
  theirs_val TEXT,
  resolved   TEXT CHECK (resolved IN ('ours','theirs','manual'))
);
CREATE UNIQUE INDEX conflict_issue_field ON conflict(issue_key, field);

CREATE TABLE sprint (id TEXT PRIMARY KEY, board_id TEXT, name TEXT, state TEXT, raw TEXT);
CREATE TABLE board (id TEXT PRIMARY KEY, name TEXT, type TEXT, columns_json TEXT);
CREATE TABLE field_meta (field_id TEXT PRIMARY KEY, name TEXT, schema_json TEXT, well_known TEXT);
CREATE TABLE transition_cache (
  issue_key TEXT NOT NULL, tid TEXT NOT NULL, name TEXT, to_status TEXT,
  required_fields TEXT, fetched_at TEXT, PRIMARY KEY (issue_key, tid)
);
"#,
    },
    Migration {
        version: 2,
        sql: r#"
CREATE TABLE changelog (
  issue_key  TEXT NOT NULL,
  entry_id   TEXT NOT NULL,
  author     TEXT,
  created    TEXT,
  items_json TEXT NOT NULL,
  PRIMARY KEY (issue_key, entry_id)
);
CREATE INDEX changelog_issue ON changelog(issue_key, created);
"#,
    },
    // When this machine last opened the issue, for the "what was I just in"
    // sort in the issue picker. The one thing in here a `fetch` cannot rebuild
    // (D17) — deliberately, because the server does not know it and never will.
    // Losing it costs one sort order and nothing else, which is why it is
    // allowed to live in the deletable database rather than earning a precious
    // one of its own.
    Migration {
        version: 3,
        sql: "ALTER TABLE issue ADD COLUMN viewed_at TEXT;",
    },
    // A project's versions, so `fix_versions:` can be checked at plan time and a
    // version `release create` has just made resolves before the next fetch.
    Migration {
        version: 4,
        sql: r#"
CREATE TABLE version (
  id      TEXT PRIMARY KEY,
  project TEXT NOT NULL,
  name    TEXT NOT NULL,
  raw     TEXT NOT NULL
);
CREATE INDEX version_project ON version(project, name);
"#,
    },
    // An attachment the server stopped listing whose content jired put in the
    // folder itself, by download or by upload. Forgetting the row made that
    // copy look like a file the user had dropped in, and the next push sent
    // it back to Jira; the row stays, marked, until the pull that removes the
    // copy. One with no recorded hash was never written by jired, and goes.
    Migration {
        version: 5,
        sql: "ALTER TABLE attachment ADD COLUMN deleted_remote INTEGER NOT NULL DEFAULT 0;",
    },
];

/// An attachment the server dropped whose content jired had written locally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tombstone {
    pub id: String,
    pub filename: String,
    pub sha256: String,
}

/// The last state jired successfully synced to a file.
#[derive(Debug, Clone)]
pub struct BaseSnapshot {
    pub raw: serde_json::Value,
    pub updated: DateTime<Utc>,
    pub description: String,
    pub md_hash: String,
}

/// The last state seen on the server.
#[derive(Debug, Clone)]
pub struct RemoteSnapshot {
    pub raw: serde_json::Value,
    pub updated: DateTime<Utc>,
    pub fetched_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone)]
pub struct IssueRow {
    pub key: String,
    pub id: String,
    pub base: Option<BaseSnapshot>,
    pub remote: Option<RemoteSnapshot>,
    pub file_path: Option<String>,
    pub parent_key: Option<String>,
    pub deleted_remote: bool,
    /// When this machine last opened the issue; `None` until it has.
    pub viewed_at: Option<DateTime<Utc>>,
}

impl IssueRow {
    /// True when the server has moved on since the working copy was written.
    ///
    /// The sub-task list is compared as well as the stamp, because it is the
    /// one part of an issue that changes without `updated` moving: Jira leaves
    /// a parent's stamp alone when a sub-task is created under it, moved away,
    /// renamed or resolved, so the timestamp alone kept `## Children` frozen at
    /// whatever it listed the day the parent itself was last edited.
    ///
    /// The links are compared too. A stamp is kept to the second, and a push
    /// that creates an issue and links another to it in the same second moved
    /// the other's `updated` by less than that: the refresh that followed found
    /// it level, and the inverse link never reached its file. Any other write
    /// inside the second was missed the same way — an upload and an edit just
    /// after it left the edit out of the file — so the payloads' own stamps,
    /// which keep Jira's milliseconds, are compared as well.
    pub fn is_behind(&self) -> bool {
        use crate::api::normalize::{subtasks_of, REMOTE_LINKS};
        let links = |raw: &serde_json::Value| {
            (
                raw.pointer("/fields/issuelinks").cloned(),
                raw.get(REMOTE_LINKS).cloned(),
            )
        };
        match (&self.base, &self.remote) {
            (Some(b), Some(r)) => {
                let exact = |raw| exact_updated(raw);
                r.updated > b.updated
                    || matches!((exact(&b.raw), exact(&r.raw)), (Some(x), Some(y)) if x != y)
                    || subtasks_of(&r.raw) != subtasks_of(&b.raw)
                    || links(&r.raw) != links(&b.raw)
            }
            (None, Some(_)) => true,
            _ => false,
        }
    }

    /// An issue fetched but never written to a file yet.
    pub fn is_new_locally(&self) -> bool {
        self.base.is_none()
    }
}

#[derive(Debug, Clone)]
pub struct CommentRow {
    pub id: String,
    pub issue_key: String,
    pub author: Option<String>,
    pub author_id: Option<String>,
    pub created: Option<DateTime<Utc>>,
    pub base_updated: Option<DateTime<Utc>>,
    pub base_body: Option<String>,
    pub remote_updated: Option<DateTime<Utc>>,
    pub remote_body: Option<String>,
    pub deleted_remote: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PendingOp {
    pub id: i64,
    pub issue_key: String,
    pub kind: String,
    pub payload: String,
    pub status: String,
    pub error: Option<String>,
}

/// A board and the column-to-status mapping the grouping projector needs.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BoardRow {
    pub id: String,
    pub name: String,
    pub board_type: String,
    pub columns: Vec<crate::api::BoardColumn>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SprintRow {
    pub id: String,
    pub board_id: Option<String>,
    pub name: String,
    pub state: crate::api::SprintState,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ConflictRow {
    pub id: i64,
    pub issue_key: String,
    pub field: String,
    pub base_val: Option<String>,
    pub ours_val: Option<String>,
    pub theirs_val: Option<String>,
    pub resolved: Option<String>,
}

pub struct StateStore {
    conn: Connection,
}

/// A unit of work on `state.db` that nests: a savepoint, released by
/// [`Scope::commit`] and rolled back if dropped without it. A transaction
/// cannot open inside another, so every write that wanted one opened its own
/// and a fetch was some three commits an issue; savepoints let a caller hold
/// one around many such writes (see [`StateStore::write`]).
pub struct Scope<'a> {
    conn: &'a Connection,
    done: bool,
}

impl<'a> Scope<'a> {
    fn open(conn: &'a Connection) -> Result<Self> {
        conn.execute_batch("SAVEPOINT jired")?;
        Ok(Self { conn, done: false })
    }

    pub fn commit(mut self) -> Result<()> {
        self.done = true;
        self.conn.execute_batch("RELEASE jired")?;
        Ok(())
    }
}

impl std::ops::Deref for Scope<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.conn.execute_batch("ROLLBACK TO jired; RELEASE jired");
        }
    }
}

/// Where a journalled operation stands. The column holds these three words,
/// and `status` reports them; typed, so a caller cannot write a fourth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpStatus {
    /// Journalled, and not known to have been done: not sent yet, or sent with
    /// no answer.
    Pending,
    Done,
    Failed,
}

impl OpStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            OpStatus::Pending => "pending",
            OpStatus::Done => "done",
            OpStatus::Failed => "failed",
        }
    }
}

/// Every table keyed by an issue, which forgetting and rekeying an issue
/// walk. One list, because the two hand-kept lists had drifted: a rekeyed
/// issue left its changelog and its cached transitions under the `NEW-` key.
const PER_ISSUE_TABLES: &[&str] = &[
    "comment",
    "attachment",
    "raw_block",
    "pending_op",
    "conflict",
    "changelog",
    "transition_cache",
];

/// Prefixes of the per-issue entries in the `workspace` key/value table.
const PER_ISSUE_META: &[&str] = &["changelog_synced:", "new_issue_project:"];

impl StateStore {
    pub fn open(ws: &Workspace) -> Result<Self> {
        let conn = open_db(&ws.state_db_path())?;
        migrate(&conn, "state.db", MIGRATIONS)?;
        Ok(Self { conn })
    }

    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        migrate(&conn, "state.db", MIGRATIONS)?;
        Ok(Self { conn })
    }

    // ---- workspace key/value -------------------------------------------------

    fn scope(&self) -> Result<Scope<'_>> {
        Scope::open(&self.conn)
    }

    /// Run `f` as one unit of work: everything it writes lands together, or
    /// not at all. What one sync step means — a page of a fetch — is one
    /// commit rather than several an issue.
    pub fn write<T>(&self, f: impl FnOnce(&Self) -> Result<T>) -> Result<T> {
        let scope = self.scope()?;
        let out = f(self)?;
        scope.commit()?;
        Ok(out)
    }

    pub fn read_meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM workspace WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO workspace (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// How far an unfinished fetch of the whole project got: the newest
    /// `updated` it stored, its pages coming oldest first. The next fetch
    /// asks only for what came after.
    pub fn fetch_resume_at(&self) -> Result<Option<DateTime<Utc>>> {
        Ok(self
            .read_meta("fetch_resume_at")?
            .and_then(|s| parse_timestamp(&s)))
    }

    pub fn set_fetch_resume_at(&self, at: Option<&DateTime<Utc>>) -> Result<()> {
        match at {
            Some(at) => self.set_meta("fetch_resume_at", &crate::api::model::format_timestamp(at)),
            None => {
                self.conn
                    .execute("DELETE FROM workspace WHERE key = 'fetch_resume_at'", [])?;
                Ok(())
            }
        }
    }

    fn delete_meta(&self, key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM workspace WHERE key = ?1", [key])?;
        Ok(())
    }

    /// A project's permission scheme as the server sent it: as last fetched,
    /// or as the scheme file was last synced with.
    pub fn permission_scheme(
        &self,
        project: &str,
        side: SchemeSide,
    ) -> Result<Option<serde_json::Value>> {
        // A snapshot this binary cannot read is a cache miss, as a version is.
        Ok(self
            .read_meta(&scheme_key(project, side))?
            .and_then(|text| serde_json::from_str(&text).ok()))
    }

    /// Store a snapshot, or drop it with `None`.
    pub fn set_permission_scheme(
        &self,
        project: &str,
        side: SchemeSide,
        raw: Option<&serde_json::Value>,
    ) -> Result<()> {
        let key = scheme_key(project, side);
        match raw {
            Some(raw) => self.set_meta(&key, &serde_json::to_string(raw)?),
            None => self.delete_meta(&key),
        }
    }

    /// One of the two snapshots of a project's screens, in jired's own normal
    /// form: the wiring and every screen it reaches.
    pub fn project_screens(
        &self,
        project: &str,
        side: SchemeSide,
    ) -> Result<Option<serde_json::Value>> {
        Ok(self
            .read_meta(&screens_key(project, side))?
            .and_then(|text| serde_json::from_str(&text).ok()))
    }

    pub fn set_project_screens(
        &self,
        project: &str,
        side: SchemeSide,
        raw: Option<&serde_json::Value>,
    ) -> Result<()> {
        let key = screens_key(project, side);
        match raw {
            Some(raw) => self.set_meta(&key, &serde_json::to_string(raw)?),
            None => self.delete_meta(&key),
        }
    }

    /// One of the two snapshots of a project's role members: an array of the
    /// role payloads the server sent, sorted by name.
    pub fn project_roles(
        &self,
        project: &str,
        side: SchemeSide,
    ) -> Result<Option<serde_json::Value>> {
        Ok(self
            .read_meta(&roles_key(project, side))?
            .and_then(|text| serde_json::from_str(&text).ok()))
    }

    /// Store a snapshot of the role members, or drop it with `None`.
    pub fn set_project_roles(
        &self,
        project: &str,
        side: SchemeSide,
        raw: Option<&serde_json::Value>,
    ) -> Result<()> {
        let key = roles_key(project, side);
        match raw {
            Some(raw) => self.set_meta(&key, &serde_json::to_string(raw)?),
            None => self.delete_meta(&key),
        }
    }

    /// The permissions the instance defines, as the last fetch that could
    /// read them listed them; empty when none could.
    pub fn permission_catalog(&self) -> Result<Vec<crate::api::PermissionDef>> {
        Ok(self
            .read_meta("permission_catalog")?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    pub fn save_permission_catalog(&self, defs: &[crate::api::PermissionDef]) -> Result<()> {
        self.set_meta("permission_catalog", &serde_json::to_string(defs)?)
    }

    pub fn last_fetch_at(&self) -> Result<Option<DateTime<Utc>>> {
        Ok(self
            .read_meta("last_fetch_at")?
            .and_then(|s| parse_timestamp(&s)))
    }

    pub fn set_last_fetch_at(&self, at: &DateTime<Utc>) -> Result<()> {
        self.set_meta("last_fetch_at", &crate::api::model::format_timestamp(at))
    }

    /// The offset the server rendered the newest stored `updated` in.
    ///
    /// Jira renders an issue's timestamps in the zone of the profile asking,
    /// and reads a JQL date literal in that same zone; `/myself.timeZone` is
    /// not a reliable way to that zone, having been seen to say `GMT` while
    /// both went on using +01:00. The newest snapshot is the one nearest the
    /// watermark, so its offset is the one a daylight-saving change is least
    /// likely to have moved since. `None` when nothing stored says.
    pub fn server_offset(&self) -> Result<Option<chrono::FixedOffset>> {
        let updated: Option<String> = self
            .conn
            .query_row(
                "SELECT json_extract(remote_raw, '$.fields.updated') FROM issue
                 WHERE remote_raw IS NOT NULL ORDER BY remote_updated DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        Ok(updated.as_deref().and_then(crate::value::timestamp_offset))
    }

    // ---- issues --------------------------------------------------------------

    /// Record a freshly fetched issue as the remote-tracking snapshot.
    ///
    /// Returns true when the snapshot actually changed, which is what `fetch`
    /// counts and what lets `pull` skip untouched issues entirely.
    pub fn upsert_remote(&self, issue: &RemoteIssue) -> Result<bool> {
        let updated = crate::api::model::format_timestamp(&issue.updated);
        let previous: Option<(Option<String>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT remote_updated, remote_raw FROM issue WHERE key = ?1",
                [&issue.key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (previous, previous_raw) = previous.unwrap_or_default();
        let exact_before = previous_raw
            .as_deref()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
            .and_then(|raw| exact_updated(&raw));

        self.conn.execute(
            "INSERT INTO issue (key, id, remote_raw, remote_updated, remote_fetched_at,
                                parent_key, deleted_remote)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
             ON CONFLICT(key) DO UPDATE SET
               id = excluded.id,
               remote_raw = excluded.remote_raw,
               remote_updated = excluded.remote_updated,
               remote_fetched_at = excluded.remote_fetched_at,
               parent_key = excluded.parent_key,
               deleted_remote = 0",
            params![
                issue.key,
                issue.id,
                issue.raw.to_string(),
                updated,
                now_rfc3339(),
                issue.fields.parent,
            ],
        )?;

        self.replace_comments(issue)?;
        self.replace_attachments(issue)?;
        // The stored stamp is to the second, and two writes inside one second
        // — an upload and an edit straight after it — read as one: the pull
        // reported nothing changed and left the file behind the server. The
        // payload keeps Jira's own milliseconds, so it settles a tie.
        let moved_within_the_second = match (exact_before, exact_updated(&issue.raw)) {
            (Some(before), Some(now)) => before != now,
            _ => false,
        };
        Ok(previous.as_deref() != Some(updated.as_str()) || moved_within_the_second)
    }

    /// Advance base to the current remote snapshot after a successful write.
    pub fn advance_base(
        &self,
        key: &str,
        description: &str,
        md_hash: &str,
        file_path: &str,
    ) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE issue SET base_raw = remote_raw, base_updated = remote_updated,
                              base_desc = ?2, base_md_hash = ?3, file_path = ?4
             WHERE key = ?1",
            params![key, description, md_hash, file_path],
        )?;
        if changed == 0 {
            return Err(JiredError::corrupt(format!(
                "cannot advance base for unknown issue {key}"
            ))
            .with_detail("issue", key)
            .with_hint(crate::store::recovery_hint("state.db")));
        }
        self.conn.execute(
            "UPDATE comment SET base_body = remote_body, base_updated = remote_updated
             WHERE issue_key = ?1",
            [key],
        )?;
        Ok(())
    }

    /// Set base directly from a payload the server just confirmed (push path).
    pub fn set_base_from_remote(
        &self,
        issue: &RemoteIssue,
        description: &str,
        md_hash: &str,
        file_path: &str,
    ) -> Result<()> {
        self.upsert_remote(issue)?;
        self.advance_base(&issue.key, description, md_hash, file_path)
    }

    /// Register a locally created issue that has no server counterpart yet.
    ///
    /// It carries no snapshots at all: `push` recognises the `NEW-` prefix and
    /// creates it rather than diffing it, and `rekey_issue` replaces the
    /// temporary key once the server assigns a real one.
    pub fn record_new_issue(&self, key: &str, project: &str, file_path: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO issue (key, id, file_path) VALUES (?1, '', ?2)
             ON CONFLICT(key) DO UPDATE SET file_path = excluded.file_path",
            params![key, file_path],
        )?;
        self.set_meta(&format!("new_issue_project:{key}"), project)
    }

    /// Take in a `NEW-` file that has no row: what a rebuilt `state.db` leaves
    /// of an issue created here and not yet pushed. Its project is not known
    /// any more, so push falls back to `workspace.project`. Says whether the
    /// row is new.
    pub fn adopt_new_issue(&self, key: &str, file_path: &str) -> Result<bool> {
        let known: Option<String> = self
            .conn
            .query_row(
                "SELECT key FROM issue WHERE key = ?1 OR file_path = ?2",
                params![key, file_path],
                |r| r.get(0),
            )
            .optional()?;
        if known.is_some() {
            return Ok(false);
        }
        self.conn.execute(
            "INSERT INTO issue (key, id, file_path) VALUES (?1, '', ?2)",
            params![key, file_path],
        )?;
        Ok(true)
    }

    /// Project a locally created issue belongs to.
    pub fn new_issue_project(&self, key: &str) -> Result<Option<String>> {
        self.read_meta(&format!("new_issue_project:{key}"))
    }

    pub fn forget_new_issue_project(&self, key: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM workspace WHERE key = ?1",
            [format!("new_issue_project:{key}")],
        )?;
        Ok(())
    }

    pub fn issue(&self, key: &str) -> Result<Option<IssueRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {ISSUE_COLUMNS} FROM issue WHERE key = ?1"))?;
        let row = stmt
            .query_row([key], |r| Ok(issue_row_from(r)))
            .optional()?;
        row.transpose()
    }

    pub fn issues(&self) -> Result<Vec<IssueRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {ISSUE_COLUMNS} FROM issue ORDER BY key"))?;
        let rows = stmt.query_map([], |r| Ok(issue_row_from(r)))?;
        rows.map(|r| r?).collect()
    }

    /// Note that this machine just opened the issue.
    ///
    /// Silently does nothing for a key the store has never heard of, which is
    /// the case for an issue named on the command line before the first fetch:
    /// a stamp is a convenience, and refusing one is no help to anybody.
    pub fn mark_viewed(&self, key: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE issue SET viewed_at = ?2 WHERE key = ?1",
            params![key, now_rfc3339()],
        )?;
        Ok(())
    }

    /// Record a new hash for a file whose text was rewritten without its
    /// meaning changing — a `doctor` repair, not a sync.
    ///
    /// Without this, reformatting a clean file would make every later `pull`
    /// treat it as locally edited.
    pub fn set_base_md_hash(&self, key: &str, hash: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE issue SET base_md_hash = ?2 WHERE key = ?1 AND base_raw IS NOT NULL",
            params![key, hash],
        )?;
        Ok(())
    }

    pub fn set_file_path(&self, key: &str, path: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE issue SET file_path = ?2 WHERE key = ?1",
            params![key, path],
        )?;
        Ok(())
    }

    /// Bring every parent's sub-task list in line with the sub-tasks stored on
    /// their own, and name the parents whose list changed.
    ///
    /// What the list should say is [`crate::rules::subtasks::reconcile`]'s;
    /// this reads the snapshots it needs and writes back the ones it changed.
    pub fn reconcile_subtasks(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT key, parent_key, remote_raw, remote_fetched_at FROM issue
             WHERE remote_raw IS NOT NULL AND deleted_remote = 0 ORDER BY key",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
            ))
        })?;
        let mut stored = Vec::new();
        for row in rows {
            let (key, parent, raw, fetched_at) = row?;
            stored.push(crate::rules::subtasks::Snapshot {
                key,
                parent,
                raw: serde_json::from_str(&raw)?,
                fetched_at: fetched_at.as_deref().and_then(parse_timestamp),
            });
        }
        let mut changed = Vec::new();
        for (key, raw) in crate::rules::subtasks::reconcile(&stored) {
            self.conn.execute(
                "UPDATE issue SET remote_raw = ?2 WHERE key = ?1",
                params![key, raw.to_string()],
            )?;
            changed.push(key);
        }
        Ok(changed)
    }

    pub fn mark_deleted_remote(&self, keys: &[String]) -> Result<()> {
        let tx = self.scope()?;
        for key in keys {
            tx.execute("UPDATE issue SET deleted_remote = 1 WHERE key = ?1", [key])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn forget_issue(&self, key: &str) -> Result<()> {
        let tx = self.scope()?;
        for table in PER_ISSUE_TABLES {
            tx.execute(&format!("DELETE FROM {table} WHERE issue_key = ?1"), [key])?;
        }
        tx.execute("DELETE FROM issue WHERE key = ?1", [key])?;
        for prefix in PER_ISSUE_META {
            tx.execute(
                "DELETE FROM workspace WHERE key = ?1",
                [format!("{prefix}{key}")],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Replace a temporary `NEW-*` key with the real one the server assigned.
    pub fn rekey_issue(&self, from: &str, to: &str, new_id: &str) -> Result<()> {
        let tx = self.scope()?;
        tx.execute(
            "UPDATE issue SET key = ?2, id = ?3 WHERE key = ?1",
            params![from, to, new_id],
        )?;
        for table in PER_ISSUE_TABLES {
            tx.execute(
                &format!("UPDATE {table} SET issue_key = ?2 WHERE issue_key = ?1"),
                params![from, to],
            )?;
        }
        // The changelog's watermark goes with the issue; the project a `NEW-`
        // issue was made for is spent once the server has made it.
        tx.execute(
            "UPDATE workspace SET key = ?2 WHERE key = ?1",
            params![
                format!("changelog_synced:{from}"),
                format!("changelog_synced:{to}")
            ],
        )?;
        tx.execute(
            "DELETE FROM workspace WHERE key = ?1",
            [format!("new_issue_project:{from}")],
        )?;
        tx.commit()?;
        Ok(())
    }

    // ---- comments ------------------------------------------------------------

    fn replace_comments(&self, issue: &RemoteIssue) -> Result<()> {
        let tx = self.scope()?;
        // Comments absent from the payload were deleted on the server; keep the
        // row so a merge can tell "deleted remotely" from "never existed".
        tx.execute(
            "UPDATE comment SET deleted_remote = 1 WHERE issue_key = ?1",
            [&issue.key],
        )?;
        for c in &issue.comments {
            tx.execute(
                "INSERT INTO comment (id, issue_key, author, author_id, created,
                                      remote_updated, remote_body, deleted_remote)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)
                 ON CONFLICT(issue_key, id) DO UPDATE SET
                   author = excluded.author, author_id = excluded.author_id,
                   remote_updated = excluded.remote_updated,
                   remote_body = excluded.remote_body, deleted_remote = 0",
                params![
                    c.id,
                    issue.key,
                    c.author.as_ref().map(|a| a.display_name.clone()),
                    c.author.as_ref().map(|a| a.id.clone()),
                    c.created.as_ref().map(crate::api::model::format_timestamp),
                    c.updated.as_ref().map(crate::api::model::format_timestamp),
                    c.body.to_storage(),
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn comments(&self, issue_key: &str) -> Result<Vec<CommentRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, issue_key, author, author_id, created, base_updated, base_body,
                    remote_updated, remote_body, deleted_remote
             FROM comment WHERE issue_key = ?1 ORDER BY created, id",
        )?;
        let rows = stmt.query_map([issue_key], |r| {
            Ok(CommentRow {
                id: r.get(0)?,
                issue_key: r.get(1)?,
                author: r.get(2)?,
                author_id: r.get(3)?,
                created: r
                    .get::<_, Option<String>>(4)?
                    .as_deref()
                    .and_then(parse_timestamp),
                base_updated: r
                    .get::<_, Option<String>>(5)?
                    .as_deref()
                    .and_then(parse_timestamp),
                base_body: r.get(6)?,
                remote_updated: r
                    .get::<_, Option<String>>(7)?
                    .as_deref()
                    .and_then(parse_timestamp),
                remote_body: r.get(8)?,
                deleted_remote: r.get::<_, i64>(9)? != 0,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn record_comment_base(
        &self,
        issue_key: &str,
        id: &str,
        body: &str,
        updated: Option<&DateTime<Utc>>,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO comment (id, issue_key, base_body, base_updated, remote_body, remote_updated)
             VALUES (?1, ?2, ?3, ?4, ?3, ?4)
             ON CONFLICT(issue_key, id) DO UPDATE SET
               base_body = excluded.base_body, base_updated = excluded.base_updated",
            params![
                id,
                issue_key,
                body,
                updated.map(crate::api::model::format_timestamp)
            ],
        )?;
        Ok(())
    }

    // ---- attachments ---------------------------------------------------------

    fn replace_attachments(&self, issue: &RemoteIssue) -> Result<()> {
        let tx = self.scope()?;
        // An attachment the server no longer lists is gone: kept, pull went on
        // trying to download it, and a local file of the same name was never
        // offered for upload. Only a payload that carries the list says so; a
        // listing fetched without the field says nothing about attachments.
        //
        // A row whose content jired wrote into the folder is kept as a
        // tombstone instead: `fetch` touches no file, so until a pull removes
        // the copy, the row is what tells it from a file to upload.
        if issue.raw.pointer("/fields/attachment").is_some() {
            let ids: Vec<&str> = issue.attachments.iter().map(|a| a.id.as_str()).collect();
            let listed = serde_json::to_string(&ids)?;
            tx.execute(
                "UPDATE attachment SET deleted_remote = 1 WHERE issue_key = ?1
                   AND sha256 IS NOT NULL
                   AND id NOT IN (SELECT value FROM json_each(?2))",
                params![issue.key, listed],
            )?;
            tx.execute(
                "DELETE FROM attachment WHERE issue_key = ?1 AND sha256 IS NULL
                   AND id NOT IN (SELECT value FROM json_each(?2))",
                params![issue.key, listed],
            )?;
        }
        for a in &issue.attachments {
            tx.execute(
                "INSERT INTO attachment (id, issue_key, filename, size, mime, author,
                                         created, content_url)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(issue_key, id) DO UPDATE SET
                   filename = excluded.filename, size = excluded.size,
                   mime = excluded.mime, content_url = excluded.content_url,
                   deleted_remote = 0",
                params![
                    a.id,
                    issue.key,
                    a.filename,
                    a.size as i64,
                    a.mime,
                    a.author,
                    a.created.as_ref().map(crate::api::model::format_timestamp),
                    a.content_url,
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn attachments(&self, issue_key: &str) -> Result<Vec<crate::api::RemoteAttachment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, filename, size, mime, created, author, content_url
             FROM attachment WHERE issue_key = ?1 AND deleted_remote = 0
             ORDER BY filename, id",
        )?;
        let rows = stmt.query_map([issue_key], |r| {
            Ok(crate::api::RemoteAttachment {
                id: r.get(0)?,
                filename: r.get(1)?,
                size: r.get::<_, i64>(2)? as u64,
                mime: r.get(3)?,
                created: r
                    .get::<_, Option<String>>(4)?
                    .as_deref()
                    .and_then(parse_timestamp),
                author: r.get(5)?,
                content_url: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Attachments the server no longer lists whose content jired wrote into
    /// the folder, with the hash of what it wrote.
    pub fn attachment_tombstones(&self, issue_key: &str) -> Result<Vec<Tombstone>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, filename, sha256 FROM attachment
             WHERE issue_key = ?1 AND deleted_remote = 1 AND sha256 IS NOT NULL
             ORDER BY filename, id",
        )?;
        let rows = stmt.query_map([issue_key], |r| {
            Ok(Tombstone {
                id: r.get(0)?,
                filename: r.get(1)?,
                sha256: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// The recorded hash of each live attachment whose content jired fetched
    /// or sent, by id: what `attachments prune` compares a file with before
    /// it removes it.
    pub fn attachment_hashes(
        &self,
        issue_key: &str,
    ) -> Result<std::collections::HashMap<String, String>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, sha256 FROM attachment
             WHERE issue_key = ?1 AND deleted_remote = 0 AND sha256 IS NOT NULL",
        )?;
        let rows = stmt.query_map([issue_key], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Drop a tombstone once the pull has dealt with its copy.
    pub fn forget_attachment(&self, issue_key: &str, id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM attachment WHERE issue_key = ?1 AND id = ?2",
            params![issue_key, id],
        )?;
        Ok(())
    }

    /// Record a file jired has just uploaded, with the hash of the bytes it
    /// sent: the copy in the folder is then the server's content, exactly as a
    /// download is. The re-read after the push fills in the rest of the row.
    pub fn record_upload(
        &self,
        issue_key: &str,
        id: &str,
        filename: &str,
        size: u64,
        sha256: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO attachment (id, issue_key, filename, size, sha256, downloaded)
             VALUES (?1, ?2, ?3, ?4, ?5, 1)
             ON CONFLICT(issue_key, id) DO UPDATE SET
               sha256 = excluded.sha256, downloaded = 1, deleted_remote = 0",
            params![id, issue_key, filename, size as i64, sha256],
        )?;
        Ok(())
    }

    pub fn mark_attachment_downloaded(
        &self,
        issue_key: &str,
        id: &str,
        sha256: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE attachment SET downloaded = 1, sha256 = ?3 WHERE issue_key = ?1 AND id = ?2",
            params![issue_key, id, sha256],
        )?;
        Ok(())
    }

    // ---- boards and sprints --------------------------------------------------

    pub fn save_boards(&self, boards: &[BoardRow]) -> Result<()> {
        let tx = self.scope()?;
        for b in boards {
            tx.execute(
                "INSERT INTO board (id, name, type, columns_json) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name, type = excluded.type,
                   columns_json = excluded.columns_json",
                params![
                    b.id,
                    b.name,
                    b.board_type,
                    serde_json::to_string(&b.columns)?
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn boards(&self) -> Result<Vec<BoardRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, type, columns_json FROM board ORDER BY name, id")?;
        let rows = stmt.query_map([], |r| {
            let columns: Option<String> = r.get(3)?;
            Ok(BoardRow {
                id: r.get(0)?,
                name: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                board_type: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                columns: columns
                    .and_then(|c| serde_json::from_str(&c).ok())
                    .unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn save_sprints(&self, sprints: &[crate::api::Sprint]) -> Result<()> {
        let tx = self.scope()?;
        for s in sprints {
            tx.execute(
                "INSERT INTO sprint (id, board_id, name, state, raw) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET
                   board_id = excluded.board_id, name = excluded.name,
                   state = excluded.state, raw = excluded.raw",
                params![
                    s.id,
                    s.board_id,
                    s.name,
                    s.state.as_str(),
                    serde_json::to_string(s)?
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn sprints(&self) -> Result<Vec<SprintRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, board_id, name, state FROM sprint ORDER BY name, id")?;
        let rows = stmt.query_map([], |r| {
            Ok(SprintRow {
                id: r.get(0)?,
                board_id: r.get(1)?,
                name: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                state: crate::api::SprintState::parse(
                    &r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                ),
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ---- link types ----------------------------------------------------------

    /// The instance's link types as the last fetch listed them, so `jired link`
    /// can check a direction while the typo is still on screen, offline.
    /// Empty when no fetch has listed them, which is not "none exist".
    pub fn link_types(&self) -> Result<Vec<crate::api::IssueLinkType>> {
        Ok(self
            .read_meta("link_types")?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    pub fn save_link_types(&self, types: &[crate::api::IssueLinkType]) -> Result<()> {
        self.set_meta("link_types", &serde_json::to_string(types)?)
    }

    // ---- versions ------------------------------------------------------------

    /// Replace everything known about a project's versions with a full listing.
    ///
    /// Wholesale rather than merged: a version deleted on the server has to
    /// leave the cache too, or a push would be told a name is fine that the
    /// server will refuse. Only a full listing may do this, which is also what
    /// marks the list as complete — see [`StateStore::versions_complete`].
    pub fn replace_versions(&self, project: &str, versions: &[crate::api::Version]) -> Result<()> {
        let project = project.to_ascii_uppercase();
        let tx = self.scope()?;
        tx.execute("DELETE FROM version WHERE project = ?1", [&project])?;
        for v in versions {
            tx.execute(
                "INSERT INTO version (id, project, name, raw) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET
                   project = excluded.project, name = excluded.name, raw = excluded.raw",
                params![v.id, project, v.name, serde_json::to_string(v)?],
            )?;
        }
        tx.execute(
            "INSERT INTO workspace (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![versions_key(&project), now_rfc3339()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Put versions one command has just written into the cache, leaving the
    /// rest of the project's list alone.
    pub fn save_versions(&self, project: &str, versions: &[crate::api::Version]) -> Result<()> {
        let project = project.to_ascii_uppercase();
        let tx = self.scope()?;
        for v in versions {
            tx.execute(
                "INSERT INTO version (id, project, name, raw) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(id) DO UPDATE SET
                   project = excluded.project, name = excluded.name, raw = excluded.raw",
                params![v.id, project, v.name, serde_json::to_string(v)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A project's versions as last seen, oldest id first — the order Jira
    /// creates them in, which is the order a person reads a release history.
    pub fn versions(&self, project: &str) -> Result<Vec<crate::api::Version>> {
        let mut stmt = self
            .conn
            .prepare("SELECT raw FROM version WHERE project = ?1")?;
        let rows = stmt.query_map([project.to_ascii_uppercase()], |r| r.get::<_, String>(0))?;
        let mut out: Vec<crate::api::Version> = Vec::new();
        for raw in rows {
            // A row this binary cannot read is a cache miss, not a corrupt
            // database: the next fetch rewrites it.
            if let Ok(v) = serde_json::from_str(&raw?) {
                out.push(v);
            }
        }
        out.sort_by(|a, b| crate::rules::subtasks::version_order(&a.id, &b.id));
        Ok(out)
    }

    /// Whether the cached list for a project came from a full listing.
    ///
    /// The difference between "this project has no version called 0.9.0" and
    /// "this workspace has never asked": a workspace fetched before versions
    /// were cached, or one whose fetch could not read them, holds at most the
    /// versions `release` itself wrote, and refusing a name on the strength of
    /// that would refuse every version made in the web UI.
    pub fn versions_complete(&self, project: &str) -> Result<bool> {
        Ok(self.read_meta(&versions_key(project))?.is_some())
    }

    // ---- changelog -----------------------------------------------------------

    pub fn save_changelog(
        &self,
        issue_key: &str,
        entries: &[crate::api::ChangelogEntry],
    ) -> Result<()> {
        let tx = self.scope()?;
        for e in entries {
            tx.execute(
                "INSERT INTO changelog (issue_key, entry_id, author, created, items_json)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(issue_key, entry_id) DO UPDATE SET
                   author = excluded.author, created = excluded.created,
                   items_json = excluded.items_json",
                params![
                    issue_key,
                    e.id,
                    e.author,
                    e.created.as_ref().map(crate::api::model::format_timestamp),
                    serde_json::to_string(&e.items)?,
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The issue's `updated` as it stood when its changelog was last fetched.
    ///
    /// An empty changelog is a real answer — a freshly created issue has no
    /// history — so "is the cache empty?" cannot decide whether to ask the
    /// server. Recording the watermark instead keeps `jired log` offline for
    /// issues nothing has happened to, and refetches exactly the ones the
    /// server has moved on from.
    pub fn changelog_synced_at(&self, issue_key: &str) -> Result<Option<DateTime<Utc>>> {
        Ok(self
            .read_meta(&format!("changelog_synced:{issue_key}"))?
            .and_then(|s| parse_timestamp(&s)))
    }

    pub fn set_changelog_synced_at(&self, issue_key: &str, at: &DateTime<Utc>) -> Result<()> {
        self.set_meta(
            &format!("changelog_synced:{issue_key}"),
            &crate::api::model::format_timestamp(at),
        )
    }

    pub fn changelog(&self, issue_key: &str) -> Result<Vec<crate::api::ChangelogEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT entry_id, author, created, items_json FROM changelog
             WHERE issue_key = ?1 ORDER BY created DESC, entry_id DESC",
        )?;
        let rows = stmt.query_map([issue_key], |r| {
            let items: String = r.get(3)?;
            Ok(crate::api::ChangelogEntry {
                id: r.get(0)?,
                author: r.get(1)?,
                created: r
                    .get::<_, Option<String>>(2)?
                    .as_deref()
                    .and_then(parse_timestamp),
                items: serde_json::from_str(&items).unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ---- field metadata ------------------------------------------------------

    /// Cache the instance's field definitions.
    ///
    /// Custom-field ids differ per Jira instance, so every code path that
    /// re-parses a stored snapshot needs this map. Without it `story_points`,
    /// `epic` and `sprint` would silently degrade into raw `custom:` entries.
    pub fn save_field_meta(&self, fields: &[crate::api::FieldMeta]) -> Result<()> {
        let tx = self.scope()?;
        tx.execute("DELETE FROM field_meta", [])?;
        for f in fields {
            // The column has always been called schema_json; it now holds the
            // whole schema rather than only its type. Older rows hold the bare
            // type string and are read back as such.
            let schema = f.schema_type.as_ref().map(|t| {
                let mut schema = serde_json::json!({ "type": t });
                if let Some(i) = &f.items {
                    schema["items"] = serde_json::json!(i);
                }
                if let Some(c) = &f.custom_type {
                    schema["custom"] = serde_json::json!(c);
                }
                schema.to_string()
            });
            tx.execute(
                "INSERT INTO field_meta (field_id, name, schema_json) VALUES (?1, ?2, ?3)",
                params![f.id, f.name, schema],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn field_meta(&self) -> Result<Vec<crate::api::FieldMeta>> {
        let mut stmt = self
            .conn
            .prepare("SELECT field_id, name, schema_json FROM field_meta ORDER BY field_id")?;
        let rows = stmt.query_map([], |r| {
            let id: String = r.get(0)?;
            let (schema_type, items, custom_type) = parse_schema(r.get::<_, Option<String>>(2)?);
            Ok(crate::api::FieldMeta {
                custom: id.starts_with("customfield_"),
                id,
                name: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                schema_type,
                items,
                custom_type,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Cached field definitions by id, for the code that has to know a field's
    /// shape rather than its name.
    pub fn field_meta_by_id(&self) -> Result<BTreeMap<String, crate::api::FieldMeta>> {
        Ok(self
            .field_meta()?
            .into_iter()
            .map(|f| (f.id.clone(), f))
            .collect())
    }

    pub fn field_map(&self) -> Result<crate::api::normalize::FieldMap> {
        Ok(crate::api::normalize::FieldMap::from_meta(
            &self.field_meta()?,
        ))
    }

    // ---- lossy regions -------------------------------------------------------

    pub fn replace_raw_blocks(
        &self,
        issue_key: &str,
        container: &str,
        blocks: &[RawBlock],
    ) -> Result<()> {
        let tx = self.scope()?;
        tx.execute(
            "DELETE FROM raw_block WHERE issue_key = ?1 AND container = ?2",
            params![issue_key, container],
        )?;
        for b in blocks {
            tx.execute(
                "INSERT INTO raw_block (id, issue_key, container, ordinal, node_json, approx_md, label)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![b.id, issue_key, container, b.ordinal as i64, b.node_json, b.approx_md, b.label],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn raw_blocks(&self, issue_key: &str, container: &str) -> Result<Vec<RawBlock>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ordinal, node_json, approx_md, label FROM raw_block
             WHERE issue_key = ?1 AND container = ?2 ORDER BY ordinal",
        )?;
        let rows = stmt.query_map(params![issue_key, container], |r| {
            Ok(RawBlock {
                id: r.get(0)?,
                ordinal: r.get::<_, i64>(1)? as usize,
                node_json: r.get(2)?,
                approx_md: r.get(3)?,
                label: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    // ---- push journal --------------------------------------------------------

    pub fn journal_ops(&self, issue_key: &str, ops: &[(String, String)]) -> Result<Vec<i64>> {
        let tx = self.scope()?;
        let mut ids = Vec::with_capacity(ops.len());
        for (kind, payload) in ops {
            tx.execute(
                "INSERT INTO pending_op (issue_key, kind, payload, status, created_at)
                 VALUES (?1, ?2, ?3, 'pending', ?4)",
                params![issue_key, kind, payload, now_rfc3339()],
            )?;
            ids.push(tx.last_insert_rowid());
        }
        tx.commit()?;
        Ok(ids)
    }

    pub fn mark_op(&self, id: i64, status: OpStatus, error: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE pending_op SET status = ?2, error = ?3 WHERE id = ?1",
            params![id, status.as_str(), error],
        )?;
        Ok(())
    }

    pub fn pending_ops(&self) -> Result<Vec<PendingOp>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, issue_key, kind, payload, status, error FROM pending_op
             WHERE status != 'done' ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(PendingOp {
                id: r.get(0)?,
                issue_key: r.get(1)?,
                kind: r.get(2)?,
                payload: r.get(3)?,
                status: r.get(4)?,
                error: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// When a push sent `issue_key`'s create and never learned what came of
    /// it: the row is still `pending`, because the process stopped before the
    /// answer, or the answer was lost on the way.
    pub fn unsettled_create(&self, issue_key: &str) -> Result<Option<DateTime<Utc>>> {
        let at: Option<String> = self
            .conn
            .query_row(
                "SELECT created_at FROM pending_op
                 WHERE issue_key = ?1 AND kind = 'create_issue' AND status = 'pending'
                 ORDER BY id DESC LIMIT 1",
                [issue_key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(at.map(|t| {
            DateTime::parse_from_rfc3339(&t)
                .map(|t| t.with_timezone(&Utc))
                // An unreadable stamp still says a create went out; a day back
                // is the window to look in.
                .unwrap_or_else(|_| Utc::now() - chrono::Duration::days(1))
        }))
    }

    pub fn clear_ops(&self, issue_key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM pending_op WHERE issue_key = ?1", [issue_key])?;
        Ok(())
    }

    // ---- conflicts -----------------------------------------------------------

    pub fn record_conflict(
        &self,
        issue_key: &str,
        field: &str,
        base: Option<&str>,
        ours: Option<&str>,
        theirs: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO conflict (issue_key, field, base_val, ours_val, theirs_val)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(issue_key, field) DO UPDATE SET
               base_val = excluded.base_val, ours_val = excluded.ours_val,
               theirs_val = excluded.theirs_val, resolved = NULL",
            params![issue_key, field, base, ours, theirs],
        )?;
        Ok(())
    }

    pub fn conflicts(&self) -> Result<Vec<ConflictRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, issue_key, field, base_val, ours_val, theirs_val, resolved
             FROM conflict ORDER BY issue_key, field",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ConflictRow {
                id: r.get(0)?,
                issue_key: r.get(1)?,
                field: r.get(2)?,
                base_val: r.get(3)?,
                ours_val: r.get(4)?,
                theirs_val: r.get(5)?,
                resolved: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Remember an issue's transitions so `jired transition` still knows the
    /// workflow when the network is unreachable.
    pub fn cache_transitions(
        &self,
        issue_key: &str,
        transitions: &[crate::api::Transition],
    ) -> Result<()> {
        self.conn.execute(
            "DELETE FROM transition_cache WHERE issue_key = ?1",
            [issue_key],
        )?;
        let now = crate::api::model::format_timestamp(&chrono::Utc::now());
        for t in transitions {
            self.conn.execute(
                "INSERT OR REPLACE INTO transition_cache
                 (issue_key, tid, name, to_status, required_fields, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    issue_key,
                    t.id,
                    t.name,
                    t.to_status,
                    serde_json::to_string(&t.required_fields)?,
                    now,
                ],
            )?;
        }
        Ok(())
    }

    /// The last known transitions for an issue, and when they were fetched.
    pub fn cached_transitions(
        &self,
        issue_key: &str,
    ) -> Result<Option<(Vec<crate::api::Transition>, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT tid, name, to_status, required_fields, fetched_at
             FROM transition_cache WHERE issue_key = ?1 ORDER BY tid",
        )?;
        let rows = stmt.query_map([issue_key], |r| {
            let required: String = r.get(3).unwrap_or_default();
            Ok((
                crate::api::Transition {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    to_status: r.get(2)?,
                    to_status_id: None,
                    required_fields: serde_json::from_str(&required).unwrap_or_default(),
                },
                r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            ))
        })?;
        let collected: Vec<(crate::api::Transition, String)> =
            rows.collect::<std::result::Result<Vec<_>, _>>()?;
        if collected.is_empty() {
            return Ok(None);
        }
        let fetched = collected[0].1.clone();
        Ok(Some((
            collected.into_iter().map(|(t, _)| t).collect(),
            fetched,
        )))
    }

    pub fn clear_conflicts(&self, issue_key: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM conflict WHERE issue_key = ?1", [issue_key])?;
        Ok(())
    }

    /// Description as rich text, for whichever snapshot the caller wants.
    pub fn description_of(&self, raw: &serde_json::Value, markup: Markup) -> RichText {
        crate::api::normalize::rich_text(
            raw.get("fields").and_then(|f| f.get("description")),
            markup,
        )
    }
}

const ISSUE_COLUMNS: &str = "key, id, base_raw, base_updated, base_desc, base_md_hash,
     remote_raw, remote_updated, remote_fetched_at, file_path, parent_key, deleted_remote,
     viewed_at";

/// Which of the two permission-scheme snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemeSide {
    /// What the scheme file was last synced with: what its edits are read
    /// against.
    Base,
    /// What the server held at the last fetch.
    Remote,
}

fn scheme_key(project: &str, side: SchemeSide) -> String {
    let side = match side {
        SchemeSide::Base => "base",
        SchemeSide::Remote => "remote",
    };
    format!("permission_scheme_{side}:{}", project.to_ascii_uppercase())
}

fn screens_key(project: &str, side: SchemeSide) -> String {
    let side = match side {
        SchemeSide::Base => "base",
        SchemeSide::Remote => "remote",
    };
    format!("project_screens_{side}:{}", project.to_ascii_uppercase())
}

fn roles_key(project: &str, side: SchemeSide) -> String {
    let side = match side {
        SchemeSide::Base => "base",
        SchemeSide::Remote => "remote",
    };
    format!("project_roles_{side}:{}", project.to_ascii_uppercase())
}

fn versions_key(project: &str) -> String {
    format!("versions_listed:{}", project.to_ascii_uppercase())
}

fn issue_row_from(r: &rusqlite::Row<'_>) -> Result<IssueRow> {
    // Read first: a message about a corrupt row is close to useless without the
    // key of the row it is about.
    let key: String = r.get(0)?;
    let base_raw: Option<String> = r.get(2)?;
    let base_updated: Option<String> = r.get(3)?;
    let remote_raw: Option<String> = r.get(6)?;
    let remote_updated: Option<String> = r.get(7)?;

    let base = match (base_raw, base_updated) {
        (Some(raw), Some(updated)) => Some(BaseSnapshot {
            raw: serde_json::from_str(&raw)?,
            updated: parse_timestamp(&updated).ok_or_else(|| {
                JiredError::corrupt(format!(
                    "{key}: state.db holds an unparseable base timestamp"
                ))
                .with_detail("issue", key.clone())
                .with_hint(crate::store::recovery_hint("state.db"))
            })?,
            description: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            md_hash: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
        }),
        _ => None,
    };
    let remote = match (remote_raw, remote_updated) {
        (Some(raw), Some(updated)) => Some(RemoteSnapshot {
            raw: serde_json::from_str(&raw)?,
            updated: parse_timestamp(&updated).ok_or_else(|| {
                JiredError::corrupt(format!(
                    "{key}: state.db holds an unparseable remote timestamp"
                ))
                .with_detail("issue", key.clone())
                .with_hint(crate::store::recovery_hint("state.db"))
            })?,
            fetched_at: r
                .get::<_, Option<String>>(8)?
                .as_deref()
                .and_then(parse_timestamp),
        }),
        _ => None,
    };

    Ok(IssueRow {
        key,
        id: r.get(1)?,
        base,
        remote,
        file_path: r.get(9)?,
        parent_key: r.get(10)?,
        deleted_remote: r.get::<_, i64>(11)? != 0,
        viewed_at: r
            .get::<_, Option<String>>(12)?
            .as_deref()
            .and_then(parse_timestamp),
    })
}

/// Content hash used for change detection (decision D18).
/// Read back what `save_field_meta` wrote, tolerating the bare type string that
/// databases written by earlier versions hold.
fn parse_schema(stored: Option<String>) -> (Option<String>, Option<String>, Option<String>) {
    let Some(text) = stored else {
        return (None, None, None);
    };
    match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(serde_json::Value::Object(map)) => {
            let get = |k: &str| map.get(k).and_then(|v| v.as_str()).map(str::to_string);
            (get("type"), get("items"), get("custom"))
        }
        _ => (Some(text), None, None),
    }
}

/// An issue payload's `updated`, exactly as the server wrote it.
pub fn exact_updated(raw: &serde_json::Value) -> Option<String> {
    raw.pointer("/fields/updated")
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

pub fn content_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    format!("sha256:{}", hex::encode(h.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::model::*;
    use serde_json::{json, Value};

    fn issue(key: &str, updated: &str) -> RemoteIssue {
        let raw = json!({
            "id": "1", "key": key,
            "fields": {"summary": "s", "updated": updated,
                       "description": {"type": "doc", "content": []}}
        });
        RemoteIssue {
            key: key.into(),
            id: "1".into(),
            updated: parse_timestamp(updated).unwrap(),
            description: RichText::Adf(json!({"type": "doc", "content": []})),
            fields: IssueFields {
                summary: "s".into(),
                ..Default::default()
            },
            comments: vec![],
            comment_total: 0,
            worklogs: Vec::new(),
            worklog_total: 0,
            attachments: vec![],
            raw,
        }
    }

    #[test]
    fn upsert_reports_only_real_changes() {
        let s = StateStore::in_memory().unwrap();
        assert!(s
            .upsert_remote(&issue("P-1", "2026-08-01T00:00:00Z"))
            .unwrap());
        assert!(
            !s.upsert_remote(&issue("P-1", "2026-08-01T00:00:00Z"))
                .unwrap(),
            "re-fetching an unchanged issue must not count as a change"
        );
        assert!(s
            .upsert_remote(&issue("P-1", "2026-08-02T00:00:00Z"))
            .unwrap());
    }

    #[test]
    fn a_fetched_issue_has_no_base_until_pull_writes_a_file() {
        let s = StateStore::in_memory().unwrap();
        s.upsert_remote(&issue("P-1", "2026-08-01T00:00:00Z"))
            .unwrap();
        let row = s.issue("P-1").unwrap().unwrap();
        assert!(row.is_new_locally());
        assert!(row.is_behind());

        s.advance_base("P-1", "desc", "sha256:x", "P-1. s.md")
            .unwrap();
        let row = s.issue("P-1").unwrap().unwrap();
        assert!(!row.is_new_locally());
        assert!(!row.is_behind());
        assert_eq!(row.base.unwrap().md_hash, "sha256:x");
        assert_eq!(row.file_path.as_deref(), Some("P-1. s.md"));
    }

    #[test]
    fn base_stays_put_when_a_newer_remote_arrives() {
        let s = StateStore::in_memory().unwrap();
        s.upsert_remote(&issue("P-1", "2026-08-01T00:00:00Z"))
            .unwrap();
        s.advance_base("P-1", "d", "h", "f.md").unwrap();
        s.upsert_remote(&issue("P-1", "2026-08-05T00:00:00Z"))
            .unwrap();

        let row = s.issue("P-1").unwrap().unwrap();
        assert_eq!(
            format_timestamp(&row.base.unwrap().updated),
            "2026-08-01T00:00:00Z"
        );
        assert_eq!(
            format_timestamp(&row.remote.unwrap().updated),
            "2026-08-05T00:00:00Z"
        );
    }

    #[test]
    fn advancing_base_for_an_unknown_issue_is_an_error() {
        let s = StateStore::in_memory().unwrap();
        assert_eq!(
            s.advance_base("NOPE-1", "d", "h", "f")
                .unwrap_err()
                .exit_code()
                .as_i32(),
            9
        );
    }

    #[test]
    fn comments_track_remote_deletion_instead_of_vanishing() {
        let s = StateStore::in_memory().unwrap();
        let mut i = issue("P-1", "2026-08-01T00:00:00Z");
        i.comments.push(RemoteComment {
            id: "c1".into(),
            author: None,
            created: None,
            updated: None,
            body: RichText::Wiki("hi".into()),
        });
        s.upsert_remote(&i).unwrap();
        assert_eq!(s.comments("P-1").unwrap().len(), 1);

        let empty = issue("P-1", "2026-08-02T00:00:00Z");
        s.upsert_remote(&empty).unwrap();
        let comments = s.comments("P-1").unwrap();
        assert_eq!(
            comments.len(),
            1,
            "the row must survive so a merge can see the deletion"
        );
        assert!(comments[0].deleted_remote);
    }

    #[test]
    fn raw_blocks_replace_wholesale_per_container() {
        let s = StateStore::in_memory().unwrap();
        let block = |id: &str| RawBlock {
            id: id.into(),
            ordinal: 0,
            node_json: "{}".into(),
            approx_md: "a".into(),
            label: "panel".into(),
        };
        s.replace_raw_blocks("P-1", "description", &[block("r1")])
            .unwrap();
        s.replace_raw_blocks("P-1", "comment:c1", &[block("r2")])
            .unwrap();
        s.replace_raw_blocks("P-1", "description", &[block("r3")])
            .unwrap();

        let desc = s.raw_blocks("P-1", "description").unwrap();
        assert_eq!(desc.len(), 1);
        assert_eq!(desc[0].id, "r3");
        assert_eq!(s.raw_blocks("P-1", "comment:c1").unwrap().len(), 1);
    }

    #[test]
    fn rekey_moves_every_related_row() {
        let s = StateStore::in_memory().unwrap();
        s.upsert_remote(&issue("NEW-abc123", "2026-08-01T00:00:00Z"))
            .unwrap();
        s.record_conflict("NEW-abc123", "summary", None, None, None)
            .unwrap();
        s.journal_ops("NEW-abc123", &[("create_issue".into(), "{}".into())])
            .unwrap();

        s.rekey_issue("NEW-abc123", "PROJ-201", "10500").unwrap();

        assert!(s.issue("NEW-abc123").unwrap().is_none());
        let row = s.issue("PROJ-201").unwrap().unwrap();
        assert_eq!(row.id, "10500");
        assert_eq!(s.conflicts().unwrap()[0].issue_key, "PROJ-201");
        assert_eq!(s.pending_ops().unwrap()[0].issue_key, "PROJ-201");
    }

    #[test]
    fn journal_records_and_clears_operations() {
        let s = StateStore::in_memory().unwrap();
        let ids = s
            .journal_ops("P-1", &[("update_fields".into(), "{}".into())])
            .unwrap();
        assert_eq!(s.pending_ops().unwrap().len(), 1);
        s.mark_op(ids[0], OpStatus::Done, None).unwrap();
        assert!(
            s.pending_ops().unwrap().is_empty(),
            "done ops are not pending"
        );

        let ids = s
            .journal_ops("P-1", &[("transition".into(), "{}".into())])
            .unwrap();
        s.mark_op(ids[0], OpStatus::Failed, Some("boom")).unwrap();
        let failed = s.pending_ops().unwrap();
        assert_eq!(failed[0].status, "failed");
        assert_eq!(failed[0].error.as_deref(), Some("boom"));
    }

    #[test]
    fn rekeying_moves_every_per_issue_row() {
        let store = StateStore::in_memory().unwrap();
        store
            .record_new_issue("NEW-1", "PROJ", "NEW-1. a.md")
            .unwrap();
        store
            .conn
            .execute(
                "INSERT INTO changelog (issue_key, entry_id, items_json) VALUES ('NEW-1', '1', '[]')",
                [],
            )
            .unwrap();
        store
            .conn
            .execute(
                "INSERT INTO transition_cache (issue_key, tid) VALUES ('NEW-1', '11')",
                [],
            )
            .unwrap();
        store.rekey_issue("NEW-1", "PROJ-9", "10009").unwrap();
        for table in PER_ISSUE_TABLES {
            let left: i64 = store
                .conn
                .query_row(
                    &format!("SELECT count(*) FROM {table} WHERE issue_key = 'NEW-1'"),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(left, 0, "{table} kept rows under the temporary key");
        }
        assert_eq!(store.new_issue_project("NEW-1").unwrap(), None);
    }

    /// An attachment the server stops listing is forgotten; a payload that
    /// carries no attachment list says nothing about them.
    #[test]
    fn attachments_follow_the_servers_list() {
        let s = StateStore::in_memory().unwrap();
        let with = |ids: &[&str]| {
            let mut i = issue("PROJ-1", "2026-08-16T12:00:00Z");
            i.attachments = ids
                .iter()
                .map(|id| crate::api::RemoteAttachment {
                    id: id.to_string(),
                    filename: format!("{id}.txt"),
                    size: 1,
                    mime: None,
                    created: None,
                    author: None,
                    content_url: String::new(),
                })
                .collect();
            i.raw["fields"]["attachment"] = serde_json::json!(ids);
            i
        };
        s.upsert_remote(&with(&["1", "2"])).unwrap();
        s.upsert_remote(&with(&["2"])).unwrap();
        let left: Vec<String> = s
            .attachments("PROJ-1")
            .unwrap()
            .into_iter()
            .map(|a| a.id)
            .collect();
        assert_eq!(left, ["2"]);
        let mut bare = issue("PROJ-1", "2026-08-16T13:00:00Z");
        bare.raw["fields"]
            .as_object_mut()
            .map(|f| f.remove("attachment"));
        s.upsert_remote(&bare).unwrap();
        assert_eq!(s.attachments("PROJ-1").unwrap().len(), 1);
    }

    /// One whose content jired wrote locally is kept as a tombstone, out of
    /// sight of everything that lists attachments, until the pull drops it.
    #[test]
    fn a_dropped_attachment_jired_holds_a_copy_of_is_a_tombstone() {
        let s = StateStore::in_memory().unwrap();
        let with = |ids: &[&str], at: &str| {
            let mut i = issue("PROJ-1", at);
            i.attachments = ids
                .iter()
                .map(|id| crate::api::RemoteAttachment {
                    id: id.to_string(),
                    filename: format!("{id}.txt"),
                    size: 1,
                    mime: None,
                    created: None,
                    author: None,
                    content_url: String::new(),
                })
                .collect();
            i.raw["fields"]["attachment"] = serde_json::json!(ids);
            i
        };
        s.upsert_remote(&with(&["1", "2"], "2026-08-16T12:00:00Z"))
            .unwrap();
        s.mark_attachment_downloaded("PROJ-1", "1", "aaa").unwrap();
        s.upsert_remote(&with(&[], "2026-08-16T13:00:00Z")).unwrap();

        assert!(s.attachments("PROJ-1").unwrap().is_empty());
        let stones = s.attachment_tombstones("PROJ-1").unwrap();
        assert_eq!(
            stones,
            [Tombstone {
                id: "1".into(),
                filename: "1.txt".into(),
                sha256: "aaa".into()
            }]
        );

        // Listed again, it is live again.
        s.upsert_remote(&with(&["1"], "2026-08-16T14:00:00Z"))
            .unwrap();
        assert_eq!(s.attachments("PROJ-1").unwrap().len(), 1);
        assert!(s.attachment_tombstones("PROJ-1").unwrap().is_empty());

        s.upsert_remote(&with(&[], "2026-08-16T15:00:00Z")).unwrap();
        s.forget_attachment("PROJ-1", "1").unwrap();
        assert!(s.attachment_tombstones("PROJ-1").unwrap().is_empty());
    }

    /// An upload is recorded with the hash of what was sent, and the re-read
    /// that follows keeps it.
    #[test]
    fn an_upload_keeps_its_hash_through_the_re_read() {
        let s = StateStore::in_memory().unwrap();
        s.record_upload("PROJ-1", "9", "new.txt", 3, "bbb").unwrap();
        let mut i = issue("PROJ-1", "2026-08-16T12:00:00Z");
        i.attachments = vec![crate::api::RemoteAttachment {
            id: "9".into(),
            filename: "new.txt".into(),
            size: 3,
            mime: Some("text/plain".into()),
            created: None,
            author: None,
            content_url: "https://x.invalid/9".into(),
        }];
        i.raw["fields"]["attachment"] = serde_json::json!(["9"]);
        s.upsert_remote(&i).unwrap();
        i.attachments.clear();
        i.raw["fields"]["attachment"] = serde_json::json!([]);
        s.upsert_remote(&i).unwrap();
        assert_eq!(s.attachment_tombstones("PROJ-1").unwrap()[0].sha256, "bbb");
    }

    /// A unit of work lands whole or not at all, and the writes inside it,
    /// which open scopes of their own, nest in it.
    #[test]
    fn a_unit_of_work_lands_whole_or_not_at_all() {
        let s = StateStore::in_memory().unwrap();
        let failed: Result<()> = s.write(|s| {
            s.upsert_remote(&issue("PROJ-1", "2026-08-16T12:00:00Z"))?;
            Err(JiredError::generic("stop"))
        });
        assert!(failed.is_err());
        assert!(s.issue("PROJ-1").unwrap().is_none(), "rolled back");
        s.write(|s| {
            s.upsert_remote(&issue("PROJ-1", "2026-08-16T12:00:00Z"))?;
            s.upsert_remote(&issue("PROJ-2", "2026-08-16T12:00:00Z"))
        })
        .unwrap();
        assert!(s.issue("PROJ-2").unwrap().is_some());
    }

    #[test]
    fn content_hash_is_stable_and_sensitive() {
        assert_eq!(content_hash("a"), content_hash("a"));
        assert_ne!(content_hash("a"), content_hash("b"));
        assert!(content_hash("a").starts_with("sha256:"));
    }

    fn version(id: &str, name: &str) -> crate::api::Version {
        crate::api::Version {
            id: id.to_string(),
            name: name.to_string(),
            project_id: Some("10000".to_string()),
            description: None,
            released: false,
            archived: false,
            start_date: None,
            release_date: None,
        }
    }

    /// Only a full listing makes the list one push may refuse names against;
    /// a version one command wrote is kept, but proves nothing about the rest.
    #[test]
    fn a_version_list_is_complete_only_after_a_full_listing() {
        let s = StateStore::in_memory().unwrap();
        s.save_versions("tsk", &[version("12", "0.5.0")]).unwrap();
        assert!(!s.versions_complete("TSK").unwrap());
        assert_eq!(s.versions("TSK").unwrap().len(), 1);

        s.replace_versions(
            "TSK",
            &[version("9999", "0.3.0"), version("10010", "0.4.0")],
        )
        .unwrap();
        assert!(s.versions_complete("tsk").unwrap());
        // Wholesale: a version gone from the server is gone from here, and the
        // ids sort as numbers, oldest first.
        let names: Vec<String> = s
            .versions("TSK")
            .unwrap()
            .into_iter()
            .map(|v| v.name)
            .collect();
        assert_eq!(names, ["0.3.0", "0.4.0"]);

        // A rename is an upsert by id, not a second version.
        s.save_versions("TSK", &[version("10010", "0.4.1")])
            .unwrap();
        let names: Vec<String> = s
            .versions("TSK")
            .unwrap()
            .into_iter()
            .map(|v| v.name)
            .collect();
        assert_eq!(names, ["0.3.0", "0.4.1"]);
        assert!(s.versions("OPS").unwrap().is_empty());
    }

    #[test]
    fn role_snapshots_are_kept_per_project_and_side_apart_from_the_scheme() {
        let s = StateStore::in_memory().unwrap();
        let raw = json!([{"id": 10001, "name": "Developers", "actors": []}]);
        s.set_project_roles("dc", SchemeSide::Base, Some(&raw))
            .unwrap();
        assert_eq!(s.project_roles("DC", SchemeSide::Base).unwrap(), Some(raw));
        assert_eq!(s.project_roles("DC", SchemeSide::Remote).unwrap(), None);
        assert_eq!(s.permission_scheme("DC", SchemeSide::Base).unwrap(), None);
        s.set_project_roles("DC", SchemeSide::Base, None).unwrap();
        assert_eq!(s.project_roles("DC", SchemeSide::Base).unwrap(), None);
    }

    #[test]
    fn permission_scheme_snapshots_are_kept_per_project_and_side() {
        let s = StateStore::in_memory().unwrap();
        let raw = json!({"id": 10000, "permissions": []});
        s.set_permission_scheme("dc", SchemeSide::Remote, Some(&raw))
            .unwrap();
        assert_eq!(
            s.permission_scheme("DC", SchemeSide::Remote).unwrap(),
            Some(raw.clone())
        );
        assert_eq!(s.permission_scheme("DC", SchemeSide::Base).unwrap(), None);
        s.set_permission_scheme("DC", SchemeSide::Remote, None)
            .unwrap();
        assert_eq!(s.permission_scheme("DC", SchemeSide::Remote).unwrap(), None);

        assert!(s.permission_catalog().unwrap().is_empty());
        let def = crate::api::PermissionDef {
            key: "BROWSE_PROJECTS".into(),
            name: "Browse Projects".into(),
            description: None,
            project: true,
        };
        s.save_permission_catalog(std::slice::from_ref(&def))
            .unwrap();
        assert_eq!(s.permission_catalog().unwrap(), [def]);
    }

    #[test]
    fn meta_round_trips() {
        let s = StateStore::in_memory().unwrap();
        assert!(s.last_fetch_at().unwrap().is_none());
        let now = parse_timestamp("2026-08-17T10:00:00Z").unwrap();
        s.set_last_fetch_at(&now).unwrap();
        assert_eq!(s.last_fetch_at().unwrap().unwrap(), now);
    }

    /// An issue as a fetch stores it, with a parent and a sub-task list.
    fn family(
        key: &str,
        id: &str,
        parent: Option<&str>,
        subtask: bool,
        subtasks: Value,
    ) -> RemoteIssue {
        let mut i = issue(key, "2026-08-01T00:00:00Z");
        i.id = id.into();
        i.fields.parent = parent.map(str::to_string);
        i.raw["id"] = id.into();
        i.raw["fields"]["summary"] = format!("{key} summary").into();
        i.raw["fields"]["issuetype"] = json!({"name": "x", "subtask": subtask});
        i.raw["fields"]["status"] = json!({"name": "Open", "statusCategory": {"key": "new"}});
        i.raw["fields"]["subtasks"] = subtasks;
        if let Some(p) = parent {
            i.raw["fields"]["parent"] = json!({"key": p});
        }
        i
    }

    fn listed(s: &StateStore, key: &str) -> Vec<String> {
        let row = s.issue(key).unwrap().unwrap();
        crate::api::normalize::subtasks_of(&row.remote.unwrap().raw)
            .into_iter()
            .map(|r| r.key)
            .collect()
    }

    fn fetched_at(s: &StateStore, key: &str, at: &str) {
        s.conn
            .execute(
                "UPDATE issue SET remote_fetched_at = ?2 WHERE key = ?1",
                params![key, at],
            )
            .unwrap();
    }

    #[test]
    fn a_new_sub_task_joins_its_parents_list_and_makes_it_behind() {
        let s = StateStore::in_memory().unwrap();
        let elsewhere = json!([{"key": "P-9", "fields": {"summary": "not here"}}]);
        s.upsert_remote(&family("P-1", "1", None, false, elsewhere))
            .unwrap();
        s.advance_base("P-1", "", "h", "P-1.md").unwrap();
        s.upsert_remote(&family("P-3", "3", Some("P-1"), true, json!([])))
            .unwrap();
        s.upsert_remote(&family("P-2", "2", Some("P-1"), true, json!([])))
            .unwrap();

        assert_eq!(s.reconcile_subtasks().unwrap(), ["P-1"]);
        // Kept, because the store not knowing P-9 says nothing about Jira; the
        // new ones follow in the order they were created.
        assert_eq!(listed(&s, "P-1"), ["P-9", "P-2", "P-3"]);
        assert!(s.issue("P-1").unwrap().unwrap().is_behind());
        assert!(s.reconcile_subtasks().unwrap().is_empty(), "settled");
    }

    #[test]
    fn a_story_under_an_epic_is_not_one_of_its_sub_tasks() {
        let s = StateStore::in_memory().unwrap();
        s.upsert_remote(&family("P-1", "1", None, false, json!([])))
            .unwrap();
        s.upsert_remote(&family("P-2", "2", Some("P-1"), false, json!([])))
            .unwrap();
        assert!(s.reconcile_subtasks().unwrap().is_empty());
    }

    #[test]
    fn the_later_of_two_snapshots_decides_where_a_sub_task_hangs() {
        let s = StateStore::in_memory().unwrap();
        let entry = |key: &str| {
            json!([{"key": key, "fields": {"summary": format!("{key} summary"),
            "status": {"name": "Open", "statusCategory": {"key": "new"}}}}])
        };
        s.upsert_remote(&family("P-1", "1", None, false, entry("P-3")))
            .unwrap();
        s.upsert_remote(&family("P-2", "2", None, false, json!([])))
            .unwrap();
        s.upsert_remote(&family("P-3", "3", Some("P-2"), true, json!([])))
            .unwrap();

        // P-1 was read after P-3 last was: its list is the newer word.
        fetched_at(&s, "P-3", "2026-08-01T00:00:00Z");
        fetched_at(&s, "P-1", "2026-08-02T00:00:00Z");
        fetched_at(&s, "P-2", "2026-08-01T00:00:00Z");
        assert_eq!(s.reconcile_subtasks().unwrap(), ["P-2"]);
        assert_eq!(listed(&s, "P-1"), ["P-3"]);

        // P-3 read again later, still under P-2: now it has moved.
        fetched_at(&s, "P-3", "2026-08-03T00:00:00Z");
        assert_eq!(s.reconcile_subtasks().unwrap(), ["P-1"]);
        assert!(listed(&s, "P-1").is_empty());
        assert_eq!(listed(&s, "P-2"), ["P-3"]);
    }

    #[test]
    fn a_renamed_sub_task_is_renamed_in_its_parents_list() {
        let s = StateStore::in_memory().unwrap();
        let entry = json!([{"key": "P-2", "fields": {"summary": "old name",
            "status": {"name": "Open", "statusCategory": {"key": "new"}}}}]);
        s.upsert_remote(&family("P-1", "1", None, false, entry))
            .unwrap();
        s.upsert_remote(&family("P-2", "2", Some("P-1"), true, json!([])))
            .unwrap();
        assert_eq!(s.reconcile_subtasks().unwrap(), ["P-1"]);
        let row = s.issue("P-1").unwrap().unwrap();
        let refs = crate::api::normalize::subtasks_of(&row.remote.unwrap().raw);
        assert_eq!(refs[0].summary, "P-2 summary");
    }
}
