# Architecture & data model

## Components

```mermaid
graph TD
    CLI[CLI layer - clap] --> RES[Config resolver<br/>flags > env > local > global > TUI]
    CLI --> TUI[TUI layer - ratatui<br/>prompts, pickers, previews]
    RES --> CMD[Command handlers]
    CMD --> SYNC[Sync engine<br/>3-way merge, conflict detection]
    CMD --> AUTH[Auth/secret store<br/>keyring or encrypted blob]
    SYNC --> CONV[Conversion pipeline<br/>MD ⇄ JiredAst ⇄ ADF or wiki]
    SYNC --> STATE[(state.db)]
    AUTH --> SESS[(session.db)]
    SYNC --> API[JiraApi trait<br/>Server, Users, Issues, Agile, Projects, Filters]
    API --> REST[Rest — one client for both deployments]
    REST --> CLOUD[Cloud v3 ADF]
    REST --> DC[Data Center v2 wiki<br/>routes.rs ⇄ vendored WADL]
    DC --> SPEC[(docs/specs/datacenter/10.7.4)]
    SYNC --> PROJ[Filesystem projector<br/>files, renames, symlinks, groups]
    PROJ --> FS[Working copy .md + folders]
```

Dependencies point down this picture and nowhere else, and
`tests/layering.rs` reads the source to keep it so:

- The command layer turns flags into plain options and a `Context` (both
  outside `cli`), and builds the client. The engine never sees clap.
- `api` is handed a finished connection. It knows nothing of the command line,
  the stores or the configuration.
- `api` (how Jira spells an issue) and `doc` (how a file does) share their
  values through `value`, a leaf that names nothing else in the crate.
- `rules` holds what is true of sprints, releases, filters and a parent's
  sub-tasks, with neither a command nor a database in it.

The linchpin is **`JiredAst`**, a single internal rich-text AST. ADF and wiki markup
both parse into it; Markdown renders from it and parses back into it. Unrepresentable
nodes become `Raw(id)` AST nodes whose payloads live in `state.db.raw_block`
(see [SPEC-0002-markdown-format.md](specs/SPEC-0002-markdown-format.md)).

## The API description (ADR-0027)

`docs/specs/datacenter/10.7.4/` holds five WADLs a Jira Data Center 10.7.4
publishes of itself — the platform API, the Agile API, the session endpoints,
and the project-settings and workflow-designer modules the administration work
reads — recorded with the host replaced by a reserved name and otherwise byte for byte
as the server sent them. `src/api/datacenter/routes.rs` names every REST route
jired calls by the `method id` the description gives it, and
`src/api/datacenter/routes/tests.rs` checks the table against the files: a route that
does not exist, a method spelled wrong, or a query parameter the server never
declared fails the build. The routes jired calls are all in the platform and
Agile descriptions, and the Data Center fixtures replay those same two files, so
what a test reads and what `fetch-spec` writes are one document.

Written by hand rather than generated: the WADL carries an empty `<grammars/>`
and no `element=` attributes, so it describes paths and parameters and not one
payload. Two standing exceptions, both asserted rather than assumed — `expand`,
which Jersey never declares per method though the server honours it, and the
four things jired reaches that are not REST at all (the Move wizard, the
attachment bytes, the project settings page that says which screens a project
uses, and the description endpoint itself), listed in `OUTSIDE_THE_SPEC`.

## Data flows

- **fetch** — `Issues::search(jql, page…)` → normalize (v2/v3 differences, TZ,
  custom fields) → upsert into `state.db` remote-snapshot columns. Never touches files.
  A fetch of the whole project also stores the permission scheme and the
  permission catalog, best-effort: a 403 is reported, not failed.
- **pull** — fetch → per issue: load *base* (state.db) + *remote* (state.db) +
  *working* (parsed `.md`) → three-way merge → projector writes files/renames/symlinks
  → base advanced to remote. Conflicts abort before any write (default strategy).
  Then each written issue's dot-folder is settled (jired's copies of dropped
  attachments and their stubs removed), and in `lazy` mode only, small
  attachments are downloaded and the rest stubbed (ADR-0005, ADR-0028).
  With no issue named, `permission-scheme.toml` is then written as the set merge
  of its synced copy, the server's scheme and the file (never a conflict), and
  `admin/roles.toml` the same way when `admin.sync` names `roles`, and
  `admin/screens/` — one file per screen, merged per screen — when it names
  `screens`.
