# M12 — Roles: the commands, and `admin/roles.toml` (size: M)

**Goal:** `jired roles` and `jired role create|edit|delete` manage the
instance's project roles; and a whole-project `jired pull` writes
`admin/roles.toml` — who holds each role *in this project* — which `jired
push` sends back as members added and removed, validated first.

Depends on: M9 (0.42.0), whose file, merge and push this copies; M11 for the
shared `Session`, `connect` and `say_calls` of `src/cli/cmd/session.rs`
(M11.3) and nothing else. No part
of M10's code.

## Status

**Built, not released.** M12.1–M12.9, 2026-12-02. It becomes *done* with the
release commit, when the user asks for one. Not yet run against a live Jira:
that a member is added by username is still Atlassian's reference.

## How to use this document

Work the tasks M12.1 → M12.9 in order. Each task is **one commit** that builds
and passes `cargo test`, `cargo fmt --check` and `cargo clippy --all-targets`
on its own. Nothing is pushed and no version is bumped until the user asks.

If something here contradicts the code you find, the code wins for *how the
repository works* and this document wins for *what the feature does*. Do not
redesign the format or the behaviour; if a decision below cannot be implemented
as written, stop and say which one and why.

**The whole of this milestone is M9 done a second time for a simpler object.**
Read [m9-permission-scheme.md](m9-permission-scheme.md) from top to bottom
first, then the code it produced:

| File | What to copy from it |
|---|---|
| `src/doc/permissions.rs` | the file format: parse with `toml_edit`, render by hand, `names_file`, `split_holder`, `quote` |
| `src/sync/permissions.rs` | `to_doc`, `diff`, `merge`, `refresh`, `pull`, `validate`, `local`, `push` and its `Resolver` — every function here has a twin there |
| `src/api/permissions.rs`, the `Permissions` trait, its REST and fixture impls | parsers, planned calls, the fixture that records and applies |
| `src/store/state.rs` (`permission_scheme`, `set_permission_scheme`, `SchemeSide`) | snapshots in the `workspace` key/value table |
| `src/sync/fetch.rs`, `pull.rs`, `status.rs`, `push.rs`, `src/cli/cmd/push.rs`, `src/cli/render/{pull,push,status}.rs` | where the scheme is wired in: roles go in beside it, in the same places |
| `tests/e2e.rs` from `fn with_permission_scheme` to the end of the scheme tests | every test here has a twin there |
| `src/cli/cmd/filter.rs` | the pattern for `jired role create|edit|delete` |

## The design (decided — do not reopen)

### Two things called a role

- A **role** is an instance-wide name: *Administrators*, *Developers*. Creating,
  renaming and deleting one is `jired role …` — commands, like `jired group …`.
- A role's **members in a project** are per project. That is the file.

A role also has *default members*, copied into each new project. They are not
in this milestone.

### The file

`admin/roles.toml` under the workspace root. The `admin/` folder is created by
the first pull that writes into it.

```toml
# Project roles of DC — written by `jired pull`, sent back by `jired push`.
#
# Each role lists who holds it in this project. Add a member to give them the
# role, remove one to take it away, and `ROLE = []` leaves it to nobody;
# `jired push admin/roles.toml --dry-run` shows the calls first.
#
# Members: group:NAME, user:USERNAME (an account id on Cloud). The comments
# here are jired's and are rewritten with the file: yours are not kept.

[roles]
Administrators = [
    "group:jira-administrators",
    "user:ilya",  # Ilya A
]

Developers = [
    "group:dc-ops",
    "user:jane",  # Jane D
]

"Service Desk Team" = []

Users = []
```

That block is the exact rendering of the Data Center fixture in M12.2 (byte for
byte; the file ends with one `\n`). Rules:

- **`[roles]`** has one entry for every role the project has, sorted by name as
  plain strings. A role nobody holds is `NAME = []`. A non-empty list is one
  member per line, four-space indent, trailing comma; one blank line between
  entries. A name that is not `[A-Za-z0-9_-]+` is written quoted, with the
  same `quote()` the scheme file uses.
