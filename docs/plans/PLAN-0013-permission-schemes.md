# M13 — Permission schemes, the rest (size: S)

**Goal:** M9 edits the grants of the scheme a project already has. This adds
the scheme as an object: `jired permission-schemes` lists them, and `jired
permission-scheme show|create|edit|assign|delete` makes one (empty or as a
copy), renames it, gives it to a project and removes it.

Depends on: M9 (0.42.0) for everything it reuses; M11 for the shared
`Session`, `connect` and `say_calls` of `src/cli/cmd/session.rs` (M11.3). No part of M10's code, and nothing in M12.

## Status

**Done — released in 0.44.0** (M13.1–M13.6, 2026-12-02). Not yet run against a live Jira:
the three bodies under *What could not be verified from here* are still
Atlassian's reference.

## How to use this document

Work the tasks M13.1 → M13.6 in order. Each task is **one commit** that builds
and passes `cargo test`, `cargo fmt --check` and `cargo clippy --all-targets`
on its own. Nothing is pushed and no version is bumped until the user asks.

If something here contradicts the code you find, the code wins for *how the
repository works* and this document wins for *what the feature does*. If a
decision below cannot be implemented as written, stop and say which one and
why.

Read first: `CLAUDE.md`; [PLAN-0009-permission-scheme.md](PLAN-0009-permission-scheme.md)
(the sections *Pull* and *Push*); `src/api/permissions.rs`;
`impl Permissions for Rest` in `src/api/rest.rs` and `impl Permissions for
FixtureClient` in `src/api/fixture.rs`; `src/sync/permissions.rs` (`to_doc`,
`pull`, `local`, `usable_base`); `src/cli/cmd/filter.rs` (the whole file: its
`delete` is the pattern for every writer here).

## The design (decided — do not reopen)

### The commands

```
jired permission-schemes
jired permission-scheme show [SCHEME]
jired permission-scheme create NAME [--description T] [--copy-of SCHEME] [-n]
jired permission-scheme edit SCHEME [--name N] [--description T] [-n]
jired permission-scheme assign SCHEME [--project KEY] [-n]
jired permission-scheme delete SCHEME [-n]
```

**`--project` is jired's global flag** (`GlobalArgs.project`, which also
reads `JIRED_PROJECT` and the workspace's `workspace.project`): `assign`
declares **no argument of its own** — a second `project` would collide with
it, the trap `src/cli/cmd/list.rs` documents on `--for-project`. So:

- the **target project** of `assign`, and the project `permission-schemes`
  and `show` mark or default to, is the resolved `workspace.project`, exactly
  as every other command obtains it;
- the **workspace's own project** is what its config file says —
  `ctx.local_config()?` then the `workspace.project` key — whatever the flag
  or the environment say;
- "the workspace's own project" in the rules below means the two are equal,
  ignoring case. `jired permission-scheme assign Support --project INFRA` run
  in a workspace of `DC` targets another project.

**SCHEME** is a scheme's name, matched whole and ignoring case, or its numeric
id. It is resolved against the list (`permission_schemes()`), so every command
that takes one starts with that read. No match is exit 2 with the names that
contain the text as a hint (at most five). An argument that is all digits is
tried as an id first, then as a name.

| Command | Reads | Sends | Checks afterwards |
|---|---|---|---|
| `permission-schemes` | the list; the project's scheme (to mark it; a refusal just leaves no mark) | — | — |
| `show` | the list, then the scheme with its grants. No argument: the project's scheme | — | — |
| `create` | the list (the name must be free); with `--copy-of`, the source with its grants | `POST permissionscheme` | the scheme is in the list; with `--copy-of`, its grants equal the source's |
| `edit` | the list; the scheme with its grants | `PUT permissionscheme/{id}` | name and description are as sent; **the grants are the same set as before** |
| `assign` | the list; the project's current scheme | `PUT project/{key}/permissionscheme` | the project's scheme has the new id |
| `delete` | the list; the project's scheme | `DELETE permissionscheme/{id}` | the scheme is not in the list |

