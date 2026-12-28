# M9 — The project's permission scheme as a file (size: L)

**Goal:** a whole-project `jired pull` also writes `permission-scheme.toml` — who
holds each project permission — and `jired push` sends the grants added to and
removed from it, after checking every one of them against the server.

Depends on: nothing new. The patterns to copy are named per task below.

## Status

**Done** (0.42.0). The by-hand pass ran against the fixtures only: no live
Jira has been asked yet, so the two wire details under *What could not be
verified from here* are still unconfirmed, and step 7 of *Push* is what would
catch either.

## How to use this document

Work the tasks M9.0 → M9.9 in order. Each task is **one commit** that builds
and passes `cargo test`, `cargo fmt --check` and `cargo clippy --all-targets`
on its own. The release commit (M9.9) is last. Nothing is pushed until M9.9 is
done; then everything goes to `main` together.

If something here contradicts the code you find, the code wins for *how the
repository works* (names, helpers, test harness) and this document wins for
*what the feature does*. Do not redesign the format or the behaviour; if a
decision below cannot be implemented as written, stop and say which one and why.

Read before writing anything:

| File | Why |
|---|---|
| `CLAUDE.md` | release rule, "everything a change touches", house style for comments |
| `src/api/filter.rs` | the pattern for M9.1/M9.2: payload parsers and planned `Call`s shared by the REST and the fixture client |
| `src/api/client.rs` | the `JiraApi` trait and its parts |
| `src/api/datacenter/routes.rs` | the route table and its `every_route_is_in_the_table` test |
| `src/api/fixture.rs` (`impl Projects`, `impl Filters`, `record`, `applies`) | how the fixture "server" reads, records and applies writes |
| `src/sync/fetch.rs` (`run_with`, lines 65–102) | where metadata is refreshed best-effort |
| `src/sync/pull.rs` (`run_scoped`) | plan → abort check → dry-run return → writes |
| `src/sync/push.rs` (`run`, `PushReport`, `IssueResult`) and `src/cli/cmd/push.rs` | the push report and the confirm-then-send flow |
| `src/sync/status.rs`, `src/cli/render/{pull,push,status}.rs` | reports and how they are drawn |
| `tests/e2e.rs` (`Ws`, `journaled`) | the end-to-end harness |

## The design (decided — do not reopen)

### The file

`permission-scheme.toml` in the workspace root, beside the issue files. One per
workspace, because a workspace is one project (`workspace.project`).

```toml
# Permission scheme of DC — written by `jired pull`, sent back by `jired push`.
#
# Each permission lists who holds it. Add a holder to grant it, remove one to
# revoke it, and `KEY = []` leaves it to nobody; `jired push --dry-run` shows
# the calls first. A scheme can be shared: every project that uses this one
# changes with it. `[scheme]` says which scheme this is and is read-only.
#
# Holders: anyone, reporter, assignee, projectLead, applicationRole[:KEY],
# group:NAME, projectRole:NAME, user:USERNAME (an account id on Cloud),
# userCustomField:FIELD_ID, groupCustomField:FIELD_ID. The comments here are
# jired's and are rewritten with the file: yours are not kept.

[scheme]
id = "10000"
name = "Default software scheme"
description = "The scheme new software projects are given."

[permissions]
# Administer Projects
ADMINISTER_PROJECTS = [
    "projectRole:Administrators",
]

# Assignable User
ASSIGNABLE_USER = [
    "projectRole:Developers",
    "user:jane",  # Jane D
]

# Browse Projects
BROWSE_PROJECTS = [
    "applicationRole:jira-software",
    "projectRole:Developers",
]

# Create Issues
CREATE_ISSUES = [
    "projectRole:Developers",
]

# Edit Issues
EDIT_ISSUES = [
    "group:dc-ops",
    "reporter",
]

# Manage Sprints
MANAGE_SPRINTS_PERMISSION = []
```

That block is the exact rendering of the Data Center fixture in M9.1 (byte for
byte; the file ends with one `\n`). Rules:

- **`[permissions]`** has one entry for every *project* permission the server
  lists (`GET /permissions`, type `PROJECT`) plus any key a grant uses, sorted
  by key. A permission nobody holds is `KEY = []`. A non-empty list is written
  one holder per line, four-space indent, trailing comma. One blank line
  between entries. A key that is not `[A-Za-z0-9_-]+` is written quoted.
- **A holder is a string**: Jira's own holder `type`, then `:` and a parameter
  where the type takes one. Split at the *first* `:` only. The types are
  spelled exactly as the REST API spells them, so a type jired has never heard
  of round-trips untouched.

  | Holder type | Parameter in the file | Parameter on the wire |
  |---|---|---|
  | `anyone`, `reporter`, `assignee`, `projectLead` | none | none |
  | `applicationRole` | optional role key | the same |
  | `group` | group name | group name (`parameter`); on Cloud also `value` = group id when known |
  | `projectRole` | role **name** | role **id** |
  | `user` | username (DC) / account id (Cloud) | user **key** (DC) / account id (Cloud) |
  | `userCustomField`, `groupCustomField` | field id (`customfield_10100`) | the same |
  | anything else | whatever the server sent | the same |

- A user is also accepted in the mention form `jired users` prints —
  `user:@[Jane D](jane)` — and normalised to `user:jane` on read
  (`crate::value::parse_user`).
- **Comments are output only**: a `# <permission name>` line above each key
  when the catalog names it, and `  # <label>` after a `user:` holder (display
  name) or a custom-field holder (field name). The parser never reads them.