- **A member is a string**: `user:` or `group:` and what names them — exactly
  the two spellings `permission-scheme.toml` uses for the same things, so a
  line can be copied between the files. Split at the first `:`.

  | Member | In the file | On the wire, to add | On the wire, to remove |
  |---|---|---|---|
  | `user` (Data Center) | username | body `{"user": ["jane"]}` | query `user=jane` |
  | `user` (Cloud) | account id | body `{"user": ["5b10a2…"]}` | query `user=5b10a2…` |
  | `group` (Data Center) | group name | body `{"group": ["dc-ops"]}` | query `group=dc-ops` |
  | `group` (Cloud) | group name | body `{"groupId": ["…"]}` when the id is known, else `{"group": ["name"]}` | query `groupId=…`, else `group=name` |

- A user is also accepted in the mention form, `user:@[Jane D](jane)`, and
  normalised on read (`crate::value::parse_user`).
- **Comments are output only**: `  # <display name>` after a `user:` member.
- There is no identity table. A role is its name; the id is looked up when a
  call needs one. A role renamed on the server shows up as one key leaving the
  file and another arriving.
- Rendering is deterministic: the same roles always produce the same bytes.

### What identifies a membership

The pair `(role name, member string)`. Dirty detection, merge and the push plan
compare these pairs as sets, exactly as grants are compared. Reformatting the
file is not an edit.

### Setting

`admin.sync`: which administration files a whole-project pull writes. A list;
empty by default; this milestone gives it one legal element, `roles`. Opt-in,
unlike `permissions.sync`, because reading the members takes one request per
role and an instance can have ninety.

### Snapshots

In `state.db`'s `workspace` key/value table, per project, as a JSON array of
the role payloads the server sent (each `{"id", "name", "description",
"actors": […]}`), sorted by name:

| Key | Value |
|---|---|
| `project_roles_remote:<PROJECT>` | as last fetched |
| `project_roles_base:<PROJECT>` | as the file was last synced with |

### Fetch, pull, status, push

Identical to M9's sections of the same names, with these differences and no
others:

- **Enabled** means `admin.sync` contains `roles` (default: it does not).
- **Fetch** reads `GET project/{key}/role` and then each role, a few at a time
  (`buffer_unordered(crate::api::CONCURRENCY)`, as `fetch.rs` reads issues), and
  stores the array. A refusal is `unavailable` in the fetch report and fails
  nothing.
- **Pull** follows M9's table with one simplification: a base is *usable*
  whenever it exists (there is no scheme id to compare). The merge is the same
  formula, `(working − (base − remote)) ∪ (remote − base)`.
- **Push** follows M9's eight steps. There is no "another scheme" refusal.
  Stale = the live members differ from the base's. Ops are `add_role_member`
  (summary `"{role}: {member}"`) then `remove_role_member`, additions first.
- **Scope of a push**: `jired push` with nothing named sends issues, the
  scheme and the roles. `jired push admin/roles.toml` sends only the roles;
  `jired push permission-scheme.toml admin/roles.toml` only those two; a file
  named beside issues is sent with them and the other file is left alone.
  Never with `--resume`, never from another command's `--push`.

### Validation (offline: `status`, `push` before any request)

Errors (exit 2, nothing sent):

- not valid TOML; a top-level key other than `roles`; no `[roles]`; a role's
  value that is not an array of non-empty strings;
- a role that is not in the base (jired does not create roles from a file: the
  message says `jired role create NAME`);
- a role that has members in the base is **missing** from the file — the
  message says to write `NAME = []`;
- a member whose type is not `user` or `group`, or that has no name after the
  colon.

Online, for each *added* member (exit 2, nothing sent): the user exists
(`Permissions::find_user`), the group exists (`Permissions::find_group`) —
the two lookups M9's push already uses, unchanged. A lookup
that *errors* rather than answering "none" is unknown, not "no": send it as
written and add a warning — M9's rule.

Warnings (never blocking): a role that had members would have none.

### The commands

```
jired roles
jired role create NAME [--description T] [-n]
jired role edit ROLE [--name N] [--description T] [-n]
jired role delete ROLE [--swap ROLE] [-n]
```

ROLE is a role's name, matched ignoring case, or its numeric id. `delete`
confirms like `filter delete` (`delete role QA (id 10300)?`). Each write reads
back: a role that is not there after a create, or still there after a delete,
is exit 10.