- **push** — diff working vs base → op list (ADR-0023 order) → `--dry-run` prints it →
  per issue: concurrency check (ADR-0008) → execute ops → advance base for *that issue
  only* and rewrite its file (real IDs, new `updated`).
  Then, when no issue was named or the file was, the scheme file's grant delta:
  validated, checked against the live scheme, grants before revokes, read back,
  and the file rewritten from what the server now holds plus unsent edits; and
  after it `admin/roles.toml`'s member delta, the same way, additions first,
  and each changed screen's tabs and fields as the fewest calls that make it
  match. With `--verify`, each issue is read back and held to what its file
  asked for; a change the server accepted and did not apply is exit 10.
- **diff** — purely local from parsed + cached data. No network.

## `.jired/session.db` (mode 0600)

The schema after every migration in `src/store/session.rs`:

```sql
PRAGMA user_version = 2;           -- migration counter; jired refuses versions newer
                                   -- than it knows, migrates older ones
CREATE TABLE account (
  id            INTEGER PRIMARY KEY,
  profile       TEXT NOT NULL DEFAULT 'default',   -- one row per profile
  base_url      TEXT NOT NULL,          -- https://x.atlassian.net or https://jira.corp/jira
  deployment    TEXT NOT NULL CHECK (deployment IN ('cloud','datacenter')),
  auth_kind     TEXT NOT NULL CHECK (auth_kind IN ('api_token','pat','basic','cookie','oauth2')),
  identity      TEXT,                   -- email (cloud) / username (dc)
  display_name  TEXT,
  account_id    TEXT,                   -- the server's id for the account
  secret_ref    TEXT,                   -- keychain entry, when the keychain holds it
  secret_blob   BLOB,                   -- scrypt+XChaCha20 blob in this database (ADR-0011)
  secret_kdf    TEXT,                   -- JSON kdf params for the blob
  tls_ca_path   TEXT,
  tls_insecure  INTEGER NOT NULL DEFAULT 0,
  created_at    TEXT NOT NULL,
  last_verified_at TEXT,
  secret_store  TEXT                    -- creds.storage the secret went to (v2)
);
CREATE UNIQUE INDEX account_profile ON account(profile);
```

## `.jired/state.db`

The schema after every migration in `src/store/state.rs`; the version that
added a table or column is noted where it is not 1.