- **`[scheme]`** (`id`, `name`, `description`) is read-only. `description` is
  left out when the scheme has none. Editing `name`/`description` is a warning
  and is ignored; an `id` that is not the base scheme's id is a validation
  error (it is somebody else's file).
- Holders within a list sort as plain strings. Rendering is deterministic: the
  same scheme always produces the same bytes.

### What identifies a grant

A grant is the pair `(permission key, holder string)`. Everything — dirty
detection, merge, the push plan — compares these pairs as sets. The server's
numeric grant ids are looked up only when a grant is deleted. Dirty detection
is therefore semantic: reformatting the file or adding a comment is not an
edit.

### Snapshots

Kept in `state.db`'s existing `workspace` key/value table (no migration), as
the raw JSON the server sent, per project:

| Key | Value |
|---|---|
| `permission_scheme_remote:<PROJECT>` | the scheme as last fetched |
| `permission_scheme_base:<PROJECT>` | the scheme the file was last synced with |
| `permission_catalog` | JSON array of `PermissionDef` |

### Fetch

`fetch` refreshes the remote snapshot and the catalog when the scope is the
whole project (no issues named, no `--jql`, `--sprint`, `--board`) and
`permissions.sync` is not `false`. It is best-effort like versions and boards:
a server that refuses (most accounts are not administrators: 403) is reported
as `unavailable` in the fetch report and fails nothing.

### Pull

Runs only when no issues are named (`only.is_none()` in `run_scoped`), after
the abort-on-conflict check, so "exit 5 wrote nothing" stays true. Grants merge
as a set and **can never conflict**:

```
merged = (working − (base − remote)) ∪ (remote − base)
```

With `R` = remote as a doc, `B` = base as a doc (usable only if it exists *and*
its scheme id equals the remote's), `W` = the parsed file:

| File | Base | What pull does | `outcome` |
|---|---|---|---|
| missing | any | write `R`; base := remote | `created` |
| does not parse | any | `theirs`: write `R`, base := remote (`updated`). Otherwise leave it, warn | `unsynced` |
| parses | usable, remote did not change¹ | nothing — the file is not rewritten. Under `theirs` with local edits: write `R` (`updated`) | `unchanged` |
| parses | usable, remote changed¹ | write `merge(B, R, W)` (`theirs`: write `R`); base := remote | `updated` |
| parses, same grants as `R` | unusable | base := remote; file left alone | `unchanged` |
| parses, differs from `R` | unusable | `theirs`: write `R`. `ours`/`merge`: keep the file, base := remote (its differences are now local edits; `unchanged`). `abort` (default): leave file and base alone, warn | `unsynced` |

¹ "changed" = `diff(B, R)` is non-empty, or the scheme's name or description
differs.

`--dry-run` computes the outcome and writes nothing (no file, no base).
An `unsynced` scheme does **not** fail the pull or change its exit code: it is
a warning, and `push` refuses that file until it is settled.

### Push

The scheme is part of a push only when `jired push` names no issue, or names
the file itself (`jired push permission-scheme.toml` sends *only* the scheme).
Never with `--resume`, never from another command's `--push`.

1. Parse the file. Validate offline (below). Compute `delta = diff(B, W)`.
   Empty delta → the scheme is not in the report at all.
2. Read the live scheme. A different scheme id than the base → refused
   (`conflict`). Live grants ≠ base grants → **stale**, refused with exit 5
   unless `--force` or `--refresh-stale` (both mean: apply my delta on top,
   which for a set is always a correct merge).
3. Validate online: every *added* grant's permission key is in the live
   catalog, and its holder resolves (role name → id, group exists, user exists,
   custom field exists). Any problem → nothing is sent, exit 2.
4. Plan: one `grant_permission` op per added grant not already live, **then**
   one `revoke_permission` op per live grant matching a removed pair. Grants go
   first so swapping an administrator never leaves a window with none.
5. `--dry-run` stops here with the ops `planned`.
6. Send in order; the first failure marks the rest `skipped`.
7. Re-read the scheme. A sent grant that is not there, or a sent revoke that
   still is, is a failed op of kind `unsupported_server` (exit 10): a 2xx is
   not taken on trust.
8. Settle, always the same way: write `merge(B, after, W)` to the file, and set
   base := remote := `after`. After a full success that is exactly the server's
   scheme; after a partial one the unsent edits are still in the file and the
   next push plans only those. No journal is needed.

### Validation (offline: `status`, `push` before any request)

Errors (exit 2, nothing sent):

- the file is not valid TOML, has a top-level key other than `scheme` and
  `permissions`, has no `[permissions]`, or a permission's value is not an
  array of non-empty strings;
- `[scheme].id` is present and is not the base scheme's id;
- a permission key that is neither in the cached catalog nor in the base doc
  (skipped when the catalog cache is empty: unknown is not "no");
- a permission that holds grants in the base is **missing** from the file — a
  deleted line is not read as "revoke everything"; the message says to write
  `KEY = []`;
- a holder with a missing parameter (`group`, `projectRole`, `user`,
  `userCustomField`, `groupCustomField`), or with one it cannot take (`anyone`,
  `reporter`, `assignee`, `projectLead`);
- a holder type that is not in the table above and does not occur anywhere in
  the base doc.

Warnings (reported, never blocking):

- `[scheme].name` or `.description` was edited (read-only);
- `ADMINISTER_PROJECTS` or `BROWSE_PROJECTS` had holders and would have none;
- `anyone` is being added to a permission (people who are not logged in).

### Not in scope

Renaming a scheme or editing its description; assigning a different scheme to
the project; creating or deleting schemes — all since done, as commands, in
[PLAN-0013-permission-schemes.md](PLAN-0013-permission-schemes.md); `jired diff` and `jired reset` for
this file (to discard edits: delete the file and `jired pull`); naming the file
on `jired pull`; `jired-record` support; issue-security and notification
schemes.

### What could not be verified from here

No live Jira was available while planning. Two wire details come from
Atlassian's documentation and memory rather than a recording, and step 7 above
is what catches either being wrong on a real server — keep that step honest:

- Data Center stores a user holder by user **key** (`JIRAUSER10101`), not
  username, so an added `user:jane` is looked up (`GET user?username=jane`) and
  sent as its key. *Half confirmed, 2026-12-02:* a 10.7.4 **reads** a user
  grant back as `parameter` = the key with `user: {name, key, …}` beside it.
  Whether a grant is *accepted* by key is still to be sent
  ([PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md#answers-so-far), P-23).
- Cloud accepts `parameter` for every holder and prefers `value` (the group id)
  for groups.

Parsers must be tolerant: ids arrive as numbers or strings, and the expanded
sub-objects (`projectRole`, `group`, `user`, `field`) may be absent.

## Tasks

### M9.0 Commit this plan

`docs(plan): M9 — the permission scheme as a file`. This file, and an M9 row in
the table in `docs/plans/README.md` (status: in progress).

### M9.1 API: read the scheme and what its holders need

Commit: `feat(api): the permission scheme a project uses`

**Routes** (`src/api/datacenter/routes.rs`, a new `// ---- Permission schemes`
block; all five are declared by the vendored WADL — checked):

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `PROJECT_PERMISSION_SCHEME` | `getAssignedPermissionScheme` | GET | `project/{projectKeyOrId}/permissionscheme` | `expand` |
| `ALL_PERMISSIONS` | `getAllPermissions` | GET | `permissions` | — |
| `PROJECT_ROLES` | `getProjectRoles` | GET | `project/{projectIdOrKey}/role` | — |
| `FIND_GROUPS` | `findGroups` | GET | `groups/picker` | `query`, `exclude`, `maxResults`, `userName` |
| `GET_USER` | `getUser` | GET | `user` | `username`, `key`, `includeDeleted` |

Add each to `ALL`, to the id list in `every_route_is_in_the_table`, and bump its
`ALL.len()` assertion (55 → 60 here, 62 after M9.2). Note the template names
differ (`projectKeyOrId` vs `projectIdOrKey`): copy them exactly, the contract
test compares paths as strings. `getUser` is already an id in that list (for
`myself`); that is fine, the contract keys on method + path.

Cloud takes the same paths except the user lookup. In `src/api/cloud.rs` add
`pub const GET_USER: Route` — id `getUser`, GET, `user`, query `["accountId"]`.

**Model** (`src/api/model.rs`, after the filter types):

```rust
pub struct PermissionScheme {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub grants: Vec<PermissionGrant>,
    /// The payload as the server sent it: what the snapshot keeps.
    pub raw: serde_json::Value,
}
pub struct PermissionGrant { pub id: String, pub permission: String, pub holder: PermissionHolder }
pub struct PermissionHolder {
    pub kind: String,              // the server's `type`, verbatim
    pub parameter: Option<String>, // as the wire has it: role id, user key, group name, field id
    pub name: Option<String>,      // what the file spells it by, when that is not `parameter`
    pub label: Option<String>,     // for a comment only: a user's display name, a field's name
}
impl PermissionHolder {
    /// `kind`, or `kind:<name, else parameter>`.
    pub fn spelling(&self) -> String
}
#[derive(Serialize, Deserialize)] // cached in state.db
pub struct PermissionDef { pub key: String, pub name: String, pub description: Option<String>, pub project: bool }
pub struct ProjectRole { pub id: String, pub name: String }
pub struct GroupRef { pub name: String, pub id: Option<String> }
pub struct HolderUser { pub id: String, pub key: Option<String>, pub display_name: Option<String> }
```

Give them the derives their neighbours have (`Debug, Clone, PartialEq`).

**`src/api/permissions.rs`** (new; register in `src/api/mod.rs`), modelled on
`filter.rs`:

- `pub const EXPAND: &str = "all";`
- `scheme_from_json(&Value) -> Option<PermissionScheme>` — `id` via the same
  number-or-string handling `filter.rs` uses (`id_of`, private there: make it
  `pub(crate)` and reuse it); grants from
  `permissions[]`; a grant without `holder.type` or `permission` is skipped.
  Holder: `parameter` = `holder.parameter`, else `holder.value`, as a string.
  `name` = `projectRole.name` for `projectRole`; `group.name` for `group`;
  `user.name`, else `user.accountId`, for `user`; otherwise `None`.
  `label` = `user.displayName` for `user`; `field.name` for the two custom-field
  types.
- `catalog_from_json(&Value) -> Vec<PermissionDef>` — the payload is
  `{"permissions": {"KEY": {"key","name","type","description"}}}`;
  `project` = `type` equals `PROJECT` ignoring case, and `true` when `type` is
  absent. Sorted by key.
- `roles_from_json(&Value) -> Vec<ProjectRole>` — the payload is an object of
  role name → URL; the id is the URL's last path segment.
- `groups_from_json(&Value) -> Vec<GroupRef>` — `groups[].name`, `groups[].groupId`.
- `user_from_json(&Value) -> Option<HolderUser>` — `id` = `name`, else
  `accountId`; `key`; `displayName`.

**Trait** (`src/api/client.rs`): a new part, added to the `JiraApi` bound in
*both* places (the trait and the blanket `impl`) and to the `pub use` in
`src/api/mod.rs`:

```rust
/// Permission schemes: who may do what in a project.
#[async_trait]
pub trait Permissions: Send + Sync {
    /// The scheme a project is assigned, with its grants.
    async fn permission_scheme(&self, project: &str) -> Result<PermissionScheme>;
    /// Every permission the instance defines, global ones included.
    async fn permission_catalog(&self) -> Result<Vec<PermissionDef>>;
    async fn project_roles(&self, project: &str) -> Result<Vec<ProjectRole>>;
    /// The group of exactly this name, if there is one.
    async fn find_group(&self, name: &str) -> Result<Option<GroupRef>>;
    /// One user by the id the deployment names people by: a username on Data
    /// Center, an account id on Cloud.
    async fn find_user(&self, id: &str) -> Result<Option<HolderUser>>;
}
```

**REST** (`src/api/rest.rs`, a new `impl Permissions for Rest` after `Filters`):
`self.get(&route, args, query)` then the parser. `permission_scheme` sends
`expand=all` and turns an unparseable answer into a `JiredError::generic` with
the response as a detail (see `unreadable_filter`). `find_group` asks
`query=<name>&maxResults=50` and keeps the exact, case-insensitive name match.
`find_user` uses `routes::GET_USER` with `username` on Data Center and
`cloud::GET_USER` with `accountId` on Cloud; an error whose
`details["status"]` is `404` is `Ok(None)`.

**Fixture** (`src/api/fixture.rs`, `impl Permissions for FixtureClient`), read
with `read_json(&self.dir, …)` on every call so a test can rewrite the file
between commands:

| Method | File | Missing file |
|---|---|---|
| `permission_scheme` | `permissionscheme.json` (server shape) | `Err(JiredError::auth(…).with_detail("status", 403))` — the account may not read it |
| `permission_catalog` | `permissions.json` (server shape) | the same error |
| `project_roles` | `roles.json` (server shape) | the same error |
| `find_group` | `groups.json` — array of names | `Ok(None)` |
| `find_user` | `permission-users.json` — array of `{"id","key","display_name"}` | `Ok(None)` |

The *shared* fixture directories (`tests/fixtures/cloud`, `…/datacenter`) get
**none** of these files. That keeps every existing test on the "account may not
read the scheme" path, where nothing may change. Put the scheme fixtures in
`tests/fixtures/permission-scheme/datacenter/` and `…/cloud/`; M9.4's tests copy
them in.

Data Center fixture (invented data only — `jira.corp.example`, never a real
host or person):

- `permissionscheme.json`: id `10000`, name `Default software scheme`,
  description `The scheme new software projects are given.`, and these grants
  (ids 10004…): `ADMINISTER_PROJECTS` ← projectRole `10002` (expanded
  `projectRole: {"id": 10002, "name": "Administrators"}`); `ASSIGNABLE_USER` ←
  projectRole `10001` (`Developers`), user parameter `JIRAUSER10101` (expanded
  `user: {"name": "jane", "key": "JIRAUSER10101", "displayName": "Jane D"}`);
  `BROWSE_PROJECTS` ← applicationRole `jira-software`, projectRole `10001`;
  `CREATE_ISSUES` ← projectRole `10001`; `EDIT_ISSUES` ← group `dc-ops`
  (expanded `group: {"name": "dc-ops"}`), `reporter` (no parameter). Write the
  ids as JSON numbers, as Jira does.
- `permissions.json`: the six project permissions in the example above with
  the names in its comments, plus one `GLOBAL` (`ADMINISTER`, "Jira
  Administrators") that must *not* appear in the file.
- `roles.json`: `Administrators` → `…/rest/api/2/project/10200/role/10002`,
  `Developers` → `…/role/10001`, `Users` → `…/role/10000`.
- `groups.json`: `["dc-ops", "jira-administrators", "qa"]`.
- `permission-users.json`: `jane` / `JIRAUSER10101` / `Jane D`, and `ilya` /
  `JIRAUSER10100` / `Ilya A` (matches `myself.json`).

Cloud fixture: the same scheme with Cloud's spellings — the user holder's
`parameter` and `value` are an account id already used in
`tests/fixtures/cloud/issues.json`, with `user: {"accountId", "displayName"}`;
the group holder carries `parameter` (name) and `value` (an invented id) and
`groups.json` entries are objects `{"name", "id"}` there (accept both shapes).

**Tests** (unit, in `src/api/permissions.rs`): the Data Center payload parses
to the expected grants and spellings; the Cloud payload does; a holder with no
expansion falls back to its parameter; numeric and string ids both parse; the
catalog marks `GLOBAL` as not `project`; roles take their id from the URL.

Done when: `cargo test` passes, including `tests/dc_spec_contract.rs` (it reads
`routes::ALL`, so the new routes are checked against the WADL automatically).

### M9.2 API: grant and revoke

Commit: `feat(api): grant and revoke a permission`

Routes (both in the WADL — checked): `CREATE_PERMISSION_GRANT` —
`createPermissionGrant`, POST, `permissionscheme/{schemeId}/permission`, query
`expand`; `DELETE_PERMISSION_GRANT` — `deletePermissionSchemeEntity`, DELETE,
`permissionscheme/{schemeId}/permission/{permissionId}`. `ALL.len()` → 62.

Model: `pub struct GrantInput { pub permission: String, pub kind: String,
pub parameter: Option<String>, pub value: Option<String> }`.

`src/api/permissions.rs`: `add_grant(d, scheme_id, &GrantInput) -> filter::Call`
and `delete_grant(d, scheme_id, grant_id) -> filter::Call`. Build the `Call`
struct directly (its fields are public; `Call::new` is private and
filter-shaped): `method: route.method`, `path: route.url(d.api_prefix(), …, &[])`.
The body is `{"holder": {"type": kind, "parameter": …, "value": …},
"permission": key}` with absent members left out; `Value::Null` for the delete.

Trait: `add_permission_grant(&self, scheme_id: &str, grant: &GrantInput) ->
Result<()>` and `delete_permission_grant(&self, scheme_id: &str, grant_id: &str)
-> Result<()>`. REST: `self.send(&call).await?`.

Fixture, the way `apply_filter_call` does it: `self.record(method, &path,
body)?` first (that is what makes `faults.json` and the call journal work),
return `Ok(())` if `!self.applies(method, &path)` (`ignored.json`), then change
`permissionscheme.json` on disk. Adding appends
`{"id": <self.next_id() as a number>, "holder": …, "permission": …}` with the
holder expanded the way the server would (`projectRole` from `roles.json` by
id, `user` from `permission-users.json` by key or id, `group: {"name"}`);
adding a pair that is already there changes nothing. A group that is not in
`groups.json` is `bad_request("Group … does not exist")`. Deleting removes the
grant with that id, or is a usage error with `with_detail("status", 404)`.

Tests: the two calls' method, path and body on both deployments (see
`cloud_paths_are_unchanged` in `rest.rs` for the style); a `None` parameter
leaves the member out.

### M9.3 The file format

Commit: `feat(doc): permission-scheme.toml`

`src/doc/permissions.rs` (register in `src/doc/mod.rs`). `doc` may not name
`api`, `cli` or `sync` (`tests/layering.rs`); `crate::value` is allowed.

```rust
pub const FILE_NAME: &str = "permission-scheme.toml";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SchemeDoc {
    pub id: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    /// Permission key → the holders it lists. An empty set is a permission
    /// nobody holds, which is not the same as a key that is absent.
    pub permissions: BTreeMap<String, BTreeSet<String>>,
}

/// What the renderer writes as comments and the parser never reads.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    pub project: String,
    pub permission_names: BTreeMap<String, String>, // key → "Browse Projects"
    pub holder_labels: BTreeMap<String, String>,    // holder string → "Jane D"
}

impl SchemeDoc {
    pub fn parse(text: &str) -> Result<Self>;
    pub fn render(&self, notes: &Notes) -> String;
    /// Every (permission, holder) pair.
    pub fn grants(&self) -> BTreeSet<(String, String)>;
}
/// Whether a command-line argument names this file: its last path component.
pub fn names_file(arg: &str) -> bool;
/// `("group", Some("dc-ops"))`; split at the first `:`.
pub fn split_holder(holder: &str) -> (&str, Option<&str>);
```

Parse with `toml_edit::DocumentMut`, the way `src/config/file.rs` does
(`text.parse()`, `item.get(..)`, `as_table_like()`, `Value::Array`). Every
failure is `JiredError::usage(format!("{FILE_NAME}: …"))` with
`.with_detail("file", FILE_NAME)` and the hint `fix the file, or delete it and
run "jired pull" to write it again`. Enforce the structural errors listed
under *Validation*. `[scheme].id` may be a string or an integer. Holder strings
are trimmed; `user:@[Name](id)` becomes `user:id`; duplicates collapse.

Render by building the string by hand — the comments and the layout are the
format, and `toml_edit`'s decor API is more code than the output is worth.
Quote strings with a small private `quote()` (escape `\`, `"`, `\n`, `\r`,
`\t`, other control characters as `\u00XX`). The header comment is the fixed
text in the example with the project key substituted.

Tests (unit): the example above renders byte for byte from the equivalent doc
and notes; `parse(render(d)) == d`, including a holder and a description with
`"`, `\` and non-ASCII in them and a key that needs quoting; rendering twice is
identical; each structural error names what is wrong; the mention form
normalises; a reformatted file with user comments parses to the same doc.

### M9.4 Snapshots, the set merge, and pull

Commit: `feat(pull): a project pull writes its permission scheme`

**Setting.** `permissions.sync` in `src/config/keys.rs`: copy the `KeyDef` of
`sprints.include_closed` (`Kind::Bool`, env `JIRED_PERMISSIONS_SYNC`, doc
"Sync the project's permission scheme into permission-scheme.toml (default
true)"). Then `grep -rn "sprints.include_closed"` across the repository and
mirror every other place that key is listed (docs, generated docs, tests).

**State** (`src/store/state.rs`, in the `workspace key/value` section; keys as
in *Snapshots* above, the project upper-cased as `versions_key` does):

```rust
pub enum SchemeSide { Base, Remote }
pub fn permission_scheme(&self, project: &str, side: SchemeSide) -> Result<Option<serde_json::Value>>;
pub fn set_permission_scheme(&self, project: &str, side: SchemeSide, raw: Option<&serde_json::Value>) -> Result<()>; // None deletes
pub fn permission_catalog(&self) -> Result<Vec<crate::api::PermissionDef>>;   // unreadable → empty, like `versions`
pub fn save_permission_catalog(&self, defs: &[crate::api::PermissionDef]) -> Result<()>;
```

**`src/sync/permissions.rs`** (new; register in `src/sync/mod.rs`; `sync` may
not name `cli` or `style`). Pure functions first, each unit-tested:

```rust
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GrantChange { pub permission: String, pub holder: String }
pub struct Delta { pub added: Vec<GrantChange>, pub removed: Vec<GrantChange> } // both sorted

/// The scheme as the file spells it, and the comments that go with it.
pub fn to_doc(scheme: &PermissionScheme, catalog: &[PermissionDef], project: &str) -> (SchemeDoc, Notes);
/// What `to` grants that `from` does not, and the reverse.
pub fn diff(from: &SchemeDoc, to: &SchemeDoc) -> Delta;
pub fn merge(base: &SchemeDoc, remote: &SchemeDoc, working: &SchemeDoc) -> SchemeDoc;
```

`to_doc`: every catalog entry with `project == true` gets an (empty) entry,
then every grant inserts `holder.spelling()` under its permission.
`merge`: grants by the formula above; the result's keys are the remote's keys
plus any key that ends up with a grant; `id`, `name`, `description` from the
remote.

Then the engine half:

```rust
#[derive(Debug, Clone, Serialize)]
pub struct SchemeFetch {
    pub status: &'static str, // "refreshed" | "unchanged" | "unavailable"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct SchemeRef { pub id: String, pub name: String }
#[derive(Debug, Clone, Serialize)]
pub struct SchemePull {
    pub file: String,
    pub scheme: SchemeRef,
    pub outcome: &'static str, // "created" | "updated" | "unchanged" | "unsynced"
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<GrantChange>,   // what the server gained since the last sync
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<GrantChange>, // what it lost
    /// Grants the file adds or removes that are still waiting for a push.
    pub local_edits: usize,
}

pub fn enabled(ctx: &mut Context) -> Result<bool>; // permissions.sync, default true
pub fn refresh(engine: &Engine, client: &dyn JiraApi, project: &str) -> Result<SchemeFetch>;
pub fn pull(ctx: &mut Context, engine: &Engine, strategy: Strategy, dry_run: bool,
            fetched: Option<&SchemeFetch>, warnings: &mut Vec<String>) -> Result<Option<SchemePull>>;
```

`refresh`: an error from `client.permission_scheme` is not an error of the
fetch — `tracing::debug!` it and return `unavailable` with `e.message` as the
reason. On success store the remote snapshot (`scheme.raw`), save the catalog
when `permission_catalog()` answers non-empty (a failure there is a debug line;
the old cache stands), and report `unchanged` when the stored raw was already
equal, else `refreshed`.

`pull`: `Ok(None)` when not `enabled`, when there is no `workspace.project`, or
when there is no remote snapshot. When `fetched` says `unavailable`: change
nothing, and if the file exists push the warning `cannot read the permission
scheme: {reason} — permission-scheme.toml was left as it was`; return
`Ok(None)`. Otherwise follow the table under *Pull* exactly. Write with
`crate::workspace::write_atomic(&engine.projector.root().join(FILE_NAME), text)`.
Warnings for `unsynced`:

- unparseable: `permission-scheme.toml: {parse message} — fix it, or delete it
  and pull again`
- no usable base: `permission-scheme.toml differs from the server and jired has
  no synced copy to tell your edits from the server's: delete the file and pull
  to take the server's, or "jired pull --strategy ours" to keep it as an edit`

**Wiring.**

- `src/sync/fetch.rs`: `FetchReport` gains
  `#[serde(skip_serializing_if = "Option::is_none")] pub permission_scheme:
  Option<SchemeFetch>`. In `run_with`, move the two lines that compute `named`
  and `scope_is_whole_project` above the metadata block (they depend only on
  `args`), and inside `if let Some(project) = …`, after the versions refresh,
  call `refresh` when `scope_is_whole_project && permissions::enabled(ctx)?`.
- `src/sync/pull.rs`: `PullReport` gains
  `#[serde(skip_serializing_if = "Option::is_none")] pub permission_scheme:
  Option<SchemePull>`. In `run_scoped`, **after** the
  `if !report.conflicts.is_empty() && strategy == Strategy::Abort { … return }`
  block and **before** `if args.dry_run {`, when `only.is_none()`:
  call `permissions::pull`; `Ok(s)` → `report.permission_scheme = s`; `Err(e)`
  → push `format!("{FILE_NAME}: {}", e.message)` onto `report.warnings`. A
  scheme problem never fails a pull.
- `src/cli/render/pull.rs`: after the `renamed` loop, for `created` print
  `  new       permission-scheme.toml  <scheme name>`, for `updated` the same
  with `updated` and one line per change beneath it, in the indent the field
  changes use: `+ <permission padded to 18>  <holder>` for added, `-` for
  removed. Print nothing for `unchanged` and `unsynced`. The totals line counts
  issues only and does not change.
- `schemas/pull.json` and `schemas/fetch.json`: add the `permission_scheme`
  property with these shapes (enums for `outcome` and `status`, descriptions in
  the voice of the neighbouring ones). Not in `required`.

**Tests** (`tests/e2e.rs`; add a helper `fn with_permission_scheme(ws: &Ws)`
that copies `tests/fixtures/permission-scheme/<deployment>/*` into
`ws.fixtures`, and one that edits `permissionscheme.json` there). Data Center
unless said otherwise:

1. `a_project_pull_writes_the_permission_scheme` — the file equals the example
   in this document byte for byte; the report says `created`.
2. `an_account_that_may_not_read_the_scheme_pulls_without_one` — no helper: no
   file, no `permission_scheme` in the report, `fetched.permission_scheme.status
   == "unavailable"`, exit 0.
3. `re_pulling_an_unchanged_scheme_does_not_rewrite_the_file` — add a comment
   to the file, pull again, the comment is still there; `unchanged`.
4. `a_grant_added_on_the_server_merges_into_an_edited_file` — edit the file
   (add `group:qa` to `BROWSE_PROJECTS`), add a different grant on the "server",
   pull: both are in the file, `updated`, `added` names the server's,
   `local_edits == 1`.
5. `a_grant_revoked_on_the_server_leaves_the_file_too`.
6. `a_named_pull_leaves_the_scheme_alone` — `pull DC-77` writes no file.
7. `a_dry_run_pull_writes_no_scheme_file` — and reports `created`.
8. `strategy_theirs_discards_the_schemes_local_edits`.
9. `a_scheme_file_with_no_synced_copy_is_left_alone` — pull, edit the file,
   delete `.jired/state.db`, pull: file untouched, `unsynced`, a warning, exit 0.
10. `permissions_sync_off_writes_no_scheme` — `JIRED_PERMISSIONS_SYNC=false`.
11. `the_scheme_is_written_on_cloud_too` — the user holder is the account id
    with the display name as its comment.
12. Extend a schema check: the `pull` and `fetch` documents of test 1 validate
    against their schemas (see `every_json_output_validates_against_its_published_schema`).

Unit tests for `merge` (every row: added/removed on each side, on both sides,
untouched), `diff`, `to_doc` (global permissions left out, a grant on a key the
catalog lacks still listed), and the state accessors round-tripping.

### M9.5 Status

Commit: `feat(status): the permission scheme's local edits`

`src/sync/permissions.rs`:

```rust
pub struct Problems { pub errors: Vec<String>, pub warnings: Vec<String> }
pub fn validate(working: &SchemeDoc, base: &SchemeDoc, catalog: &[PermissionDef]) -> Problems;

#[derive(Debug, Clone, Serialize)]
pub struct SchemeStatus {
    pub file: String,
    pub state: &'static str, // "dirty" | "unsynced" | "invalid"
    pub added: Vec<GrantChange>,
    pub removed: Vec<GrantChange>,
    pub problems: Vec<String>,
}
/// The scheme file's local edits, or `None` when there are none to speak of.
pub fn local(ctx: &mut Context, engine: &Engine) -> Result<Option<SchemeStatus>>;
```

`validate` implements the non-structural rules under *Validation*. `local`:
`None` when disabled, no project, or no file. A file that does not parse is
`invalid` with the message as its one problem. No usable base: `None` if a
remote snapshot exists and holds the same grants, else `unsynced` with the
problem `no synced copy to compare against — run "jired pull"`. Otherwise
`delta = diff(base, working)` and `problems = validate(…).errors`; `None` when
both are empty, else `dirty`.

Wiring:

- `src/sync/status.rs`: `StatusReport` and `WorkspaceState` each gain
  `#[serde(skip_serializing_if = "Option::is_none")] pub permission_scheme:
  Option<SchemeStatus>`; `is_clean()` requires it to be `None`, and
  `WorkspaceState::now` copies it. Do **not** put the file into `dirty`: that
  list is issue keys, and `reset`, `diff` and `pull --strategy theirs` walk it.
- `src/cli/render/status.rs` (both `render` functions): a block
  `permission-scheme.toml has local edits:` followed by `  + PERMISSION  holder`,
  `  - PERMISSION  holder`, and `  ! problem` lines, styled like the dirty block.
- `src/cli/cmd/pull.rs`: the `theirs` pre-check also names the file, in the
  same words it uses for an issue (`permission-scheme.toml has local edits that
  will be discarded`), and asks when the file is the only thing dirty
  (`overwrite permission-scheme.toml with the server's copy?`). Use
  `permissions::local` through an `Engine::open(ctx)` of its own, as
  `dirty_keys` does.
- `schemas/status.json`, and wherever a `WorkspaceState` is embedded
  (`grep -rn '"pending_ops"' schemas/`): add the property.

Tests: unit tests for every `validate` rule (one test per error and per
warning). e2e: `status_lists_the_schemes_local_edits` (added, removed, and that
a clean file is absent from the report); `status_names_an_unknown_permission`;
`a_pull_with_scheme_edits_pending_does_not_end_on_nothing_to_push`.

### M9.6 Push

Commit: `feat(push): send the permission scheme's grants, validated first`

**Options.** `src/sync/push.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SchemePush {
    /// Issues only: what every caller but `jired push` itself wants.
    #[default]
    Skip,
    /// Issues, and the scheme after them.
    Include,
    /// The scheme alone: the file was the only thing named.
    Only,
}
```

and `pub scheme: SchemePush` on `PushOptions`. The default being `Skip` is the
safety property: `create --push`, `edit --push`, `sprint add --push` and the
rest build `PushOptions` with `..Default::default()` and must never send a
scheme. `PushArgs::options()` in `src/cli/cmd/push.rs` is the only place that
sets anything else: partition `self.issues` with
`crate::doc::permissions::names_file`; only the file named → `Only` with
`issues` empty; the file and issues → `Include` with the issues; nothing named
and not `--resume` → `Include`; otherwise `Skip`.

**Trap:** `retry_stale` builds its options with `..args.clone()`. Set
`scheme: SchemePush::Skip` there explicitly, or the scheme is pushed twice.

**Report.** `PushReport` gains
`#[serde(skip_serializing_if = "Option::is_none")] pub permission_scheme:
Option<IssueResult>` — the same shape as an issue's result, with `key` =
`permission-scheme.toml` and `new_key` always `None`. It is a field of its own
and is *not* pushed into `results`, which stays issues only (`verify`,
`refresh_parents`, the stale list and the pending-ops loop all walk it).
`PushReport` is built as a literal twice in `run` and five times in the
`tests` module at the bottom of `push.rs`: add `fn empty(dry_run: bool) -> Self`,
use it in `run`, and give the test literals the new field. (`StatusReport` has
one such literal in the tests of `status.rs`, for M9.5.) Make
`IssueResult::failed` and `IssueResult::ok` `pub(crate)`.

Add `fn all_results(&self) -> impl Iterator<Item = &IssueResult>` (issues, then
the scheme) and use it in `exit_code` and `op_count`, and in `plan_lines` in
`src/cli/render/push.rs`. `summary.ok` / `summary.failed` count the scheme as
one result when it is present.

**Engine.** In `run`, right after `let client = engine.client(ctx)?;`:
if `args.scheme == SchemePush::Only`, build an empty report, set its
`permission_scheme` from `permissions::push`, fill `summary`, return. For
`Include`, call it just before `report.summary = …` at the end.

```rust
// src/sync/permissions.rs
pub fn push(ctx: &mut Context, engine: &Engine, client: &dyn JiraApi,
            args: &PushOptions, warnings: &mut Vec<String>) -> Result<Option<IssueResult>>;
```

Follow the eight steps under *Push*. Things to get exactly right:

- `Ok(None)` when: disabled, no project, the file does not exist, or the delta
  is empty (validation warnings still go to `warnings`).
- Every refusal is `Ok(Some(IssueResult::failed(FILE_NAME, &err)))`, never an
  `Err`: a scheme that cannot be pushed must not discard the issues' results.
  The errors, with their kinds (the kind is what sets the exit code):

  | Situation | Constructor | Message / hint |
  |---|---|---|
  | file exists, no base | `conflict` | `permission-scheme.toml has no synced copy to compare against` / `run "jired pull" first` |
  | does not parse | the parse error | as `parse` returned it |
  | offline or online validation | `usage` | `permission-scheme.toml: ` + the problems joined with `; ` |
  | the project uses another scheme now | `conflict` | names both schemes / `"jired pull" writes the new one` |
  | stale | `conflict` | `the permission scheme changed on the server since the last pull` / `"jired pull" merges it in — grants merge as a set and cannot conflict — or "jired push --force" sends your changes on top` |
  | reading the live scheme failed | the error itself | |

- Resolving an added holder into a `GrantInput`:

  | Type | How |
  |---|---|
  | `anyone`, `reporter`, `assignee`, `projectLead`, `applicationRole` | as written |
  | `projectRole` | `client.project_roles(project)` once per push; match the name ignoring case, else the id; no match → problem listing the role names; the listing failing → problem |
  | `group` | `client.find_group(name)`; `None` → problem `no group named …`; `value` = its id on Cloud |
  | `user` | `client.find_user(id)`; `None` → problem; `parameter` = its `key`, else its `id` |
  | `userCustomField`, `groupCustomField` | must be an id in `engine.state.field_meta_by_id()` when that cache is not empty |
  | any other type | as written, with a warning that jired does not know the type |

  A group or user lookup that *errors* (rather than answering "none") is
  unknown, not "no": send the parameter as written and add a warning.
- Ops: `kind` `grant_permission` with summary `"{permission} to {holder}"`, and
  `revoke_permission` with `"{permission} from {holder}"`. `request` is
  `{"method", "path", "body"}` taken from the `Call` that
  `api::permissions::add_grant` / `delete_grant` plans — the dry run prints the
  call that will be sent, not a second idea of it.
- After sending anything (step 7–8): re-read, verify, write
  `merge(base, after, working)`, and set base and remote to `after.raw`. If the
  re-read itself fails, change neither the file nor the base and return a
  failed result with that error and the hint `run "jired pull"`.
- `ok` is true only when every op is `done`. `error`, `error_kind` and `hint`
  come from the first op that is not.

**CLI** (`src/cli/cmd/push.rs`): "nothing planned" is
`plan.results.is_empty() && plan.permission_scheme.is_none()`. The question
names what it covers: `… across N issue(s)?`, `… across N issue(s) and the
permission scheme?`, or `… across the permission scheme?`.

**Render** (`src/cli/render/push.rs`): "nothing to push" only when both are
absent. The closing `pushed N issue(s)` lines are printed only when there are
issue results, and count issues only; when the scheme was part of a real push
add `permission scheme updated` or `permission scheme not updated`.

**Schema** `schemas/push.json`: `permission_scheme`, the same shape as an item
of `results`; say in `summary`'s description that the scheme counts as one.

**Tests** (`tests/e2e.rs`, Data Center, with `journaled` for the calls):

1. `push_dry_run_shows_the_grant_calls_and_sends_nothing` — kinds, `planned`,
   method, path and body of each; the journal is empty; status still dirty.
2. `push_grants_then_revokes_and_leaves_the_scheme_clean` — the POST comes
   before the DELETE; the role goes out as its id
   (`{"holder": {"type": "projectRole", "parameter": "10000"}, …}` for `Users`);
   the DELETE path ends in the grant's id; `status` is clean afterwards.
3. `a_user_is_granted_by_key_on_data_center` — `user:ilya` goes out as
   `JIRAUSER10100`.
4. `an_unknown_permission_is_refused_before_anything_is_sent` — exit 2, empty
   journal, the edit still in the file.
5. `a_group_the_server_does_not_have_is_refused_before_anything_is_sent`.
6. `a_role_the_project_does_not_have_names_the_ones_it_does`.
7. `a_deleted_permission_line_is_not_read_as_revoke_everything` — exit 2.
8. `a_scheme_the_server_changed_is_refused_as_stale` — exit 5, empty journal;
   then `--force` sends the delta and the file ends up with the server's
   change in it as well.
9. `a_grant_the_server_accepts_and_ignores_is_exit_10` — `ignored.json` with the
   POST path; the grant is still in the file and still in `status`.
10. `a_failed_grant_skips_the_rest_and_keeps_them_in_the_file` — `faults.json`;
    then remove the fault and push again: only the remaining ops are sent.
11. `naming_the_file_pushes_only_the_scheme` — with a dirty issue too:
    `results` is empty and the issue is still dirty.
12. `naming_an_issue_leaves_the_scheme_alone`.
13. `another_commands_push_never_sends_the_scheme` — `comment … --push` (or any
    `--push`) with scheme edits pending: no permission call in the journal.
14. `a_cloud_group_grant_carries_its_id` (Cloud).
15. The `push` documents of tests 1 and 2 validate against `schemas/push.json`.

### M9.7 Documentation

Commit: `docs: the permission scheme file`

Everything `CLAUDE.md` lists under "Everything a change touches":

- `README.md`: a `### Permission scheme` section under *Commands* (after
  *Saved filters*) with the example file, the holder table, what pull and push
  do with it, the stale and validation behaviour, who can use it (reading needs
  project or Jira administration; changing grants needs Jira administration),
  the shared-scheme warning and `permissions.sync`. Add it to the Contents
  list, mention it in the `pull` and `push` rows of the command table, and in
  the "More than issues" cell.
- `docs/specs/SPEC-0001-commands.md`: the `pull`, `push`, `status` and `fetch` sections —
  the new JSON fields and the rules above, in that document's voice.
- `docs/architecture.md`: the three `workspace` keys, and a line each in
  the fetch / pull / push data flows.
- `docs/sync-algorithm.md`: the set merge and why it has no conflicts.
- `src/cli/cmd/init_agents.rs`: a row for `permission-scheme.toml` in the
  "Files and folders" table, and a short `## Permission scheme` section (the
  holder spellings; edit → `jired push permission-scheme.toml --dry-run` →
  push; never delete a permission's line, write `KEY = []`; exit 2/5/10
  meanings). Every sentence there is a promise the code keeps — write only
  what M9.4–M9.6 implemented. Update the tests in that file and in
  `tests/e2e.rs` that pin the generated text.
- This file's **Status** → done; the M9 row in `docs/plans/README.md` → done.

### M9.8 Check the whole

No commit of its own unless something is found. Run `cargo fmt`, `cargo clippy
--all-targets` (clean), `cargo test` (all green). Then by hand, against the
fixtures, in a scratch directory: `init`, `pull`, edit the file, `status`,
`push -n`, `push`, `status`. Read the terminal output as a user would and fix
what reads badly, in the commit it belongs to (amend before anything is
pushed).

### M9.9 Release

Commit: `release: 0.42.0` — last, on top.

A new file, new settings and new `--json` fields are a **minor** bump.
`version = "0.42.0"` in `Cargo.toml`; `cargo build` so `Cargo.lock` follows;
`## [0.42.0] — <the date of the push>` at the top of `CHANGELOG.md` with an
`### Added` entry that shows the file and says, for a user, what pull and push
now do with it (look at 0.40.0's entry for the voice). `tests/release_rule.rs`
checks all three. Then push `main`.

## Traps, collected

- **The shared fixtures must not gain the scheme files.** Hundreds of existing
  tests pull; all of them must keep seeing "unavailable" and no new file.
- **`PushOptions::scheme` defaults to `Skip`, and `retry_stale` must force it.**
- **The scheme never goes into `results`, `dirty`, or `conflicts`.** Those are
  issue lists with other readers.
- **A scheme problem never fails a pull** and never returns `Err` from a push.
- **Exit 5 from a pull still means nothing was written**: the scheme is handled
  after the abort check, never before.
- **`doc` cannot name `api`.** The conversion between the wire model and
  `SchemeDoc` lives in `sync::permissions` (`to_doc`), not in `doc`.
- **Schemas**: `out.emit` names are unchanged, so no new schema file — but
  every new field goes into the existing schema it appears in.
- **Comments say why.** Match the density and voice of the file you are in;
  no comment that restates the code.
- **No real names.** Fixtures and examples use `jira.corp.example`,
  `fixture.invalid`, and the people already in the fixtures.