JSON: `roles` `{"roles": [ROLE]}`; `role-create`, `role-update`, `role-delete`
`{"dry_run", "done", "role": ROLE|null, "requests": [CALL]}` (`role-update`
also `"changes": [{"field","from","to"}]`); ROLE = `{"id", "name",
"description": string|null}`.

### Not in scope

Default members of a role; creating a role by adding a key to the file;
`jired diff` and `jired reset` for this file (to discard edits: delete the file
and `jired pull`); naming the file on `jired pull`; the project settings
module's one-call listing of every role with its members (a later speed-up —
the public routes are used here).

### What could not be verified from here

Reading was seen on a live Data Center 10.7.4 (2026-12-02): a user member comes
back as `{"type": "atlassian-user-role-actor", "name": "<username>",
"displayName", "id", "avatarUrl"}` — the username, with no user key — and a
group as `"atlassian-group-role-actor"` with `name` = the group. **Writing was
not sent.** That `addActorUsers` takes the username in `{"user": […]}` and
`deleteActor` in `?user=` is Atlassian's reference, not a recording. Step 7 of
the push — the re-read — is what catches it being wrong: keep that step honest.

## Tasks

### M12.0 Commit this plan

**Done** — committed with the rest of the administration plan. Start at
M12.1.

### M12.1 Share what M9 and M12 both need

Commit: `refactor: the holder-set file and its merge are shared, not the scheme's own`

No behaviour changes; M9's tests pass untouched. Three moves:

1. `src/doc/holders.rs` (new, registered in `src/doc/mod.rs`): move out of
   `doc/permissions.rs` and make `pub(crate)` — `quote`, `bare_or_quoted`,
   `one_line`, `normalise`, `split_holder` (keep a `pub use` of `split_holder`
   in `doc::permissions` so its callers are unchanged), and two new helpers
   built from code that is there already:

   ```rust
   /// A TOML table of `key = [strings]` as key → set, each string normalised.
   pub(crate) fn parse_sets(table: &dyn toml_edit::TableLike, file: &str)
       -> Result<BTreeMap<String, BTreeSet<String>>>;
   /// One entry, rendered: `KEY = []`, or one holder per line.
   pub(crate) fn render_entry(out: &mut String, key: &str, holders: &BTreeSet<String>,
       label: &dyn Fn(&str) -> Option<String>);
   ```

2. `src/sync/holders.rs` (new, registered in `src/sync/mod.rs`): the set
   arithmetic of `sync/permissions.rs`, on plain maps —

   ```rust
   pub type Sets = BTreeMap<String, BTreeSet<String>>;
   /// Pairs `to` has that `from` lacks, and the reverse; both sorted.
   pub fn diff(from: &Sets, to: &Sets) -> (Vec<(String, String)>, Vec<(String, String)>);
   /// `(working − (base − remote)) ∪ (remote − base)`; keys are the remote's
   /// plus any that end up holding something.
   pub fn merge(base: &Sets, remote: &Sets, working: &Sets) -> Sets;
   ```

   `sync::permissions::diff` and `merge` become thin callers. Move their unit
   tests for the arithmetic along with it.

3. `SchemePush` in `src/sync/push.rs` is renamed `FilePush` (it is about to
   describe two files), with its doc comment generalised. Mechanical:
   `grep -rn SchemePush src tests`.

### M12.2 API: read roles and their members

Commit: `feat(api): project roles and who holds them`

**Routes** (`routes.rs`, a new `// ---- Project roles` block; all in the WADL —
checked):

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `ALL_ROLES` | `getProjectRoles` | GET | `role` | — |
| `PROJECT_ROLE_MEMBERS` | `getProjectRole` | GET | `project/{projectIdOrKey}/role/{id}` | — |

(`PROJECT_ROLE_MEMBERS`, not `PROJECT_ROLE`: one letter from the existing
`PROJECT_ROLES` is a typo waiting.) `PROJECT_ROLES` (`project/{projectIdOrKey}/role`) exists and shares the id
`getProjectRoles` with `ALL_ROLES`: fine, the contract keys on method and path.
`ALL`, the id list, the `ALL.len()` assertion.