A check that fails is `JiredError::unsupported_server` (exit 10) naming what
was sent and what was read back — a 2xx is not taken on trust, as everywhere
in jired. `-n`/`--dry-run` does every read, prints the planned call through
`say_calls`, and sends nothing.

### The bodies

- **create**: `{"name": N, "description": T}`; `description` left out when not
  given. With `--copy-of`, also `"permissions"`: one `{"holder": {…},
  "permission": KEY}` per grant of the source, where the holder is copied out
  of the source's raw payload keeping **only** `type`, `parameter` and `value`
  (the members a create accepts; the rest — `projectRole`, `group`, `user`,
  `field`, `expand` — are the server's decoration). The grant's own `id` is not
  sent. Grants are sorted by `(permission, type, parameter)` so the body is
  deterministic.
- **edit**: `{"name": N, "description": T}` — **always both**, the current
  value for the one that was not given (the name is required by the server).
  **Never a `permissions` member.** On both deployments a `PUT` that carries
  `permissions` *replaces every grant of the scheme with that list*: an empty
  or partial list there strips a scheme that other projects live under. The
  check afterwards compares the grants for this reason, and a unit test pins
  that the body has exactly two members.
- **assign**: `{"id": <number>}` — a JSON number, not a string (Cloud's schema
  says `int64`). An id that does not parse as a number is a bug: `expect` it
  after resolving, since ids come from the server.
- **delete**: no body.

### Refusals before any request is sent (exit 2 unless said)

- `create`: a scheme of that name exists (ignoring case).
- `edit`: neither `--name` nor `--description` (an `ArgGroup`, so clap says
  it); every given value equals the current one → `nothing to change`, exit 0,
  no request. A new name another scheme has.
- `assign`: no project resolved → exit 7, from
  `ctx.resolver.require("workspace.project")` itself (`permission-schemes`
  and `show` use `get_quiet` and carry on without one). The project already
  has that scheme → `DC already uses "X"`, exit 0, no request. The workspace's own project, and `permission-scheme.toml` has
  local edits or is unsynced (`sync::permissions::local(…)` is `Some`) → exit
  5: *"permission-scheme.toml has edits for the scheme being replaced: push
  them, or discard them with `jired pull --strategy theirs`, first"*.
- `delete`: the scheme is the one this workspace's project uses → *"DC uses
  this scheme: assign another first"*.

A scheme other projects use cannot be told from here (no route lists a
scheme's projects on either deployment); the server refuses to delete one, and
its message is passed on as it comes.

### Confirmation

`assign` and `delete` ask, with `filter delete`'s `confirm(&question,
ctx.yes, ctx.resolver.interactive())` — so a non-interactive run without
`--yes` is exit 7:

- `use permission scheme "Support" (id 10400) for DC instead of "Default
  software scheme"? Who may do what in DC changes at once.`
- `delete permission scheme "Support" (id 10400)?`

`create` and `edit` do not ask: nothing depends on a new scheme, and a name is
put back with the same command.

### After `assign`: the workspace's file

Only when the project is the workspace's own, `permissions.sync` is on, and
the call was really sent. The scheme read back for the check is the new
remote, so no further request is needed:

1. store it as the remote **and** the base snapshot (`set_permission_scheme`,
   both `SchemeSide`s);
2. write `permission-scheme.toml` from it — `to_doc(&scheme, &catalog,
   project)` then `render`, with `write_atomic`, exactly as `pull` writes a
   `created` file. The catalog is one more read (`permission_catalog()`); if
   it is refused, skip steps 1 and 2 and add the warning *"run `jired pull` to
   write the new scheme's file"*.

The refusal above (local edits → exit 5) is what makes overwriting safe: by
the time the file is rewritten it held nothing the base did not.

When the target is another project there is no file and nothing is written.

The document's `file` member says which happened: `"written"` — the file was
rewritten; `"left"` — the workspace's own project, but not rewritten
(`--dry-run`, `permissions.sync` off, or the catalog refused); `"none"` —
another project, or no workspace file to speak of.

### Output

Text, one scheme per line for the list — id right-aligned, name, and `*` in
front of the one this project uses, with a legend line beneath when one is
marked (`* used by DC`). `show` prints the name and id, the description if
any, then one line per grant, `PERMISSION  holder` in the file's spelling
(`PermissionHolder::spelling()`), sorted. Writers print one line: `created
permission scheme "QA" (id 10401)`, `renamed …`, `DC now uses …`, `deleted …`,
or the planned call under `--dry-run`.

JSON:

| Name | Document |
|---|---|
| `permission-schemes` | `{"schemes": [SCHEME], "project": KEY\|null, "current": ID\|null}` |
| `permission-scheme` | `{"scheme": SCHEME, "grants": [{"permission", "holder"}]}` |
| `permission-scheme-create` | `{"dry_run", "done", "scheme": SCHEME\|null, "copied_grants": N, "requests": [CALL]}` |
| `permission-scheme-update` | `{"dry_run", "done", "scheme": SCHEME, "changes": [{"field", "from", "to"}], "requests": [CALL]}` |
| `permission-scheme-assign` | `{"dry_run", "done", "project": KEY, "from": SCHEME\|null, "to": SCHEME, "file": "written"\|"left"\|"none", "requests": [CALL]}` |
| `permission-scheme-delete` | `{"dry_run", "done", "scheme": SCHEME, "requests": [CALL]}` |

SCHEME = `{"id": string, "name": string, "description": string|null}`. CALL =
`{"method", "path", "body"}`, as `filter` and M11 emit it. `scheme` in the
create document is `null` under `--dry-run` (it has no id yet).

### Cloud

The same six paths under `/rest/api/3` (checked against the OpenAPI document:
`getAllPermissionSchemes`, `createPermissionScheme`, `getPermissionScheme`,
`updatePermissionScheme`, `deletePermissionScheme`, `assignPermissionScheme`),
the same bodies. A team-managed project has no permission scheme to assign;
the server says so and its message is passed on.

### Not in scope

Listing the projects that use a scheme; scheme attributes
(`setSchemeAttribute`); creating a scheme from a `permission-scheme.toml` file
(make one with `--copy-of`, assign it, then edit and push the file);
notification schemes and issue security schemes — read-only in the Data Center
REST API, a later milestone if wanted.

### What could not be verified from here

Reading the list and one scheme with its grants was seen on a live Data Center
10.7.4 (2026-12-02). Sent by nobody yet, and so Atlassian's reference rather
than a recording:

- that a `POST` with `permissions` creates the scheme *with* those grants on
  Data Center (the reference says it may be created "with a defined permission
  set, or without"). The check after `create --copy-of` is what catches it;
- that a `PUT` without `permissions` leaves the grants alone. The check after
  `edit` is what catches it;
- the status and wording a server gives for deleting a scheme in use.

The probe's step E-06 ([SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md), Phase E) sends
all three on a throwaway instance. If it has run by the time this is built, its answers are in
[PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md#answers-so-far): read them first and
correct this section. If it has not, build as written — the checks make a
wrong guess loud, not harmful.

## Tasks

### M13.0 Commit this plan

**Done** — committed with the rest of the administration plan. Start at
M13.1.

### M13.1 API: read the list and any one scheme

Commit: `feat(api): every permission scheme, and any one by id`

**Routes** (`src/api/datacenter/routes.rs`, in the `// ---- Permission schemes`
block; all in the WADL — checked):

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `PERMISSION_SCHEMES` | `getPermissionSchemes` | GET | `permissionscheme` | `expand` |
| `PERMISSION_SCHEME` | `getPermissionScheme` | GET | `permissionscheme/{schemeId}` | `expand` |

Add both to `ALL`, to the id list in the test below it, and raise the
`ALL.len()` assertion by two.

**Model** (`src/api/model.rs`, beside `PermissionScheme`):

```rust
/// A scheme as the list names it: without its grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SchemeSummary {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}
```

**`src/api/permissions.rs`**: `scheme_list_from_json(&Value) ->
Vec<SchemeSummary>` — reads the `permissionSchemes` array of the answer (both
deployments wrap the list in that member), `id` through `id_of`, sorted by
name ignoring case, then id.

**Trait** `Permissions` (`src/api/client.rs`) gains:

```rust
/// Every scheme the instance has, without grants: with them the answer is
/// megabytes on an instance of fifty schemes.
async fn permission_schemes(&self) -> Result<Vec<SchemeSummary>>;
/// One scheme by id, with its grants.
async fn permission_scheme_by_id(&self, id: &str) -> Result<PermissionScheme>;
```

REST: the list is `self.get(&routes::PERMISSION_SCHEMES, &[], &[])` — **no
`expand`**; the one scheme is `self.get(&routes::PERMISSION_SCHEME,
&[("schemeId", id)], &[("expand", <the same value permission_scheme sends>)])`
parsed with `scheme_from_json`. Copy the error handling of `permission_scheme`.

**Fixture**: `permissionschemes.json`, an array of full scheme payloads (each
in the shape of `permissionscheme.json`). `permission_schemes()` reads the
summaries out of it; `permission_scheme_by_id` finds the one with that id, a
404 usage error when there is none. Missing file → `scheme_refused`. Add a
private `stored_schemes()` beside `save_scheme` (its writing twin,
`save_schemes`, comes with M13.2, which is the first to call it: an unused
private function fails `clippy -D warnings`).

`tests/fixtures/permission-schemes/<deployment>/` (new; **not** the shared
directories, and not `permission-scheme/`, whose tests must not start seeing a
list): every file of `tests/fixtures/permission-scheme/<deployment>/` copied,
plus `permissionschemes.json` holding three schemes —

| id | name | description | grants |
|---|---|---|---|
| `0` | `Default Permission Scheme` | `The scheme a new project is given.` | two: `BROWSE_PROJECTS` and `CREATE_ISSUES`, each to `{"type": "group", "parameter": "jira-administrators", "group": {"name": "jira-administrators"}}` |
| `10000` | `Default software scheme` | as in `permissionscheme.json` | **byte for byte the content of `permissionscheme.json`** |
| `10400` | `Support` | absent | three: `BROWSE_PROJECTS` to role `10001` (*Developers*), `BROWSE_PROJECTS` to group `qa`, `ADMINISTER_PROJECTS` to role `10002` |

Grant ids are distinct numbers across the three schemes. Cloud's copy carries
a `value` (the group id from Cloud's `groups.json`) beside `parameter` on
group holders.

**Tests** (unit): the list parses, sorted, with a missing description as
`None`; a numeric and a string id; an answer without `permissionSchemes` is an
empty list.

### M13.2 API: create, update, assign, delete

Commit: `feat(api): create, rename, assign and delete a permission scheme`

**Routes** (all in the WADL — checked):

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `CREATE_PERMISSION_SCHEME` | `createPermissionScheme` | POST | `permissionscheme` | `expand` |
| `UPDATE_PERMISSION_SCHEME` | `updatePermissionScheme` | PUT | `permissionscheme/{schemeId}` | `expand` |
| `DELETE_PERMISSION_SCHEME` | `deletePermissionScheme` | DELETE | `permissionscheme/{schemeId}` | — |
| `ASSIGN_PERMISSION_SCHEME` | `assignPermissionScheme` | PUT | `project/{projectKeyOrId}/permissionscheme` | `expand` |

**`src/api/permissions.rs`**, planned `filter::Call`s, each a pure function
with unit tests of its method, path and body on both deployments:

```rust
/// A new scheme; `grants` are the raw `permissions` entries of the scheme it copies.
pub fn create_scheme(d: Deployment, name: &str, description: Option<&str>, grants: &[Value]) -> Call;
/// Name and description, and nothing else: a `permissions` member here would
/// replace every grant the scheme has.
pub fn update_scheme(d: Deployment, id: &str, name: &str, description: Option<&str>) -> Call;
pub fn delete_scheme(d: Deployment, id: &str) -> Call;
pub fn assign_scheme(d: Deployment, project: &str, id: &str) -> Call;
```

`create_scheme` leaves `permissions` out entirely when `grants` is empty, and
otherwise strips each as *The bodies* says. `update_scheme` writes
`"description": ""` when `description` is `None` — a description is cleared by
sending it empty, and leaving it out keeps the old one.

**Trait** `Permissions` gains four methods with the same arguments as the four
functions above minus the deployment, each `-> Result<()>`:
`create_permission_scheme(&self, name, description, grants)`,
`update_permission_scheme(&self, id, name, description)`,
`delete_permission_scheme(&self, id)`, `assign_permission_scheme(&self,
project, id)`. REST builds the call and sends it, exactly as
`add_permission_grant` does: `self.send(&permissions::create_scheme(self.deployment,
…)).await?; Ok(())`. The command builds the same call a second time, itself,
for `--dry-run` and the `requests` member — as `filter.rs` does with
`plan::delete` — so what is shown is what is sent. `create` returns nothing:
the new scheme's id is found by name in the list read afterwards.

**Fixture**, each `record`, then `applies`, then:

- create: a name already there → `bad_request`. Else append `{"id":
  <next_id() as a number>, "name", "description", "permissions": […]}` and
  `save_schemes` (new here: `save_schemes(&[Value])`). Each sent grant is
  stored **as a server would answer it**, not as it was sent: given an `"id"`
  from `next_id()`, and its holder expanded exactly as `add_permission_grant`
  expands one (`"projectRole": {"id", "name"}`, `"group": {"name"}`, `"user":
  {…}`, with the same `bad_request` for one that does not exist). Lift that
  expansion out of `add_permission_grant` into a private function both call.
  Without it a copied role grant reads back as `projectRole:10001` where the
  source says `projectRole:Developers`, and the copy check fails on a correct
  copy.
- update: no such id → 404. Set name and description; **if the body has a
  `permissions` member, replace the grants with it** (the fixture must behave
  as the server does, so a regression that sends one fails the grants check
  in a test rather than passing silently). If the id is the assigned scheme's,
  rewrite `permissionscheme.json` too.
- assign: no such id → 404. Copy that scheme's payload to
  `permissionscheme.json`.
- delete: the assigned scheme's id → `bad_request("the scheme is used by a
  project")`. No such id → 404. Else remove; `save_schemes`.
- `save_scheme` (M9's, used by grant writes) also replaces the entry of the
  same id in `permissionschemes.json` **when that file exists**, so the two
  never disagree.

**Tests** (unit): `update_scheme`'s body has exactly the keys `name` and
`description`; `assign_scheme`'s `id` is a JSON number; a copied grant keeps
`type`, `parameter`, `value` and loses `projectRole`, `group`, `user`, `id`;
`create_scheme` with no grants has no `permissions` member.

### M13.3 `jired permission-schemes` and `permission-scheme show`

Commit: `feat(permission-scheme): list the schemes and show one`

`src/cli/cmd/permission_scheme.rs` (new; register in `src/cli/cmd/mod.rs`, in
the `Command` enum as `PermissionSchemes(…)` and
`PermissionScheme(PermissionSchemeCmd)`, and in `dispatch`). In
`prints_its_answer`: `Command::PermissionSchemes(_)` joins the list, and
`Command::PermissionScheme(c) => matches!(c, PermissionSchemeCmd::Show(_))`
gets an arm of its own, as M11 did for `user show`.

A private `resolve(schemes: &[SchemeSummary], arg: &str) ->
Result<SchemeSummary>` implementing **SCHEME** above; unit-test it: by name in
another case, by id, digits that are a name, no match with hints, no match
without.

The project is the resolved `workspace.project` (see *The commands*; look at
how `sync::permissions::refresh`'s caller obtains the key). `permission-schemes`
with no project resolved still lists, with `project` and `current` null.

Schemas `schemas/permission-schemes.json` and `schemas/permission-scheme.json`,
registered in `SCHEMAS`. `READ_ONLY` in `src/cli/cmd/init_agents.rs` gains
`jired permission-schemes` and `jired permission-scheme show`.

**Tests** (e2e; a helper `with_permission_schemes(ws)` copying the new fixture
directory, and `schemes_ws()` on `scheme_ws()`'s pattern):

1. `permission_schemes_lists_them_and_marks_the_projects` — three lines,
   sorted, the `*` on `Default software scheme`; JSON `current` is `"10000"`.
2. `permission_scheme_show_prints_the_grants_as_the_file_spells_them` — for
   `Support`: `BROWSE_PROJECTS  projectRole:Developers`, `BROWSE_PROJECTS
   group:qa`, `ADMINISTER_PROJECTS  projectRole:Administrators`.
3. `permission_scheme_show_without_an_argument_is_the_projects_scheme`.
4. `a_scheme_is_named_by_id_too`.
5. `an_unknown_scheme_is_exit_2_and_hints_at_near_names` — `supp` hints
   `Support`.
6. `an_account_that_may_not_read_schemes_is_exit_3` — plain `Ws`, no helper.
7. Both documents validate against their schemas.

### M13.4 `create` and `edit`

Commit: `feat(permission-scheme): create one, empty or as a copy, and rename it`

As *The design* says. The grants comparison is its own pure function in the
command file, unit-tested, since no fixture can make a server lose grants:

```rust
/// The `(permission, holder)` pairs `b` lacks that `a` has, and the reverse —
/// both empty when the two schemes grant the same.
fn grants_differ(a: &PermissionScheme, b: &PermissionScheme) -> (Vec<(String, String)>, Vec<(String, String)>)
```

on sets of `(grant.permission, grant.holder.spelling())`. Unit tests: equal
schemes whose grant ids differ → both empty; one grant missing → named in the
first; a `PUT` that wiped the grants → all of them in the first.

Schemas `schemas/permission-scheme-create.json` and
`schemas/permission-scheme-update.json`, registered in `SCHEMAS` — in this
commit, or `every_emitted_document_has_a_published_schema` fails.

**Tests** (e2e, `journaled`):

1. `permission_scheme_create_makes_an_empty_scheme` — one POST, body
   `{"name":"QA"}`; the list then has four.
2. `permission_scheme_create_copies_the_grants` — `--copy-of Support`: the
   body's `permissions` has three entries, none with an `id` or a
   `projectRole`; `copied_grants` is 3; `show QA` lists the same three lines
   as `show Support`.
3. `permission_scheme_create_refuses_a_name_that_exists` — exit 2, empty
   journal (`default permission scheme`, in another case).
4. `permission_scheme_create_dry_run_sends_nothing` — the planned call is in
   `requests`, `done` is false, the list still has three.
5. `permission_scheme_edit_sends_name_and_description_and_no_grants` —
   `--name Helpdesk` on `Support`: the PUT body is exactly
   `{"description":"","name":"Helpdesk"}`; `show Helpdesk` still has three
   grants.
6. `permission_scheme_edit_with_nothing_new_sends_nothing` — exit 0.
7. `permission_scheme_edit_refuses_another_schemes_name` — exit 2.
8. `a_create_the_server_accepts_and_ignores_is_exit_10` — `ignored.json`
   naming the POST (`"POST /rest/api/2/permissionscheme"`; copy the exact key
   from a journal line): the scheme is not in the list afterwards. (A copy
   that arrives *without its grants* cannot be staged — `ignored.json` drops
   whole calls — which is why `grants_differ` has unit tests instead.)
9. The create and update documents validate (`validate_against`).

Tests 3, 7 and 8 expect a non-zero exit: `journaled_code`.

### M13.5 `assign` and `delete`

Commit: `feat(permission-scheme): give a project another scheme, and delete one`

`WRITES` in the `every_command_is_either_granted_or_a_known_writer` test gains
`("permission-scheme", "creates, renames, assigns or deletes a permission
scheme on the server")` (the test keys on a command's first word).

Schemas `schemas/permission-scheme-assign.json` and
`schemas/permission-scheme-delete.json`, registered in `SCHEMAS`.

**Tests** (e2e, `journaled`):

1. `permission_scheme_assign_asks_first` — exit 7 without `--yes`, empty
   journal.
2. `permission_scheme_assign_sends_the_id_as_a_number` — `--yes`; one PUT to
   `…/project/DC/permissionscheme`, body `{"id":10400}`; `permission-schemes`
   then marks `Support`.
3. `permission_scheme_assign_rewrites_the_workspace_file` — after a pull: the
   file is now `Support`'s (its `id` line says `10400`), `jired status` is
   clean, and a following `jired pull` reports the scheme `unchanged`.
4. `permission_scheme_assign_refuses_over_local_edits` — edit the file first:
   exit 5, empty journal, the file untouched.
5. `permission_scheme_assign_to_the_scheme_in_use_does_nothing` — exit 0.
6. `permission_scheme_assign_to_another_project_writes_no_file` — the global
   `--project INFRA` (a project the Data Center fixture has): the PUT path
   names `INFRA`; `file` is `"none"`; `permission-scheme.toml` is untouched.
7. `permission_scheme_assign_dry_run_sends_nothing_and_writes_nothing`.
8. `permission_scheme_delete_asks_first`, then with `--yes`: one DELETE whose
   path ends in `/10400`; the list has two.
9. `permission_scheme_delete_refuses_the_projects_own_scheme` — exit 2, empty
   journal.
10. `a_delete_the_server_refuses_is_passed_on` — `faults.json`.
11. The assign and delete documents validate.

Tests 1, 4, 9, 10 and the first half of 8 expect a non-zero exit:
`journaled_code`.

### M13.6 Documentation, the check, the release when asked

Commit: `docs: permission schemes as objects`

`README.md` (under the permission scheme section: the commands, the warning
that `assign` changes a project's permissions at once, who can use them — Jira
administration), `docs/specs/SPEC-0001-commands.md`, `init_agents.rs` (the two read-only
commands in the generated docs; the writers named as needing a person's
go-ahead; pinned-text tests), `PLAN-0009-permission-scheme.md` (*Not in scope* loses
renaming and assigning, with a pointer here), this file's Status, the rows in
`PLAN-0019-instance-administration.md` §6 and `docs/plans/README.md`.

Then `make ci`, and by hand against the fixtures: list, `show`, `create
--copy-of`, `edit`, `assign`, `status`, `pull`, `delete`.

Release when the user asks: a **minor** bump.

## Traps, collected

- **`PUT` with `permissions` wipes the scheme's grants.** `update_scheme`
  never builds that member; the fixture punishes it; a test pins the body.
- **The list is read without `expand`.** With it, a real instance answered
  2.6 MB for 49 schemes.
- **`assign`'s id is a number**, the only place in jired an id is not sent as
  a string.
- **`tests/fixtures/permission-scheme/` stays as it is**: M9's tests must not
  start seeing a list of schemes.
- **`permissionscheme.json` and `permissionschemes.json` must agree** on the
  assigned scheme, at the start and after every fixture write.
- **`assign` rewrites the file only after the refusal for local edits has
  passed** and only when the call was really sent — never under `--dry-run`.
- **A scheme id of `0` is real** (the default scheme). Nothing may treat `0`
  or an empty-looking id as "none".
- **No real names.** `Default software scheme`, `Support`, `QA`, `DC`, `OPS`.
