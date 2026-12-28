# M11 — Users and groups, as commands (size: M)

**Goal:** `jired user …` and `jired group …` show, create, change and remove
users and groups on the server, on both deployments, each write with a dry run
that prints the exact calls and a read-back that proves it landed.

Depends on: nothing in M10 but its findings. Everything here is the public REST
API, which a personal access token reaches without WebSudo
([PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md#answers-so-far), P-01).

## Status

**Done — released in 0.44.0** (M11.1–M11.7, 2026-12-02). Not yet run against a live Jira:
the three bodies M11.2 names as unverified are still Atlassian's reference.

## How to use this document

Work the tasks M11.1 → M11.8 in order. Each task is **one commit** that builds
and passes `cargo test`, `cargo fmt --check` and `cargo clippy --all-targets`
on its own. Nothing is pushed and no version is bumped until the user asks for
a release; M11.8 says what the release holds.

If something here contradicts the code you find, the code wins for *how the
repository works* (names, helpers, test harness) and this document wins for
*what the feature does*. Do not redesign the commands or the JSON; if a
decision below cannot be implemented as written, stop and say which one and
why.

Read before writing anything:

| File | Why |
|---|---|
| `CLAUDE.md` | "everything a change touches", house style for comments |
| `src/cli/cmd/filter.rs` | **the pattern for every command here**: `Session`/`connect`, the `-n` plan, `confirm`, `out.say` then `out.emit`, `say_calls` |
| `src/api/filter.rs` | the pattern for the API side: payload parsers and planned `Call`s shared by the REST and fixture clients |
| `src/api/permissions.rs` | `groups_from_json`: reuse it, do not write a second parser. (`user_from_json` there answers a `HolderUser` for grants and stays as it is; the directory's own, fuller parser is `directory::user_from_json`, below) |
| `src/api/client.rs` | the `JiraApi` trait and its parts; `Permissions` is the newest |
| `src/api/datacenter/routes.rs` | the `route!` table, `ALL`, `every_route_is_in_the_table` |
| `src/api/cloud.rs` | where a Cloud route that differs from Data Center's lives |
| `src/api/fixture.rs` (`impl Permissions`, `record`, `applies`, `stored_groups`) | how the fixture "server" reads, records and applies writes |
| `src/cli/mod.rs` (`Command`, the `match` in `dispatch`, `prints_its_answer`) | where a command is registered |
| `src/cli/cmd/schema.rs` (`SCHEMAS`), `tests/schema_contract.rs` | every `out.emit` name needs a schema |
| `src/cli/cmd/init_agents.rs` (`READ_ONLY`, `every_command_is_either_granted_or_a_known_writer`) | every command is on one list or the other |
| `tests/e2e.rs` (`Ws`, `journaled` for a command that must succeed, `journaled_code` for one expected to exit non-zero, `validate_against` for schemas, `with_permission_scheme`, and `a_filter_can_be_saved_run_edited_shared_and_deleted` with the filter tests around it) | the end-to-end harness |

## The design (decided — do not reopen)

### The commands

```
jired user show USER
jired user find TEXT [--limit N]
jired user create --email E --name "Display Name" [--username U] [--group G]… [--notify] [-n]
jired user edit USER [--name N] [--email E] [--username U] [-n]
jired user deactivate USER [-n]
jired user activate USER [-n]
jired user remove USER [-n]

jired groups [TEXT]
jired group show GROUP [--limit N]
jired group create NAME [-n]
jired group delete GROUP [--swap GROUP] [-n]
jired group add GROUP USERS… [-n]
jired group remove GROUP USERS… [-n]
```

`jired users` is untouched: it stays the offline list of people the workspace
mentions.

### Naming a user and a group

- **USER** is what the deployment names a person by — a username on Data
  Center, an account id on Cloud — or the mention form `jired users` prints,
  `@[Jane D](jane)`. Parse with `crate::value::parse_user`, which accepts both.
  It is never an email address or a display name: `jired user find` is how one
  gets from those to the id. A USER the server does not have is exit 2,
  `no user `jane`` with the hint `jired user find jane`.
- **GROUP** is the group's name, matched exactly ignoring case
  (`Permissions::find_group` already does this). A group the server does not
  have is exit 2, `no group named `qa``, hint `jired groups qa`.

### What each deployment can do

| Command | Data Center | Cloud |
|---|---|---|
| `user show`, `user find` | yes | yes |
| `user create` | creates the account: `--username` required | sends an invitation: `--username` refused (exit 2), product access `jira-software` |
| `user edit`, `user deactivate`, `user activate` | yes | **exit 10**: `Jira Cloud accounts are changed through Atlassian's organization API, which jired does not use`, hint `change the account at admin.atlassian.com` |
| `user remove` | deletes the user | removes the user from the site; the Atlassian account stays |
| every `group` command | yes, by name | yes, by group id (looked up from the name) |

The Cloud refusals are decided before any request and shown by `-n` too.

### Safety rules (every write)

1. `-n/--dry-run` prints each call (`METHOD path`, then the body) and sends
   nothing, through `say_calls` — which M11.3 moves out of `filter.rs` into
   `src/cli/cmd/session.rs`, `pub(crate)`, so there is one copy.
2. **Yourself.** `user deactivate`, `user remove`, and `group remove` naming
   the signed-in account are refused, exit 2: `that is the account jired is
   signed in as`, hint `do it in Jira, as another administrator`. Compare with
   `client.myself()`'s id, ignoring case. `group delete` of a group the
   signed-in account is a member of (`client.user(me)`'s `groups`, ignoring
   case) is refused the same way unless `--swap` is given: `you are a member
   of `qa`: deleting it may take away your own access`, hint `--swap GROUP
   moves its members first`.
3. **Confirmation** before `user remove`, `user deactivate` and `group delete`,
   exactly as `filter delete` does it: `confirm(&question, s.ctx.yes,
   s.ctx.resolver.interactive())`. The question names what is affected:
   `remove user jane (Jane D)?`, `deactivate user jane (Jane D)?`,
   `delete group qa (14 members)?`. Declined → `cancelled — nothing was
   changed`, the document with `done: false`, exit 0.
4. **Read back.** After a write that succeeded, read the object again and
   compare. A create whose user or group is not there, an edit whose field is
   not what was sent, a member that is not in (or still in) the group, is
   `JiredError::unsupported_server` (exit 10) naming what the server holds
   instead. `remove`/`delete` read back and expect absence.
5. A password is never an argument. Data Center creates the user without one;
   `--notify` asks Jira to send its own "set your password" mail. `jired user
   password` does not exist.

### The JSON documents

Ten `out.emit` names, each with a schema file. Shapes:

```
user          {"user": USER}
user-search   {"query": "…", "users": [USER]}
user-create   {"dry_run", "done", "user": USER|null, "requests": [CALL]}
user-update   {"dry_run", "done", "action": "edit"|"activate"|"deactivate",
               "user": USER, "changes": [{"field","from","to"}], "requests": [CALL]}
user-delete   {"dry_run", "done", "user": USER, "requests": [CALL]}
groups        {"query": "…"|null, "groups": [GROUP]}
group         {"group": GROUP, "members": [USER], "total": N}
group-create  {"dry_run", "done", "group": GROUP|null, "requests": [CALL]}
group-update  {"dry_run", "done", "action": "add"|"remove", "group": GROUP,
               "users": [USER], "skipped": [{"user": USER, "reason": "…"}], "requests": [CALL]}
group-delete  {"dry_run", "done", "group": GROUP, "members": N, "swap": GROUP|null, "requests": [CALL]}

USER   {"id", "key": string|null, "display_name", "email": string|null,
        "active": bool, "mention", "groups": [string], "application_roles": [string]}
GROUP  {"name", "id": string|null}
CALL   {"method", "path", "body"}        — `api::filter::Call` serialised
```

`done` is false on a dry run and when a confirmation was declined. `groups` and
`application_roles` are filled only by `user show`; elsewhere they are `[]`.
`mention` is `@[display_name](id)`, built the way `src/cli/cmd/users.rs` builds
its own (`format!("@[{display_name}]({id})")`).

### Not in scope

Passwords; application access as its own command (Data Center's
`user/application` routes); anonymizing; renaming a group (no route exists);
Cloud's organization API; bulk input from a file; a declarative `groups.toml`.

## Tasks

### M11.0 Commit this plan

**Done** — committed with the rest of the administration plan. Start at
M11.1.

### M11.1 API: read users and groups

Commit: `feat(api): users and groups, read`

**Routes** — `src/api/datacenter/routes.rs`, a new block
`// ---- The directory: users and groups` after the permission schemes block:

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `GROUP_MEMBERS` | `getUsersFromGroup` | GET | `group/member` | `groupname`, `includeInactiveUsers`, `startAt`, `maxResults` |

`GET_USER`, `FIND_USERS` and `FIND_GROUPS` already exist: reuse them. `GET_USER`
gains `"expand"` in its query list, and `("getUser", "expand")` goes into
`UNDECLARED_BUT_HONOURED` in `tests/dc_spec_contract.rs` with the reason — the
WADL does not declare it, and a live 10.7.4 honours
`expand=groups,applicationRoles` (seen 2026-12-02). **That list keys on the
method id, and `MYSELF` has the id `getUser` too** and comes first in `ALL`:
`every_allowed_exception_is_still_an_exception` would pick `MYSELF`, which has
no `expand`, and fail. In that test, change the lookup from `.find(|r| r.id ==
*id)` to `.find(|r| r.id == *id && r.query.contains(param))` and its panic
message to `{id} is allowlisted for `{param}` but no route of that id lists
it` (the last assertion of the loop then says nothing new: remove it).

Add `GROUP_MEMBERS` to `ALL`, to the id list in `every_route_is_in_the_table`,
and bump the `ALL.len()` assertion by one.

**Cloud** — `src/api/cloud.rs`, for what differs:

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `GROUP_MEMBERS` | `getUsersFromGroup` | GET | `group/member` | `groupname`, `groupId`, `includeInactiveUsers`, `startAt`, `maxResults` |

(`cloud::GET_USER` exists; give it `"expand"`, which Cloud declares.)

**Model** — `src/api/model.rs`, after the permission types, with the derives
their neighbours have:

```rust
/// One user as the directory holds them.
pub struct DirectoryUser {
    /// What the deployment names a person by: a username, or an account id.
    pub id: String,
    /// Data Center's user key (`JIRAUSER10101`); Cloud has none.
    pub key: Option<String>,
    pub display_name: String,
    pub email: Option<String>,
    pub active: bool,
    pub groups: Vec<String>,            // filled by `user()` only
    pub application_roles: Vec<String>, // filled by `user()` only
}
pub struct GroupPage { pub members: Vec<DirectoryUser>, pub total: usize }
```

`GroupRef` (`name`, `id`) already exists: it is the GROUP of the documents.

**`src/api/directory.rs`** (new; register in `src/api/mod.rs`):

- `pub const USER_EXPAND: &str = "groups,applicationRoles";`
- `user_from_json(&Value) -> Option<DirectoryUser>` — `id` = `name`, else
  `accountId`; `key`; `displayName` (fall back to the id); `emailAddress`;
  `active` (default `true` when absent); `groups` = `groups.items[].name`;
  `application_roles` = `applicationRoles.items[].name`. `None` when there is
  neither `name` nor `accountId`.
- `users_from_json(&Value) -> Vec<DirectoryUser>` — a bare array, or an object
  with `values` (the group-member page).
- `group_page_from_json(&Value) -> GroupPage` — `values[]` through
  `user_from_json`; `total`, falling back to the number of values.

The shapes, as a live 10.7.4 sent them (values invented):

```json
// GET user?username=jane&expand=groups,applicationRoles
{"self":"…","key":"JIRAUSER10101","name":"jane","emailAddress":"jane@corp.example",
 "avatarUrls":{},"displayName":"Jane D","active":true,"deleted":false,
 "timeZone":"Europe/Berlin","locale":"en_US",
 "groups":{"size":2,"items":[{"name":"dc-ops","self":"…"}]},
 "applicationRoles":{"size":1,"items":[{"key":"jira-software","name":"Jira Software"}]},
 "lastLoginTime":"…","expand":"groups,applicationRoles"}
// GET group/member?groupname=dc-ops
{"self":"…","maxResults":50,"startAt":0,"total":1,"isLast":true,"values":[ /* users, no groups */ ]}
// GET groups/picker?query=dc
{"header":"…","total":3,"groups":[{"name":"dc-ops","html":"…","labels":[]}]}
```

**Trait** — `src/api/client.rs`, a new part, added to the `JiraApi` bound in
*both* places (the trait and the blanket `impl`) and to the `pub use` in
`src/api/mod.rs`:

```rust
/// The user directory: people and groups, as an administrator sees them.
#[async_trait]
pub trait Directory: Send + Sync {
    /// One user with their groups, or `None` when there is no such user.
    async fn user(&self, id: &str) -> Result<Option<DirectoryUser>>;
    /// Users whose name, username or email matches, at most `limit`.
    async fn find_users(&self, text: &str, limit: usize) -> Result<Vec<DirectoryUser>>;
    /// Groups whose name contains `text`; every group when it is empty.
    async fn groups(&self, text: &str) -> Result<Vec<GroupRef>>;
    /// One page of a group's members, inactive ones included.
    async fn group_members(&self, group: &GroupRef, start: usize, limit: usize) -> Result<GroupPage>;
}
```

**REST** — `src/api/rest.rs`, `impl Directory for Rest` after `Permissions`:

- `user`: Data Center `routes::GET_USER` with `username` and
  `expand=USER_EXPAND`; Cloud `cloud::GET_USER` with `accountId` and
  `expand=groups,applicationRoles`. A 404 (`e.details["status"] == 404`, as
  `find_user` checks it) is `Ok(None)`.
- `find_users`: Data Center `routes::FIND_USERS` with `username=<text>`,
  `maxResults`, `includeInactive=true`; Cloud `cloud::FIND_USERS` with
  `query=<text>`, `maxResults`. Look at how `search_users` builds the same call
  and share what can be shared.
- `groups`: `routes::FIND_GROUPS` with `query` and `maxResults=1000`, through
  `permissions::groups_from_json`.
- `group_members`: Data Center `groupname=<name>`; Cloud `groupId=<id>` when the
  `GroupRef` has one, else `groupname`. Both: `includeInactiveUsers=true`,
  `startAt`, `maxResults`.

**Fixture** — `src/api/fixture.rs`, `impl Directory for FixtureClient`, read
with `read_json(&self.dir, "directory.json")` on every call. One file, in a
shape of the fixture's own (the parsers are tested against server shapes in
their unit tests):

```json
{
  "users": [
    {"id": "ilya", "key": "JIRAUSER10100", "display_name": "Ilya A", "email": "ilya@corp.example", "active": true},
    {"id": "jane", "key": "JIRAUSER10101", "display_name": "Jane D", "email": "jane@corp.example", "active": true},
    {"id": "omar", "key": "JIRAUSER10102", "display_name": "Omar K", "email": "omar@corp.example", "active": false}
  ],
  "groups": [
    {"name": "dc-ops", "id": null, "members": ["jane", "ilya"]},
    {"name": "jira-administrators", "id": null, "members": ["ilya"]},
    {"name": "qa", "id": null, "members": []}
  ]
}
```

A missing file is `Err(JiredError::auth("this account may not browse users and
groups").with_detail("status", 403))` from every method.

**`Permissions::find_group` must see these groups too**, or every group
command answers "no such group": the fixture's `find_group` reads
`groups.json` through `stored_groups()`. Change `stored_groups()` to answer
from `directory.json`'s `groups` (`name` and `id`) when that file exists, and
from `groups.json` as today when it does not. Nothing else about M9's fixture
changes. A user's `groups` are
computed from the groups' `members`. `find_users` matches `text` against id,
display name and email, ignoring case.

The **shared** fixture directories get no `directory.json` — every existing
test keeps seeing the 403. Put the files in
`tests/fixtures/directory/datacenter/` and `…/cloud/`. The Cloud one uses
account ids already present in `tests/fixtures/cloud/issues.json` as `id`,
`null` keys, and group ids like `"276f955c-63d7-42c8-9520-92d01dca0625"`.
`ilya` must match `myself.json` of the same deployment: the "yourself" rule is
tested against it.

**Tests** (unit, in `src/api/directory.rs`): the Data Center user payload above
parses with its groups; a Cloud user (`accountId`, no `key`) does; a user
without `active` is active; the member page parses with its total; a bare array
parses.

Done when: `cargo test` passes, including `tests/dc_spec_contract.rs`.

### M11.2 API: write users and groups

Commit: `feat(api): users and groups, write`

**Routes** (Data Center; all in the WADL — checked):

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `CREATE_USER` | `createUser` | POST | `user` | — |
| `UPDATE_USER` | `updateUser` | PUT | `user` | `username`, `key` |
| `REMOVE_USER` | `removeUser` | DELETE | `user` | `username`, `key` |
| `CREATE_GROUP` | `createGroup` | POST | `group` | — |
| `REMOVE_GROUP` | `removeGroup` | DELETE | `group` | `groupname`, `swapGroup` |
| `ADD_USER_TO_GROUP` | `addUserToGroup` | POST | `group/user` | `groupname` |
| `REMOVE_USER_FROM_GROUP` | `removeUserFromGroup` | DELETE | `group/user` | `groupname`, `username` |

`ALL`, the id list and the `ALL.len()` assertion follow (seven more).

**Cloud** (`src/api/cloud.rs`), where the query differs:

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `REMOVE_USER` | `removeUser` | DELETE | `user` | `accountId` |
| `REMOVE_GROUP` | `removeGroup` | DELETE | `group` | `groupname`, `groupId`, `swapGroup`, `swapGroupId` |
| `ADD_USER_TO_GROUP` | `addUserToGroup` | POST | `group/user` | `groupname`, `groupId` |
| `REMOVE_USER_FROM_GROUP` | `removeUserFromGroup` | DELETE | `group/user` | `groupname`, `groupId`, `accountId` |

**Model:**

```rust
pub struct NewUser {
    pub username: Option<String>, // Data Center only
    pub display_name: String,
    pub email: String,
    pub notify: bool,
}
#[derive(Default)]
pub struct UserUpdate {
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub active: Option<bool>,
}
```

**`src/api/directory.rs`** — planned calls, each returning
`crate::api::filter::Call` (build the struct directly, as
`permissions::add_grant` does):

| Function | Data Center | Cloud |
|---|---|---|
| `create_user(d, &NewUser)` | `POST user` `{"name", "displayName", "emailAddress", "notification": notify}` | `POST user` `{"emailAddress", "products": ["jira-software"]}` |
| `update_user(d, id, &UserUpdate)` | `PUT user?username=<id>` with only the members that are `Some`: `name`, `displayName`, `emailAddress`, `active` | not called |
| `remove_user(d, id)` | `DELETE user?username=<id>` | `DELETE user?accountId=<id>` |
| `create_group(d, name)` | `POST group` `{"name"}` | the same |
| `remove_group(d, &GroupRef, swap: Option<&GroupRef>)` | `DELETE group?groupname=…[&swapGroup=…]` | `DELETE group?groupId=…[&swapGroupId=…]`, falling back to the names when an id is missing |
| `add_member(d, &GroupRef, user_id)` | `POST group/user?groupname=…` `{"name": user_id}` | `POST group/user?groupId=…` `{"accountId": user_id}` |
| `remove_member(d, &GroupRef, user_id)` | `DELETE group/user?groupname=…&username=…` | `DELETE group/user?groupId=…&accountId=…` |

**Trait** (`Directory` gains):

```rust
async fn create_user(&self, user: &NewUser) -> Result<()>;
async fn update_user(&self, id: &str, update: &UserUpdate) -> Result<()>;
async fn remove_user(&self, id: &str) -> Result<()>;
async fn create_group(&self, name: &str) -> Result<()>;
async fn remove_group(&self, group: &GroupRef, swap: Option<&GroupRef>) -> Result<()>;
async fn add_group_member(&self, group: &GroupRef, user_id: &str) -> Result<()>;
async fn remove_group_member(&self, group: &GroupRef, user_id: &str) -> Result<()>;
```

REST: `self.send(&directory::…(self.deployment, …)).await?; Ok(())`.

Fixture, the way `add_permission_grant` does it: `self.record(method, &path,
body)?` first, return `Ok(())` if `!self.applies(method, &path)`, then change
`directory.json` on disk (add a `save_directory` beside `save_scheme`):

- `create_user`: a username or (Cloud) email that exists →
  `bad_request("A user with that username already exists.")`. Otherwise append,
  `active: true`; Data Center key `JIRAUSER<next_id>`; Cloud id = a new
  account id made from `next_id`, display name = the email's local part.
- `update_user`: unknown → 404 usage error with `with_detail("status", 404)`.
  A rename also rewrites the user's id inside every group's `members`.
- `remove_user`: unknown → 404. Removes the user and every membership.
- `create_group`: exists (ignoring case) → `bad_request("Group already
  exists.")`.
- `remove_group`: unknown → 404. With a swap, the removed group's members are
  added to the swap group.
- `add_group_member`: unknown group or user → `bad_request`; already a member →
  `bad_request("Cannot add user. User is already a member of <group>")`, which
  is what Jira says.
- `remove_group_member`: not a member → `bad_request`.

**Tests** (unit): each call's method, path and body on both deployments (see
`cloud_paths_are_unchanged` in `rest.rs` for the style); an update with one
field sends one member; a group name with a space is escaped in the query.

Three of these bodies come from Atlassian's reference rather than a recording
(`createUser`'s members, `updateUser`'s `active`, `addUserToGroup`'s `name`).
The command's read-back (safety rule 4) is what catches any of them being
wrong on a real server: keep it honest.

### M11.3 `jired user show` and `jired user find`

Commit: `feat(user): show a user, and find one on the server`

`src/cli/cmd/user.rs` (new; register in `src/cli/cmd/mod.rs`):

```rust
#[derive(Subcommand, Debug, Clone)]
pub enum UserCmd { Show(ShowArgs), Find(FindArgs), /* M11.4 adds the writers */ }
pub fn run(g: &GlobalArgs, cmd: &UserCmd, out: Out) -> Result<ExitCode>
```

Register in `src/cli/mod.rs`: `/// Look up and administer users` `#[command(subcommand)] User(cmd::user::UserCmd)`, alphabetically; a `match` arm in `dispatch`.
Move `Session`, `connect` and `say_calls` out of `filter.rs` into a small
shared module, `src/cli/cmd/session.rs` (`pub(crate)`; not to be confused with
`src/store/session.rs`, the credential store), and make `filter.rs` use it:
five command files will need them, and one copy is the rule.

- `show`: `client.user(id)`; `None` → the exit 2 above. Text:

  ```
  jane  Jane D  jane@corp.example
    key       JIRAUSER10101
    status    active
    mention   @[Jane D](jane)
    groups    dc-ops, jira-users
    access    Jira Software
  ```

  The `key` line is left out on Cloud; `status` is `active` or `inactive`.
  Emits `user`.
- `find`: `client.find_users(text, limit)` (`--limit`, default 20). One line
  each: id, display name, email, and `inactive` when it is. No match: `no user
  matches `…`` through `out.say` (which is silent under `--json`), an empty
  list in the document, exit 0. Emits `user-search`.

A server that refuses (403: the account may not browse users) is the error as
it came, exit 3.

`prints_its_answer` in `src/cli/mod.rs`: these two print their answer, the
writers do not. That function matches on `Command`; add a case that looks
inside `UserCmd` (see how `Command::InitAgents(a) => a.print` does it).

`schemas/user.json`, `schemas/user-search.json`; add both to `SCHEMAS` in
`src/cli/cmd/schema.rs`, in alphabetical order. Copy `filter.json` for the
skeleton (`$schema`, `$id`, `title`, `description`, `required`, `properties`,
`$defs`).

`init_agents.rs`: `jired user show` and `jired user find` are read-only —
`READ_ONLY` entries are argv prefixes, so check how a sub-command is listed
there (`jired filter show` is the precedent) and add the two with a `why`.
`user` as a whole goes into the test's `WRITES` list in M11.4.

**Tests** (`tests/e2e.rs`; add `fn with_directory(ws: &Ws)` copying
`tests/fixtures/directory/<deployment>/*` into `ws.fixtures`, beside
`with_permission_scheme`):

1. `user_show_prints_a_user_with_their_groups` — Data Center; the document has
   `groups == ["dc-ops"]` for `jane` and the mention.
2. `user_show_reads_a_mention` — `user show '@[Jane D](jane)'` is the same
   document.
3. `user_show_of_nobody_is_exit_2_and_says_how_to_look`.
4. `user_find_matches_name_and_email` — `find corp.example` lists all three,
   `omar` marked inactive.
5. `an_account_that_may_not_browse_users_is_exit_3` — no `with_directory`.
6. `user_show_on_cloud_has_no_key`.
7. Both documents validate against their schemas (see
   `every_json_output_validates_against_its_published_schema`).

### M11.4 `jired user create`, `edit`, `deactivate`, `activate`, `remove`

Commit: `feat(user): create, edit, deactivate and remove users`

Args, each with `#[arg(long, short = 'n')] dry_run: bool` as in `filter.rs`:

- `CreateArgs`: `--email` (required), `--name`, `--username`,
  `--group` (repeatable), `--notify`. `--name` and `--username` are optional
  to clap, because which is needed depends on the deployment (step 3).
- `EditArgs`: `USER`, `--name`, `--email`, `--username`; at least one of the
  three (an `ArgGroup`, as `ShareArgs` has), else clap's own usage error.
- `OneUserArgs { user, dry_run }` for `deactivate`, `activate`, `remove`.

Each command, in this order:

1. `connect`. Decide the Cloud refusals (table above) before any request.
2. Resolve USER with `client.user(id)` (not for `create`). Apply the
   "yourself" rule.
3. Validate, exit 2 with nothing sent:
   - `create` on Data Center without `--username` or without `--name`: `a
     Data Center user needs --username and --name`; on Cloud with either:
     `Jira Cloud accounts name themselves: --username and --name are not
     used` (an invitation carries an e-mail address and nothing else).
   - `create`: `client.user(username)` already exists (Data Center) → `user
     `jane` already exists`. Each `--group` must exist (`find_group`).
   - `edit`: a value equal to the current one is dropped from the update; if
     nothing is left, `nothing to change`, exit 0, `done: false`, no request.
   - `activate` on an active user, `deactivate` on an inactive one: the same
     "nothing to change".
4. Plan the calls with `directory::…` — for `create`, the create and then one
   `add_member` per `--group`. In a dry run the Cloud `add_member` calls show
   `{accountId}` for the id not yet known, as `filter::NEW` does for a filter.
5. `-n`: `say_calls`, emit, return.
6. Confirm where rule 3 says so.
7. Send in order. A failure stops; the error is returned with
   `with_detail("sent", <how many calls succeeded>)`.
8. Read back (`client.user`) and compare what was sent: display name, email,
   username, `active`, each group. Cloud's invitation is read back by
   `find_users(email, 5)`: the invited account's id is not known before that.
9. `out.say` one line (`created user jane (Jane D)`, `jane: display name
   Jane D → Jane Doe`, `deactivated jane (Jane D)`, `removed user jane
   (Jane D)`), then emit.

A user in a read-only external directory cannot be changed, and Jira says so
in its own words: pass the server's message through and add the hint `this
account may live in an external directory (LDAP, Crowd), which Jira cannot
change`, when the status is 400 or 403 and the command was `edit`,
`deactivate`, `activate` or `remove`.

`schemas/user-create.json`, `user-update.json`, `user-delete.json`; `SCHEMAS`.
`init_agents.rs`: `("user", "creates, changes, deactivates or removes a user
on the server")` in the test's `WRITES`.

**Tests** (`tests/e2e.rs`; `journaled` for a command that succeeds,
`journaled_code(ws, args, code)` for one expected to fail — `journaled` asserts
success):

1. `user_create_dry_run_shows_the_calls_and_sends_nothing` — two calls for
   `--group qa`; empty journal; the user is not in `directory.json`.
2. `user_create_makes_the_user_and_adds_the_groups` — the POST body is
   `{"name":"nina","displayName":"Nina P","emailAddress":"nina@corp.example","notification":false}`;
   then `POST group/user?groupname=qa` `{"name":"nina"}`; `user show nina`
   lists `qa`.
3. `user_create_refuses_a_username_that_exists` — exit 2, empty journal.
4. `user_create_refuses_a_group_that_does_not_exist` — exit 2, empty journal.
5. `user_create_on_cloud_sends_an_invitation` — body
   `{"emailAddress":…,"products":["jira-software"]}`; `--username` is exit 2,
   and so is `--name`.
6. `user_edit_sends_only_what_changed` — `--name "Jane Doe" --email
   jane@corp.example` sends `{"displayName":"Jane Doe"}` alone.
7. `user_edit_with_nothing_to_change_sends_nothing`.
8. `user_deactivate_asks_first` — exit 7 without `--yes` off a terminal; with
   it, `PUT user?username=jane` `{"active":false}`; `user show` says inactive.
9. `user_activate_of_an_active_user_is_a_no_op`.
10. `jired_will_not_deactivate_or_remove_its_own_account` — `ilya`, exit 2,
    empty journal, both commands.
11. `user_remove_deletes_the_user_and_their_memberships`.
12. `a_change_the_server_accepts_and_ignores_is_exit_10` — `ignored.json` with
    the PUT's path; exit 10; the message names the field.
13. `user_edit_on_cloud_is_exit_10_before_any_request`.
14. Every document of tests 1, 2, 6, 8, 11 validates against its schema.

### M11.5 `jired groups` and `jired group show`

Commit: `feat(group): list groups and their members`

`src/cli/cmd/group.rs` (new). `Command::Groups(GroupsArgs)` — `/// List
groups` — and `Command::Group(GroupCmd)` — `/// Work with groups: show,
create, delete, add and remove members`.

- `groups [TEXT]`: `client.groups(text)`, one name per line, sorted ignoring
  case. Emits `groups`. Add `Command::Groups(_)` to `prints_its_answer`, and
  `group show` beside `user show` in the case that looks inside the
  sub-command.
- `group show GROUP [--limit N]` (default 50): `find_group`, then
  `group_members(&group, 0, limit)`. Text: the name, `N members`, then one
  line per member as `user find` prints them; when `total` is more than was
  shown, a last line `… and N more (--limit)`. Emits `group`.

`schemas/groups.json`, `schemas/group.json`; `SCHEMAS`; `READ_ONLY` gains
`jired groups` and `jired group show`.

**Tests:** `groups_lists_every_group_sorted`; `groups_filters_by_text`;
`group_show_lists_members_inactive_ones_marked`;
`group_show_says_how_many_more_there_are` (`--limit 1`);
`group_show_of_no_such_group_is_exit_2`; Cloud: `group_show_asks_by_group_id`
(journal is for writes only — assert on the document's `group.id` instead);
both documents validate.

### M11.6 `jired group create`, `delete`, `add`, `remove`

Commit: `feat(group): create and delete groups, add and remove members`

- `create NAME`: exists → exit 2 `group `qa` already exists`. One call. Read
  back with `find_group`.
- `delete GROUP [--swap GROUP]`: both resolved first; `--swap` naming the same
  group is exit 2. The member count for the question comes from
  `group_members(&g, 0, 1).total`. Deleting a group the signed-in account is in
  is refused under the "yourself" rule (safety rule 2) unless `--swap` is
  given. Read back: `find_group` is `None`.
- `add GROUP USERS…` / `remove GROUP USERS…`: every USER resolved with
  `client.user` first — one that does not exist is exit 2 with nothing sent.
  Read the group's members (all pages, 50 at a time) and plan only what is
  needed: a user already in the group (for `add`) or not in it (for `remove`)
  is listed under `skipped` with the reason `already a member` / `not a
  member` and gets no call. Nothing left to do → exit 0, `done: false`.
  `remove` applies the "yourself" rule. Send one call per user; the first
  failure stops and reports how many were sent. Read back by listing the
  members again.

`schemas/group-create.json`, `group-update.json`, `group-delete.json`;
`SCHEMAS`; `WRITES` gains `("group", "creates or deletes a group, and adds or
removes its members, on the server")`.

**Tests:**

1. `group_create_makes_the_group` — `POST group` `{"name":"release-team"}`.
2. `group_create_refuses_a_name_that_exists`.
3. `group_delete_asks_and_names_the_member_count` — exit 7 without `--yes`;
   `-n` prints `DELETE …/group?groupname=qa`.
4. `group_delete_with_swap_moves_the_members` — the query carries
   `swapGroup`; afterwards the swap group has them.
5. `group_add_skips_who_is_already_in` — `add dc-ops jane omar`: one call, for
   `omar`; `skipped` names `jane`.
6. `group_add_refuses_a_user_that_does_not_exist_before_anything_is_sent`.
7. `group_remove_takes_a_member_out`.
8. `jired_will_not_take_its_own_account_out_of_a_group`.
9. `a_cloud_group_is_addressed_by_its_id` — `add`: the path has
   `groupId=…` and the body `{"accountId":…}`.
10. `a_failed_add_says_how_many_were_sent` — `faults.json` on the second POST.
    Both POSTs have the same journal key (`POST …/group/user?groupname=dc-ops`
    — the key is method, a space, and the full path with its query), so the
    fault needs `"after": 1` to let the first through.
11. `jired_will_not_delete_a_group_its_own_account_is_in` —
    `jira-administrators`: exit 2, empty journal; with `--swap dc-ops --yes`
    it goes through.
12. The documents of tests 1, 3, 5 validate (`validate_against`).

### M11.7 Documentation

Commit: `docs: users and groups`

- `README.md`: a `### Users and groups` section under *Commands* (after
  *Permission scheme*): the commands, what Cloud cannot do and why, the safety
  rules in user's words, who can use it (browsing needs *Browse users and
  groups*; changing needs Jira administration; on Cloud groups need a site
  admin and an invitation an organization admin). Add it to the Contents list
  and add rows to the command table.
- `docs/specs/SPEC-0001-commands.md`: a section per command line in that document's voice
  — the routes, the JSON, the exit codes. `### jired filter delete` is the
  model for a destructive one.
- `src/cli/cmd/init_agents.rs`: the generated docs gain the read-only commands
  in their table, and one sentence: creating, changing or removing a user or a
  group is an administrator's decision — show the `-n` plan and ask before
  running it without `-n`. Update the tests in that file and in `tests/e2e.rs`
  that pin the generated text.
- `docs/plans/PLAN-0019-instance-administration.md` §6 and `docs/plans/README.md`: M11 → **built,
  not released**.
- This file's **Status** → **built, not released** (it becomes *done* with
  the release commit, when the user asks for one).

### M11.8 Check the whole, then release when asked

Run `make ci`. Then by hand, against the fixtures, in a scratch directory:
`init`, `user find`, `user show`, `user create -n`, `user create`, `group add`,
`group show`, `user deactivate`, `user remove`, `group delete`. Read the
terminal output as an administrator would and fix what reads badly, in the
commit it belongs to.

The release is the user's call. When asked: a **minor** bump (new commands),
`release: 0.N.0` on top, per `CLAUDE.md`.

Against a live Jira, only when the user says which instance may be written to
(Phase E of [SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md) is the same list): create a
probe user, edit, deactivate, activate, add to a probe group, remove, delete
both. Record what the three unverified bodies of M11.2 actually needed.

## Traps, collected

- **The shared fixtures must not gain `directory.json`.** Existing tests must
  keep seeing the 403.
- **`getUser` is two routes** (`myself` and `user`): the contract test's
  allowlist for `expand` keys on the id.
- **A username is not a user key and neither is an email.** Data Center calls
  take `username`; the key is only shown.
- **Cloud is refused before a request**, so that `-n` shows the refusal.
- **Every user is resolved before the first write** of a command that names
  several.
- **`done: false` is not an error.** A declined confirmation and a no-op are
  exit 0.
- **One copy of `Session`/`connect` and of `say_calls`.**
- **No real names.** `jira.corp.example`, `corp.example` addresses, and the
  people already in the fixtures.