**Model** (`model.rs`): `ProjectRole { id, name }` exists — give it
`pub description: Option<String>` (set it to `None` where `roles_from_json`
builds one from a URL).

```rust
pub struct RoleMembers {
    pub role: ProjectRole,
    pub members: Vec<RoleMember>,
    /// The payload as the server sent it: what the snapshot keeps.
    pub raw: serde_json::Value,
}
pub struct RoleMember {
    pub kind: RoleMemberKind,          // User | Group
    /// What the file spells them by: username or account id; group name.
    pub name: String,
    /// Cloud's group id, when the payload carries it.
    pub group_id: Option<String>,
    pub label: Option<String>,         // a user's display name, for the comment
}
impl RoleMember { pub fn spelling(&self) -> String } // "user:jane", "group:dc-ops"
```

**`src/api/roles.rs`** (new; register in `mod.rs`):

- `role_list_from_json(&Value) -> Vec<ProjectRole>` — `GET role`: an array of
  `{id, name, description}`; `id` through `filter::id_of` (a number or a
  string).
- `role_members_from_json(&Value) -> Option<RoleMembers>` — one role with
  `actors[]`. An actor's `type` decides: `atlassian-user-role-actor` → `User`,
  name = `actorUser.accountId` when present (Cloud), else `name`; label =
  `displayName`. `atlassian-group-role-actor` → `Group`, name =
  `actorGroup.name`, else `name`; `group_id` = `actorGroup.groupId`. Any other
  type is skipped. Members sorted by spelling.

**Trait** — a new part `Roles`, in the `JiraApi` bound (both places) and the
`pub use`:

```rust
/// Project roles: the instance's list, and who holds each in a project.
#[async_trait]
pub trait Roles: Send + Sync {
    async fn roles(&self) -> Result<Vec<ProjectRole>>;
    /// One role's members in one project.
    async fn role_members(&self, project: &str, role_id: &str) -> Result<RoleMembers>;
}
```

REST: `self.get(&routes::ALL_ROLES, &[], &[])`; `self.get(&routes::PROJECT_ROLE_MEMBERS,
&[("projectIdOrKey", project), ("id", role_id)], &[])`, an unparseable answer
turned into a `JiredError::generic` with the response as a detail.

**Fixture** — one file, `project-roles.json`, an array of role payloads in the
server's shape; `roles()` reads `id`, `name`, `description` out of it,
`role_members` finds the one with that id. Missing file → the 403 error
`scheme_refused` builds. `Permissions::project_roles` keeps reading
`roles.json`; the new fixture directory must contain a `roles.json` that agrees
with it.

`tests/fixtures/project-roles/datacenter/` (not the shared directories):
`project-roles.json` with four roles — `Administrators` (10002: group
`jira-administrators`, user `ilya` "Ilya A"), `Developers` (10001: group
`dc-ops`, user `jane` "Jane D"), `Service Desk Team` (10003, no actors),
`Users` (10000, no actors) — ids as JSON numbers, actors as the 10.7.4 shape
above; `roles.json` naming the same four (the shape of
`tests/fixtures/permission-scheme/datacenter/roles.json`: name → a URL ending
in the id); `groups.json` and `permission-users.json` copied from that same
directory, so the two lookups answer. `…/cloud/`:
the same with `actorUser: {"accountId": …}` and `actorGroup: {"name",
"displayName", "groupId"}`.

**Tests** (unit): both deployments' payloads parse to the expected spellings; a
numeric and a string id both parse; an unknown actor type is skipped; the list
parses with descriptions.

### M12.3 API: change roles and their members

Commit: `feat(api): create, rename and delete a role; add and remove a member`

Routes (all in the WADL — checked): `CREATE_ROLE` — `createProjectRole`, POST,
`role`; `UPDATE_ROLE` — `partialUpdateProjectRole`, POST, `role/{id}`;
`DELETE_ROLE` — `deleteProjectRole`, DELETE, `role/{id}`, query `swap`;
`ADD_ROLE_ACTORS` — `addActorUsers`, POST,
`project/{projectIdOrKey}/role/{id}`; `DELETE_ROLE_ACTOR` — `deleteActor`,
DELETE, the same path, query `user`, `group`. Cloud (`cloud.rs`):
`DELETE_ROLE_ACTOR` with query `user`, `group`, `groupId`.