```sql
PRAGMA user_version = 5;
CREATE TABLE workspace (key TEXT PRIMARY KEY, value TEXT);
-- keys: last_fetch_at, fetch_resume_at (an interrupted fetch's next page),
--   link_types, changelog_synced:<KEY>, new_issue_project:<NEW-KEY>;
-- and the permission scheme, as the server's raw JSON, per project:
--   permission_scheme_remote:<PROJECT>  as last fetched
--   permission_scheme_base:<PROJECT>    as permission-scheme.toml was last synced with
--   permission_catalog                  JSON array of every permission the server defines
-- and, when admin.sync names roles, every project role with its members:
--   project_roles_remote:<PROJECT>      JSON array of the role payloads, as last fetched
--   project_roles_base:<PROJECT>        as admin/roles.toml was last synced with
-- and, when admin.sync names screens, the wiring and every screen it reaches:
--   project_screens_remote:<PROJECT>    jired's own normal form, as last fetched
--   project_screens_base:<PROJECT>      as admin/screens/ was last synced with, per screen
-- (the wiring is read on Data Center from the project settings page, the one
-- read jired makes that is not REST)

CREATE TABLE issue (
  key TEXT PRIMARY KEY, id TEXT NOT NULL,
  -- BASE snapshot (last synced); NULL for a NEW- issue not yet pushed
  base_raw     TEXT,                -- full raw server JSON payload
  base_updated TEXT,                -- server 'updated' at sync time (UTC)
  base_desc    TEXT,                -- raw ADF json / wiki string of description
  base_md_hash TEXT,                -- sha256 of rendered file at sync time
  -- REMOTE-TRACKING snapshot (last fetch; equals base right after pull)
  remote_raw TEXT, remote_updated TEXT, remote_fetched_at TEXT,
  file_path  TEXT,                  -- current working-copy relative path
  parent_key TEXT, deleted_remote INTEGER NOT NULL DEFAULT 0,
  viewed_at  TEXT                   -- v3: when this machine last went to the issue
);
CREATE INDEX issue_remote_updated ON issue(remote_updated);
CREATE INDEX issue_parent ON issue(parent_key);

CREATE TABLE comment (
  id TEXT NOT NULL, issue_key TEXT NOT NULL,
  author TEXT, author_id TEXT, created TEXT, base_updated TEXT,
  base_body TEXT,                   -- raw ADF/wiki
  remote_updated TEXT, remote_body TEXT, deleted_remote INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (issue_key, id)
);
CREATE TABLE attachment (            -- metadata from every issue payload
  id TEXT NOT NULL, issue_key TEXT NOT NULL, filename TEXT NOT NULL,
  size INTEGER NOT NULL DEFAULT 0, mime TEXT, sha256 TEXT, author TEXT, created TEXT,
  content_url TEXT,
  downloaded INTEGER NOT NULL DEFAULT 0,
  deleted_remote INTEGER NOT NULL DEFAULT 0, -- v5 tombstone: unlisted, but jired wrote its content
  PRIMARY KEY (issue_key, id)
);
CREATE TABLE raw_block (            -- lossy-region preservation
  id TEXT NOT NULL,                 -- short id in <!--jired:raw:ID--> placeholder
  issue_key TEXT NOT NULL, container TEXT NOT NULL,  -- 'description' | 'comment:<id>'
  ordinal INTEGER NOT NULL, node_json TEXT NOT NULL, -- exact ADF/wiki fragment
  approx_md TEXT NOT NULL,          -- read-only rendering shown between markers
  label TEXT NOT NULL DEFAULT '',   -- the region's name in its marker
  PRIMARY KEY (issue_key, container, id)
);
CREATE TABLE pending_op (           -- durable push journal
  id INTEGER PRIMARY KEY, issue_key TEXT NOT NULL, kind TEXT NOT NULL,
  payload TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending'
    CHECK (status IN ('pending','done','failed')),
  error TEXT, created_at TEXT NOT NULL
);
CREATE INDEX pending_op_issue ON pending_op(issue_key, status);
CREATE TABLE conflict (
  id INTEGER PRIMARY KEY, issue_key TEXT NOT NULL, field TEXT NOT NULL,
  base_val TEXT, ours_val TEXT, theirs_val TEXT,
  resolved TEXT CHECK (resolved IN ('ours','theirs','manual'))
);
CREATE UNIQUE INDEX conflict_issue_field ON conflict(issue_key, field);
CREATE TABLE changelog (            -- v2: issue history, for `jired log`
  issue_key TEXT NOT NULL, entry_id TEXT NOT NULL, author TEXT, created TEXT,
  items_json TEXT NOT NULL, PRIMARY KEY (issue_key, entry_id)
);
CREATE INDEX changelog_issue ON changelog(issue_key, created);
CREATE TABLE version (              -- v4: a project's versions, for fix_versions:
  id TEXT PRIMARY KEY, project TEXT NOT NULL, name TEXT NOT NULL, raw TEXT NOT NULL
);
CREATE INDEX version_project ON version(project, name);
CREATE TABLE sprint (id TEXT PRIMARY KEY, board_id TEXT, name TEXT, state TEXT, raw TEXT);
CREATE TABLE board  (id TEXT PRIMARY KEY, name TEXT, type TEXT, columns_json TEXT);
CREATE TABLE field_meta (field_id TEXT PRIMARY KEY, name TEXT, schema_json TEXT, well_known TEXT);
CREATE TABLE transition_cache (issue_key TEXT NOT NULL, tid TEXT NOT NULL, name TEXT,
  to_status TEXT, required_fields TEXT, fetched_at TEXT, PRIMARY KEY (issue_key, tid));
```