`src/api/roles.rs`, planned `filter::Call`s:

- `create_role(d, name, description)` → `{"name", "description"}` (description
  left out when `None`);
- `update_role(d, id, name, description)` → only the members that are `Some`;
- `delete_role(d, id, swap: Option<&str>)`;
- `add_member(d, project, role_id, &RoleMember)` and
  `remove_member(d, project, role_id, &RoleMember)` — per the table under *The
  file*.

Trait: `create_role`, `update_role`, `delete_role`, `add_role_member`,
`remove_role_member`, each `-> Result<()>`; REST `self.send(&call)`.

Fixture: `record`, `applies`, then rewrite `project-roles.json` (and
`roles.json`, kept in step). Adding appends an actor in the server's shape,
with `displayName` from `permission-users.json` for a user (`stored_holder_users`);
adding one that is there
changes nothing; a user or group the fixture does not have is `bad_request`.
Removing one that is not there is a 404 usage error. `delete_role` with a
`swap` moves nothing (members are per project); it just removes the role.

Tests: each call's method, path and body on both deployments; a Cloud group
with an id goes out as `groupId`, without one as `group`.

### M12.4 `jired roles` and `jired role create|edit|delete`

Commit: `feat(role): list, create, rename and delete roles`

`src/cli/cmd/role.rs`, on `filter.rs`'s pattern and M11's shared `Session`.
`Command::Roles(_)` (added to `prints_its_answer`) and
`Command::Role(RoleCmd)`, each with its arm in `dispatch`.

- `roles`: id, name, description, sorted by name. Emits `roles`.
- `create`: a name that exists (ignoring case) is exit 2. One call; read back
  through `roles()`.
- `edit`: at least one of `--name`, `--description` (an `ArgGroup`, so clap
  refuses the command with its own usage error, exit 2); values
  equal to the current ones are dropped; nothing left → `nothing to change`,
  exit 0.
- `delete`: confirm; `--swap` names the role that takes over this one's place
  in permission schemes and elsewhere, resolved first, sent as its id.

Schemas `roles.json`, `role-create.json`, `role-update.json`,
`role-delete.json`; `SCHEMAS`; `READ_ONLY` gains `jired roles`; the test's
`WRITES` gains `("role", "creates, renames or deletes a project role on the
server")`.

Tests (e2e, a helper `with_project_roles(ws)`): `roles_lists_every_role`;
`role_create_makes_the_role` (body `{"name":"QA"}`); `role_create_refuses_a_
name_that_exists`; `role_edit_sends_only_what_changed`; `role_delete_asks_
first` (exit 7, then `--yes`, the DELETE path ends in the id);
`role_delete_with_swap_sends_the_other_roles_id`; `an_account_that_may_not_
read_roles_is_exit_3`; the documents validate.

### M12.5 The file format

Commit: `feat(doc): admin/roles.toml`

`src/doc/roles.rs` (register in `doc/mod.rs`; `doc` may not name `api`, `cli`
or `sync`):

```rust
pub const FILE_NAME: &str = "admin/roles.toml";   // the name M9's constant has
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RolesDoc { pub roles: BTreeMap<String, BTreeSet<String>> }
#[derive(Debug, Clone, Default)]
pub struct Notes { pub project: String, pub member_labels: BTreeMap<String, String> }
impl RolesDoc {
    pub fn parse(text: &str) -> Result<Self>;
    pub fn render(&self, notes: &Notes) -> String;
    pub fn memberships(&self) -> BTreeSet<(String, String)>;
}
/// Whether an argument names this file: it ends in the components `admin`, `roles.toml`.
pub fn names_file(arg: &str) -> bool;
```

Built on `doc::holders` (M12.1). Every failure is
`JiredError::usage(format!("{FILE_NAME}: …"))` with `.with_detail("file", FILE_NAME)` and
the hint `fix the file, or delete it and run "jired pull" to write it again`.
The header comment is the fixed text in the example with the project key
substituted.

Tests: the example renders byte for byte from the equivalent doc and notes;
`parse(render(d)) == d` including a role name with a space, a quote and
non-ASCII; rendering twice is identical; each structural error names what is
wrong; the mention form normalises; `names_file` accepts `admin/roles.toml`,
`./admin/roles.toml`, `/ws/admin/roles.toml` and refuses `roles.toml`,
`DC-77`, `admin/roles.toml.bak`.

### M12.6 Setting, snapshots, and pull

Commit: `feat(pull): a project pull writes its role members`

**Setting.** `admin.sync` in `src/config/keys.rs`: a `KeyDef` beside
`ignored_custom_fields`'s and in `LIST_KEYS` like it, env `JIRED_ADMIN_SYNC`
(comma-separated there, as every list key is), doc "Which administration files
a whole-project pull writes under admin/: `roles`. A list; empty by default;
edit it with `jired config add`/`remove`." Unlike that key it has a closed
vocabulary, and two things are needed for it to be enforced:

- its kind is `Kind::Shaped { check: admin_files, expected: "expected one or
  more of: roles" }`, where `fn admin_files(value: &str) -> Option<String>`
  splits on commas, trims and lower-cases each element, answers `None` if any
  is not in `const ADMIN_FILES: &[&str] = &["roles"]`, and otherwise the
  elements joined with `,` (an empty value is `Some("")`);
- `edit_list` in `src/cli/cmd/config.rs` — which `jired config add` and
  `remove` run, and which today checks nothing — passes the one value through
  `keys::canonicalize(&a.key, &value)?` before using it. For
  `ignored_custom_fields` (`Kind::Text`) that changes nothing.

Then `grep -rn ignored_custom_fields` and mirror every other place a list key
is listed (docs, generated docs, pinned-text tests). There is no default to
add in `src/config/mod.rs`: absent is empty.

**State** (`src/store/state.rs`, beside the scheme accessors):
`project_roles(&self, project, side: SchemeSide) -> Result<Option<Value>>` and
`set_project_roles(&self, project, side, raw: Option<&Value>)`.

**`src/sync/roles.rs`** (new; `sync` may not name `cli` or `style`):

```rust
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct MemberChange { pub role: String, pub member: String }
pub fn to_doc(roles: &[RoleMembers], project: &str) -> (RolesDoc, Notes);
pub fn enabled(ctx: &mut Context) -> Result<bool>;          // admin.sync has "roles"
pub fn refresh(engine: &Engine, client: &dyn JiraApi, project: &str) -> Result<SchemeFetch>;
pub fn pull(ctx: &mut Context, engine: &Engine, strategy: Strategy, dry_run: bool,
            fetched: Option<&SchemeFetch>, warnings: &mut Vec<String>) -> Result<Option<RolesPull>>;
#[derive(Debug, Clone, Serialize)]
pub struct RolesPull {
    pub file: String,
    pub outcome: &'static str,       // "created" | "updated" | "unchanged" | "unsynced"
    #[serde(skip_serializing_if = "Vec::is_empty")] pub added: Vec<MemberChange>,
    #[serde(skip_serializing_if = "Vec::is_empty")] pub removed: Vec<MemberChange>,
    pub local_edits: usize,
}
```

`refresh`: `client.project_roles(project)` for the ids, then
`client.role_members` for each, `crate::api::CONCURRENCY` at once; build the array sorted by
name; store it as the remote snapshot; `unchanged` when the stored value was
already equal. Any error → `unavailable` with the message, `tracing::debug!`,
nothing stored. `SchemeFetch` is reused as it is.

`pull`: M9's `pull`, with `RolesDoc`, the table under *Pull* in M9 (base usable
whenever present), `std::fs::create_dir_all` for `admin/` before
`write_atomic`, and the warnings reworded for this file.

**Wiring**, each beside the scheme's line:

- `fetch.rs`: `FetchReport.project_roles: Option<SchemeFetch>`; called when the
  scope is the whole project and `roles::enabled`.
- `pull.rs`: `PullReport.project_roles: Option<RolesPull>`; after the scheme,
  same position rules (after the abort check, before the dry-run return, only
  when `only.is_none()`; an `Err` becomes a warning).