Migrations: numbered embedded SQL scripts applied in one transaction, gated on
`PRAGMA user_version` (hand-rolled, ~50 lines).

`state.db` is a **cache plus the `pending_op` journal**: deleting it and re-running
`jired fetch` must always be a safe recovery path (ADR-0017). What it cannot rebuild
the files carry: `jired.content_hash` is the hash of the server rendering the
file was written from, with the field empty, so a file that no longer matches
it holds an edit and the pull after a rebuild treats it as one, and a `NEW-`
file is given its row again when the workspace is opened. `viewed_at` is the one
exception and a deliberate one — the server does not know when this machine last
opened an issue and never will, so a fetch cannot rebuild it. It buys the issue
picker's `viewed` column; losing it with the database costs a sort order and
nothing else, which is why it does not earn a precious database of its own.
The permission scheme's synced copy is lost with the database too; the file
then reads as `unsynced` until a pull: one that matches the server is synced
again as it is, and one that differs is left alone until `--strategy` says
whose the difference is (`theirs` the server's, `ours` or `merge` the file's).

## Frontmatter schema (exact)

```yaml
key: PROJ-142            # RO (identity; edit = error)
id: "10023"              # RO (edit = error)
type: Story              # editable (issue-type move; validated)
status: In Progress      # editable → staged transition (validated)
priority: High           # editable
summary: Fix login flow  # editable (drives rename, ADR-0006/ADR-0007)
labels: [auth, backend]  # editable
components: [web]        # editable
assignee: "@[Ilya A](5b10a2…)"   # editable; `me` accepted as shorthand
reporter: "@[Jane D](5b1af9…)"   # RO
created: 2026-08-01T09:12:00Z    # RO
updated: 2026-08-16T14:03:00Z    # RO
sprint: [Sprint 41, Sprint 42]   # editable; oldest first, one written as a string
parent: PROJ-100         # editable
epic: PROJ-90            # editable (cloud: parent; dc: epic-link custom field)
fix_versions: [2.4.0]    # editable
affects_versions: []     # editable
links:                   # editable (typed issue links)
  - blocks: PROJ-150
  - relates to: PROJ-99
url: https://x.atlassian.net/browse/PROJ-142   # RO
due_date: 2026-09-14     # editable; a date, no time (Jira's duedate)
story_points: 5          # editable (well-known custom field)
custom:                  # unknown customs, round-trip untouched; edits pushed as-is
  customfield_10456: {value: "Platform"}   # unless listed in ignored_custom_fields
jired:                   # RO sync block — local edits ignored with a warning
  base_updated: 2026-08-16T14:03:00Z
  base_version: 7
  content_hash: sha256:9f2c…
  lossy: false
```

Edits to RO fields: warning + ignored (rewritten correctly on next pull);
edits to `key`/`id`: hard error. A top-level key jired does not know — added
by hand, or by a newer jired — is kept verbatim through every rewrite rather
than dropped.

`story_points:` is every story-point field the instance has, not one of them. A
Cloud site with both project styles has two — `Story Points`, which a
company-managed board estimates with, and `Story point estimate`, the
team-managed one — and neither is ever a `custom:` entry. The value is read from
the field that holds one (`Story Points` first where both do); a write goes to
the field the issue's edit or create screen carries, and among those to the one
already holding the estimate. `set --field customfield_…` naming either one
writes `story_points:`.

`sprint:` names every sprint the issue has been through or is queued for, oldest
first, because Jira's field is a list and an issue that rolls over stays in the
sprint it came from. One sprint is written as a plain string and read back as a
list of one, so files that predate the list form are unchanged; `sprints:` is
accepted on the way in. The last entry is where the issue is now and the only one
a push can move (a board call, ADR-0023); the earlier entries are the server's record
and an edit to them is reported rather than sent. No sprint at all is the backlog.

## JSON output versioning (ADR-0019)

Every stdout JSON object and stderr JSON error carries `"schema": "jired/<name>/1"`.
Breaking changes bump the integer; additive changes do not. `jired schema [name]`
prints the JSON Schemas so agents can validate.

Error shape (stderr in `--json` mode):

```json
{"schema":"jired/error/1","code":5,"kind":"conflict","message":"…","details":{}}
```