- `render/pull.rs`: `  new       admin/roles.toml`, `  updated   admin/roles.toml`
  with `+ <role padded to 18>  <member>` / `-` lines beneath.
- `schemas/pull.json`, `schemas/fetch.json`: the `project_roles` property.

**Tests** (e2e), each the twin of an M9 test. The harness builds a fixed
environment for every command (`Ws::std_cmd`), so a helper cannot leave an
environment variable set: `roles_ws()` is `Ws::of(Deployment::DataCenter)`,
`with_project_roles(&ws)`, `ws.init()`, then `jired config add admin.sync
roles` — the setting lives in the workspace's config file, as a user's would.
Commands expected to fail go through `journaled_code`, not `journaled`:

1. `a_project_pull_writes_the_role_members` — byte for byte the example.
2. `roles_are_not_pulled_unless_asked_for` — no setting: no file, no
   `project_roles` in either report.
3. `an_account_that_may_not_read_roles_pulls_without_them`.
4. `re_pulling_unchanged_roles_does_not_rewrite_the_file`.
5. `a_member_added_on_the_server_merges_into_an_edited_file`.
6. `a_member_removed_on_the_server_leaves_the_file_too`.
7. `a_named_pull_leaves_the_roles_alone`.
8. `a_dry_run_pull_writes_no_roles_file` — and no `admin/` folder.
9. `strategy_theirs_discards_the_roles_local_edits`.
10. `a_roles_file_with_no_synced_copy_is_left_alone`.
11. `the_roles_are_written_on_cloud_too` — account id, display name comment.
12. `doctor_and_clean_leave_the_admin_folder_alone` — run both after test 1;
    the file is still there and neither reports it.
13. The `pull` and `fetch` documents of test 1 validate.

Unit tests: `to_doc` (an empty role is listed; a user's label is noted); the
state accessors round-trip; `admin_files` accepts `roles` and `Roles`,
refuses `screens` and `roles,nope`; e2e `config_add_refuses_an_admin_file_
jired_does_not_know` (`config add admin.sync screens` is exit 2 — M14.6 turns
this test's example into another unknown word when `screens` becomes legal).

### M12.7 Status

Commit: `feat(status): the role file's local edits`

`sync/roles.rs`: `validate(working, base) -> Problems` (the offline rules) and
`local(ctx, engine) -> Result<Option<RolesStatus>>` with `RolesStatus { file,
state: "dirty" | "unsynced" | "invalid", added, removed, problems }`, exactly
as `permissions::local`. `StatusReport` and `WorkspaceState` gain
`project_roles`; `is_clean()` requires it to be `None`; it never goes into
`dirty`. `render/status.rs`: an `admin/roles.toml has local edits:` block.
`cmd/pull.rs`: the `theirs` pre-check names this file as it names the scheme.
`schemas/status.json` and wherever a `WorkspaceState` is embedded.

Tests: one unit test per validation rule; e2e
`status_lists_the_roles_local_edits`, `status_names_a_role_that_does_not_exist`.

### M12.8 Push

Commit: `feat(push): send role members added and removed, validated first`

- `PushOptions` gains `pub roles: FilePush` (default `Skip`).
  `PushArgs::options()` partitions the arguments three ways —
  `doc::permissions::names_file`, `doc::roles::names_file`, issues — and sets
  both options by the rule under *Scope of a push*: nothing named and not
  `--resume` → both `Include`; only files named → each named file `Only`, the
  other `Skip`; files and issues → each named file `Include`, the other
  `Skip`; only issues → both `Skip`.
- `retry_stale` sets `roles: FilePush::Skip` explicitly, as it does `scheme`.
- `PushReport.project_roles: Option<IssueResult>` with `key` = the file;
  `all_results()` yields issues, then the scheme, then the roles; `summary`
  counts it as one result.
- `run`: the early return is taken when *either* option is `Only`; inside it,
  and again at the end, each of the two is pushed when it is not `Skip`.
- `sync::roles::push(ctx, engine, client, args, warnings) ->
  Result<Option<IssueResult>>`: M9's `push`, with M9's rules — every refusal
  is `Ok(Some(IssueResult::failed(FILE_NAME, &err)))`, never an `Err`; ops carry
  the planned `Call` as `request`; grants-first becomes additions-first; after
  sending, re-read every role, verify, write `merge(base, after, working)`, set
  base and remote to `after`.
- A role's id comes from the remote snapshot by name; a role in the file that
  the live listing no longer has is a validation error naming it.
- `cmd/push.rs` **and** `src/cli/render/push.rs` (`render_with`, which has
  the same condition for printing `nothing to push`): "nothing planned" also
  requires `project_roles.is_none()`;
  the question names what it covers — `…, the permission scheme and the role
  members?`. `render/push.rs`: `role members updated` / `role members not
  updated`. `schemas/push.json`: `project_roles`, the shape of a result.

Tests (e2e, Data Center; `journaled`, or `journaled_code` where an exit code
other than 0 is expected), twins of M9.6's. Where a test needs the scheme
*and* the roles (10–12), apply `with_permission_scheme` first and
`with_project_roles` **last**: both copy a `roles.json`, and the four-role one
must be the one that stays. `faults.json` and `ignored.json` are keyed by
method, a space, and the full recorded path with its query — copy the key
from a journal line:

1. `push_dry_run_shows_the_member_calls_and_sends_nothing`.
2. `push_adds_then_removes_and_leaves_the_roles_clean` — the POST comes first;
   its path ends in the role's id and its body is `{"user":["ilya"]}`; the
   DELETE carries `?user=jane`.
3. `a_group_member_goes_out_as_a_group` — `{"group":["qa"]}`.
4. `a_user_that_does_not_exist_is_refused_before_anything_is_sent` — exit 2.
5. `a_role_the_project_does_not_have_is_refused` — exit 2, the message names
   `jired role create`.
6. `a_deleted_role_line_is_not_read_as_remove_everyone` — exit 2.
7. `roles_the_server_changed_are_refused_as_stale` — exit 5; then `--force`.
8. `a_member_the_server_accepts_and_ignores_is_exit_10` — `ignored.json`.
9. `a_failed_add_skips_the_rest_and_keeps_them_in_the_file` — `faults.json`.
10. `naming_the_roles_file_pushes_only_the_roles` — with a dirty issue and a
    dirty scheme: neither is sent.
11. `naming_both_files_pushes_both_and_no_issue`.
12. `naming_the_scheme_leaves_the_roles_alone`, and the reverse.
13. `another_commands_push_never_sends_the_roles`.
14. `a_cloud_group_member_carries_its_id`.
15. The `push` documents of tests 1 and 2 validate.

### M12.9 Documentation, the check, the release when asked

Commit: `docs: roles`

`README.md` (a `### Roles` section: the commands, the file, `admin.sync`, who
can use it — changing members needs *Administer Projects*; creating a role
needs Jira administration), `docs/plan/commands.md` (the commands; `pull`,
`push`, `status`, `fetch` gain the field), `docs/plan/architecture.md` (the two
`workspace` keys; a line in each data flow), `docs/plan/sync-algorithm.md` (one
sentence: roles merge as grants do), `init_agents.rs` (a row for
`admin/roles.toml`; a short section; pinned-text tests), this file's Status,
the rows in `instance-admin.md` §6 and `docs/plan/README.md`.

Then `make ci`, and by hand against the fixtures: `init`, `config add
admin.sync roles`, `pull`, edit the file, `status`, `push -n`, `push`,
`status`.

Release when the user asks: a **minor** bump.

## Traps, collected

- **The shared fixtures must not gain `project-roles.json`**, and nothing is
  pulled without `admin.sync`: every existing test stays as it is.
- **`FilePush` defaults to `Skip`, and `retry_stale` must force it** for both
  files.
- **The roles never go into `results`, `dirty` or `conflicts`.**
- **A roles problem never fails a pull** and never returns `Err` from a push.
- **`doc` cannot name `api`**: the wire-to-file conversion lives in
  `sync::roles::to_doc`.
- **A username on the wire, not a user key** — the opposite of a grant. Do not
  "fix" one to match the other.
- **`roles.json` and `project-roles.json` must agree** in the fixture
  directory, and the fixture's writes keep them so.
- **No real names.**
