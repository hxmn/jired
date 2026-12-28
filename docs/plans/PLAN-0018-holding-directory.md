# M18 — The directory that holds the workspaces (size: M)

**Goal:** the directory that holds one workspace per project — the one `init`
reads its neighbours from and #65 (0.47.0) lends a credential from — becomes a
place to manage the whole instance from: it has its own agent instructions,
five commands run across every workspace in one call, and `doctor` reports what
is only visible across them. Issue #66.

Depends on: nothing beyond 0.47.0. Released as **0.48.0** (minor: a new flag,
a new schema, new fields).

## Status

**Done** (0.48.0). Built as planned, except that `run_each` and `finish` were
split out in M18.3 rather than M18.7, and `root_doc_states` and
`refresh_root_docs` landed in M18.6, their first caller.

## How to use this document

One commit per task (M18.1–M18.8), each building and passing `cargo test`,
`cargo fmt --check` and `cargo clippy --all-targets` on its own; M18.9 is the
release. Each task lists the docs it changes, and they go into its commit
rather than a docs commit at the end. Tick a task's boxes in this file in its
own commit. Reference the ID in the message: `feat(cli): … [M18.3]`.

Read first: `CLAUDE.md`; `src/cli/cmd/session.rs` (whole file);
`neighbours` and `agree` in `src/cli/cmd/init.rs`; `src/json.rs` (`Out`,
`emit`, `report_error`, the parked warnings); `src/cli/cmd/init_agents.rs`
(`run`, `write_block`, `write_permissions`, `doc_states`, `DocState`, and the
tests module); `src/cli/cmd/doctor.rs` (`run`, `Check`, `Status`, `render`,
`finish`, `check_agents`); `src/sync/status.rs` (`StatusReport`,
`WorkspaceStatus`, `is_clean`); the e2e helper `holding` and the five tests
under `// ---- instance commands from the directory that holds the workspaces`
at the end of `tests/e2e.rs`.

No real host, project or person in a fixture, a test, a doc or a commit
message: `jira.corp.example`, `jira.other.example`, `ALPHA`/`BETA`/`GAMMA` as
directory names, `DC`/`INFRA` as project keys (the Data Center fixtures'
`projects.json` holds exactly those two).

## Decisions

These were open in the issue and are settled here; do not reopen them while
building.

1. **The holding directory is found, never stored.** Its workspaces are the
   directories *directly* under it that hold a `.jired/config.toml` file,
   sorted by path, recomputed on every run. No root `.jired/`, no root config.
2. **Fan-out runs in-process, one workspace at a time.** For each workspace the
   command's own `run` function is called with a copy of `GlobalArgs` whose
   `dir` is that workspace. No subprocesses: rebuilding a command line from
   `argv` to hand to a child (`--dir=x` against `--dir x`, global flags before
   and after the subcommand) is where that approach breaks. Each `run` opens
   its own `Context` and takes its own lock, and drops both when it returns.
   A panic in one workspace ends the run. That is what a panic does today.
3. **The JSON of each workspace is captured, not printed.** `json.rs` gets a
   capture slot. While it is set, `Out::emit` stores the document (warnings
   merged, `--fields`/`--json-compact` **not** applied) instead of writing it.
   The outer `workspaces-run` document is the only thing written to stdout, and
   the shaping flags apply to it: `--fields results.exit` works.
4. **Exit code: the highest any workspace gave** (`max` by `as_i32`). Exit
   codes have no severity order, and the highest is a deterministic choice the
   docs can state. Each workspace's own exit code is in `results[].exit`.
5. **`--project` with `--all-workspaces` is exit 2.** Each workspace keeps its
   own project, and a flag (or `JIRED_PROJECT`, which outranks the workspace
   config in the resolver) would point every workspace at one project.
   `JIRED_PROJECT` cannot be refused, since tests and users set it for other
   reasons. For each workspace whose config names another project, a warning
   says the variable overrides it.
6. **Arguments that name issues or a scope conflict with the flag** at the
   parser: the positional issues, `--issues`, `--jql`, `--sprint` and `--board`
   on `fetch`/`pull`, and the connection flags (`--url`, `--token`, `--email`,
   `--auth`, `--deployment`) on `doctor`. All of them are about one project or
   one server. Everything else passes through to every workspace unchanged:
   `--full`, `--slim`, `--updated-since`, `--strategy`, `--force`,
   `--dry-run`, `--no-fetch`, `--regroup`, `--insecure-store`, `--all` on
   `status`, and `--print`, `--no-docs` and `--no-permissions` on
   `init-agents`.
7. **Prompts behave as they do in one workspace.** `doctor`'s
   `apply N repair(s)?` and `pull --force`'s overwrite question are asked once
   per workspace, inside that workspace's section. Scripts pass `--no-input`
   or `-y`, as they do today.
8. **Root docs carry their own markers**, `<!-- BEGIN jired-workspaces v0.48.0 -->`
   … `<!-- END jired-workspaces -->`. A different marker keeps
   `doc_states`/`status`/`doctor` from reading the root block as a stale
   workspace block. **Trap:** the workspace prefix `<!-- BEGIN jired` is also a
   prefix of the root marker, so never point `write_managed_block` or
   `doc_states` at a root file. Use only the root functions there.
9. **`init-agents --all-workspaces` refreshes the workspaces only**, not the
   root. Bare `init-agents` in the holding directory writes the root files.
   `doctor --all-workspaces` refreshes stale root docs as one of its repairs
   (M18.7), so that one call brings everything current.
10. **`init` refreshes the root docs only where they already carry the root
    block.** A root `CLAUDE.md` without it was not written by jired and is left
    alone. The permission files at the root do not depend on the table, so
    `init` does not touch them.
11. **The `local_db` move names `user_config`**, as `lender`'s existing hint
    does, with `keychain` as the alternative. The issue's `keychain` alone
    fails on a headless machine, which is where these directories tend to be.
12. **Fetch age threshold: 7 days**, a constant (`STALE_FETCH_DAYS`), not a
    setting. A workspace that was never fetched is flagged too.

## Acceptance criteria

- [x] `jired init-agents` in a directory holding two fixture workspaces writes
      `CLAUDE.md`, `AGENTS.md`, `.claude/settings.json` and
      `.codex/rules/default.rules` there; the table lists both; `--print` writes
      nothing. (M18.5)
- [x] `jired init --dir NEW …` beside them rewrites the root table, and leaves
      alone a root `CLAUDE.md` that jired did not write. (M18.6)
- [x] `status`, `fetch`, `pull`, `doctor` and `init-agents` take
      `--all-workspaces`. With one workspace failing, the others still run and
      the exit code is the failing one's. `schemas/workspaces-run.json` is
      registered in `cmd::schema::SCHEMAS`. (M18.3, M18.4)
- [x] `--all-workspaces` inside a workspace, or in a directory with none under
      it, is exit 2 with a message saying where it works. (M18.3)
- [x] `doctor --all-workspaces` reports each cross-workspace check, each with
      a fixture. (M18.7)
- [x] The workspace `CLAUDE.md` mentions the root docs and `--all-workspaces`.
      (M18.8)
- [x] `docs/specs/SPEC-0001-commands.md` and `README.md` describe all of it. (each task)
- [x] Released as 0.48.0. (M18.9)

## Tasks

### M18.1 One discovery of the workspaces under a directory

Commit: `refactor(cli): one discovery of the workspaces under a directory [M18.1]`

No behaviour change. `connect_instance` (via `lender` in `session.rs`) and
`init` (via `neighbours` in `init.rs`) each list "the workspaces directly under
this directory" their own way: `lender` keys on `.jired/session.db`,
`neighbours` on a parseable `.jired/config.toml`. Make one function, and have
both stand on it.

New file `src/cli/cmd/holding.rs`, registered as `pub mod holding;` in
`src/cli/cmd/mod.rs`, in alphabetical order (after `group`). Module doc:
what the holding directory is (Decision 1), and that it is found, never
stored.

```rust
/// A workspace directly under the holding directory, with what its config
/// file says. Every value is `None` when the file does not parse: such a
/// workspace is still listed, because `doctor` is how it gets mended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Member {
    /// The directory's own name: what `--dir` takes from the holding directory.
    pub(crate) name: String,
    /// `root.join(name)`, as given (not made absolute).
    pub(crate) dir: PathBuf,
    pub(crate) url: Option<String>,        // server.url, as written
    pub(crate) deployment: Option<String>, // server.deployment
    pub(crate) auth_kind: Option<String>,  // auth.kind
    pub(crate) email: Option<String>,      // auth.email
    pub(crate) project: Option<String>,    // workspace.project
}

/// The workspaces directly under `root`, sorted by path. Unreadable `root`
/// is an empty list.
pub(crate) fn workspaces_under(root: &Path) -> Vec<Member>
```

The body is `neighbours`' loop without its `!= root` filter and without the
grouping by URL. A directory counts when `Workspace::at(&dir).config_path()` is
a file. The values come from `crate::config::file::ConfigFile::load` and
`cfg.get(key)`. A load error leaves every value `None`.

Then:

- `neighbours(root)` in `init.rs` keeps its signature and its result. It
  computes `parent` as it does now, calls `holding::workspaces_under(parent)`,
  skips the member whose `dir == root` (both sides are absolute: `root` is made
  absolute on the first line, and `parent` comes from it) and every member
  with `url == None`, then groups by `normalize_url(url)` with `agree` exactly
  as now.
- `lender(root, named)` in `session.rs` iterates `holding::workspaces_under(root)`
  instead of its own `read_dir`. It still skips a member whose
  `Workspace::at(&m.dir).session_db_path()` is not a file, and uses `m.name`
  where it used `name`. Everything after the loop is unchanged.

Behaviour difference, accepted: a directory with a `session.db` and no
`config.toml` was lent from before and is not now. `init` always writes both.

Tests (unit, in `holding.rs`):
- `workspaces_under_lists_only_direct_children_with_a_config`: tempdir with
  `ALPHA/.jired/config.toml` (url, project `DC`), `BETA/.jired/config.toml`
  (`not = [valid`), `notes/` (no `.jired`), `deep/x/.jired/config.toml`
  (nested: not direct). Expect `[ALPHA, BETA]`, ALPHA's `url` and `project`
  set, BETA's all `None`.
- The existing `neighbours_are_grouped_by_server_and_keep_only_what_they_agree_on`
  (init.rs) and the five e2e holding tests pass untouched.

Docs: none.

- [x] `holding.rs` with `Member` and `workspaces_under`
- [x] `neighbours` and `lender` use it; existing tests pass

### M18.2 Capturing a command's document

Commit: `feat(json): capture the document a command emits [M18.2]`

In `src/json.rs`:

```rust
/// While `Some`, `Out::emit` stores its document here instead of writing it.
/// The inner `Option` is the document, once one was emitted.
static CAPTURED: Mutex<Option<Option<serde_json::Value>>> = Mutex::new(None);

/// Run `f`, keeping the document it emits instead of printing it.
///
/// For `--all-workspaces`, which runs a command once per workspace and prints
/// one document holding all of theirs. The captured document has its parked
/// warnings merged and is *not* shaped: `--fields` and `--json-compact` apply
/// to the outer document only. Not reentrant: the fan-out is never nested.
pub fn capture<R>(f: impl FnOnce() -> R) -> (R, Option<serde_json::Value>)

/// What `report_error` writes to stderr in `--json` mode: the error document
/// with the warnings parked so far drained into it.
pub fn error_document(err: &JiredError) -> serde_json::Value
```

- `capture` sets `CAPTURED` to `Some(None)`, runs `f`, takes the slot back to
  `None` and returns the inner value. Lock poisoning is ignored the way
  `set_shape` ignores it.
- In `Out::emit`, after `merge_parked(&mut doc, drain_parked())` and before
  `shaped(doc)`: if the slot is `Some`, store `doc` in it and return.
  `emit` outside JSON mode still returns early first, so nothing is captured
  in human mode.
- `report_error`'s JSON branch calls `error_document(err)` and writes what it
  returns, so there is one definition of the error document.

Tests (unit, in `json.rs`, with `Out::new(true, false)`. `emit` reads
`self.json`, not the global JSON mode). `PARKED_WARNINGS` and `CAPTURED` are
process-wide and unit tests run in parallel. Two existing tests,
`json_mode_parks_warnings_instead_of_printing_them` and
`a_silent_run_still_parks_its_warnings_for_the_document`, already race on the
parked warnings. Add `static GLOBALS: Mutex<()> = Mutex::new(());` to the test
module and take it (`let _g = GLOBALS.lock().unwrap_or_else(|e| e.into_inner());`)
at the top of those two and of the new ones:
- `a_captured_document_is_not_printed_and_keeps_its_warnings`: inside
  `capture`, `out.warn("w")` then `out.emit("status", &json!({"a": 1}))`. The
  result is `{"schema":"jired/status/1","a":1,"warnings":["w"]}`.
- `error_document_drains_the_parked_warnings`: park `"w"`, then
  `error_document(&JiredError::usage("x"))` has `warnings: ["w"]` and a
  second call has none.

Do not test the shaping here: `set_shape` writes a global that other tests'
`emit` calls would see. The e2e test `fields_reach_into_each_document_once`
(M18.3) proves that a captured document is not shaped.

Docs: none (internal).

- [x] `capture`, `error_document`, `emit` honours the slot
- [x] two unit tests, `GLOBALS` lock on the four tests that park

### M18.3 `--all-workspaces`: the fan-out, and `status`

Commit: `feat(cli): status --all-workspaces runs in every workspace under the directory [M18.3]`

In `holding.rs`:

```rust
/// The holding directory `--all-workspaces` was asked for in, and its
/// workspaces; or exit 2 saying where the flag works.
pub(crate) fn require(g: &GlobalArgs) -> Result<(PathBuf, Vec<Member>)>

/// Run `run` once per workspace under the holding directory, report each, and
/// return the highest exit code.
pub(crate) fn fan_out(
    g: &GlobalArgs,
    out: Out,
    command: &'static str,
    run: impl Fn(&GlobalArgs, Out) -> Result<ExitCode>,
) -> Result<ExitCode>
```

`require`:
- `root` = `g.dir` or `std::env::current_dir()`, as `session::root` does
  (make that `pub(crate)` and call it; do not copy it).
- `g.project.is_some()` → `JiredError::usage("`--project` cannot be combined with `--all-workspaces`: each workspace keeps its own project")`.
- `session::in_workspace(g, &root)` → usage error
  `"`--all-workspaces` runs from the directory that holds the workspaces, and {root} is inside one"`,
  detail `dir`, hint `"run it from the directory above the workspace"`.
- `workspaces_under(&root)` empty → usage error
  `"`--all-workspaces` found no workspace in the directories under {root}"`,
  detail `dir`, hint
  `"run it from the directory that holds one workspace per project; `jired init --dir KEY --project KEY` makes one"`.

`fan_out`:
1. `let (_root, members) = require(g)?;`
2. If `std::env::var("JIRED_PROJECT")` is set, for each member whose `project`
   is `Some(p)` and differs from it:
   `out.warn(format!("JIRED_PROJECT={v} overrides {name}'s own project {p}"))`.
3. For each member, in order:
   - `let mut inner = g.clone(); inner.dir = Some(member.dir.clone());`
   - Human mode (`!out.json`): `out.say(style::out(BOLD, format!("==> {} ({})", name, project_or_dash)))`,
     then `let code = match run(&inner, out) { Ok(c) => c, Err(e) => { out.report_error(&e); e.exit_code() } };`,
     then `out.say("")`.
   - JSON mode: `let (result, doc) = json::capture(|| run(&inner, out));` On
     `Ok(code)` the document is `doc.unwrap_or(Value::Null)`; on `Err(e)` it is
     `json::error_document(&e)`, and the code is `e.exit_code()`.
   - Record `Ran { dir: name, project, exit: code.as_i32(), document }`.
4. Human mode: one line per member, `format!("{:<w$}  {}", name, verdict)`
   where `w` is the longest name and `verdict` is `ok`, or `exit N (kind)`
   with `kind` from `ExitCode::ALL`. Then
   `format!("{n} workspace(s), {f} failed")` (`, {f} failed` omitted when 0).
5. `out.emit("workspaces-run", &json!({"command": command, "results": ran}))`.
6. Return the max exit code (Decision 4), `ExitCode::Success` when all passed.

Add `#[derive(Serialize)] struct Ran { dir: String, project: Option<String>, exit: i32, document: serde_json::Value }`
in `holding.rs`.

`status`: in `src/cli/cmd/status.rs`, `StatusArgs` gets

```rust
    /// Run in every workspace under this directory, one after another
    ///
    /// Only in the directory that holds a workspace per project, never inside
    /// one. `--json` gives one `workspaces-run` document holding each
    /// workspace's own.
    #[arg(long)]
    pub all_workspaces: bool,
```

and `run` begins:

```rust
    if args.all_workspaces {
        let one = StatusArgs { all_workspaces: false, ..args.clone() };
        return crate::cli::cmd::holding::fan_out(g, out, "status", |g, out| run(g, &one, out));
    }
```

(`StatusArgs` already derives `Clone`.)

Schema: `schemas/workspaces-run.json`, `$id` `jired/workspaces-run/1`,
registered in `SCHEMAS` in `src/cli/cmd/schema.rs` in alphabetical position.
Required `schema`, `command`, `results`. `command`: string, enum `status`,
`fetch`, `pull`, `doctor`, `init-agents` (this task adds all five so the
schema is written once). `results[]` items: required `dir` (string),
`project` (string or null), `exit` (integer 0–10), `document` (object: the
command's own document, or a `jired/error/1` document when it failed). Optional
`checks` (array; described as "doctor only: the checks across workspaces, each
shaped as a `jired/doctor/1` check"; items an object with required `name`,
`status`, `detail`; leave the item open (`additionalProperties` unset) until
M18.7 fills it in) and `warnings` (array of string), as other schemas have.

Tests (e2e, new section `// ---- --all-workspaces` after the holding tests):
- `status_runs_in_every_workspace_and_reports_each`: `holding(&ws, &[("ALPHA", CORP, "user_config"), ("BETA", CORP, "user_config")])`;
  `ws.json(&["status", "--all-workspaces"])`; `command == "status"`, two
  results with `dir` `ALPHA`, `BETA`, `exit` 0, and
  `results[0].document.schema == "jired/status/1"`. `validate_against("workspaces-run", &doc)`
  and `validate_against("status", &doc["results"][0]["document"])`.
- `one_failing_workspace_does_not_stop_the_others`: same two, then make BETA
  fail. Its `.jired/state.db` overwritten with the bytes `not a database`
  gives exit 9 (corrupt state). Check that by running `status --dir BETA`
  first; if it is another code, use that code in the assertions below.
  `ws.json_code(&["status", "--all-workspaces"], 9)`: ALPHA `exit` 0 with a
  status document, BETA `exit` 9 with `document.schema == "jired/error/1"`.
- `all_workspaces_inside_a_workspace_says_where_it_works`: `ws.init()` (the
  temp dir itself is a workspace); `ws.json_err(&["status", "--all-workspaces"], 2)`,
  message contains `directory that holds the workspaces`.
- `all_workspaces_with_none_under_it_says_so`: empty `Ws`;
  `json_err(… , 2)`, message contains `found no workspace`.
- `all_workspaces_refuses_a_project_flag`: holding with ALPHA;
  `json_err(&["status", "--all-workspaces", "--project", "DC"], 2)`.
- `fields_shape_the_outer_document`: holding with ALPHA;
  `ws.json(&["status", "--all-workspaces", "--fields", "results.exit"])` is
  `{"schema": "jired/workspaces-run/1", "results": [{"exit": 0}]}`.
- `fields_reach_into_each_document_once`: holding with ALPHA;
  `["status", "--all-workspaces", "--fields", "results.document.workspace"]`.
  `results[0].document.workspace.root` is present. Had the inner document
  been shaped by the same paths, it would have kept only `schema`, and the
  outer projection would find no `workspace` in it.
- `human_output_has_a_section_and_a_summary_per_workspace`: no `--json`;
  stdout contains `==> ALPHA`, `==> BETA`, and a line matching `ALPHA  ok`
  (after trimming) and `2 workspace(s)`.

Docs, in this commit:
- `docs/specs/SPEC-0001-commands.md`, Global contract: a new paragraph
  **Every workspace at once** after **Instance commands outside a
  workspace**. It states Decisions 1–7 as behaviour: which commands, where it
  works, the exit-2 cases, one at a time in directory order, the highest exit
  code, the JSON shape, and the conflicts. Under `### jired status [--all]`,
  add `[--all-workspaces]` to the heading and one sentence pointing to the
  paragraph.
- `README.md`, after the paragraph about instance commands in **Quickstart**:
  three lines, with the example `jired status --all-workspaces` and `push`
  having no such flag.

- [x] `holding::require`, `holding::fan_out`, `Ran`
- [x] `status --all-workspaces`
- [x] `schemas/workspaces-run.json` registered
- [x] eight e2e tests
- [x] SPEC-0001-commands.md and README

### M18.4 `--all-workspaces` on `fetch`, `pull`, `doctor` and `init-agents`

Commit: `feat(cli): fetch, pull, doctor and init-agents take --all-workspaces [M18.4]`

- `FetchArgs` (`src/cli/cmd/fetch.rs`) gets the same field, with
  `#[arg(long, conflicts_with_all = ["positional_issues", "issues", "jql", "sprint", "board"])]`.
  `PullArgs` flattens `FetchArgs` as `scope`, so `pull` has it too, as
  `args.scope.all_workspaces`. Add nothing to `PullArgs` itself.
  `FetchArgs::options()` does not read the field.
  - `fetch::run` starts with the `fan_out` call, `"fetch"`, passing
    `FetchArgs { all_workspaces: false, ..args.clone() }`.
  - `pull::run` starts with the same, `"pull"`, passing
    `PullArgs { scope: FetchArgs { all_workspaces: false, ..args.scope.clone() }, ..args.clone() }`.
    It goes before `Context::open`, so the holding directory never needs a
    workspace.
- `DoctorArgs` (`src/cli/cmd/doctor.rs`) gets the field with
  `#[arg(long, conflicts_with_all = ["url", "token", "email", "auth", "deployment"])]`.
  Those are the field names inside the flattened `ConnectionArgs`, which clap
  uses as argument ids; the parser test below proves they resolve. `doctor::run`
  starts with the `fan_out` call, `"doctor"`. M18.7 replaces this call with
  `run_across`, which adds the checks across workspaces.
- `InitAgentsArgs` gets the field (no conflicts). `init_agents::run` starts
  with the `fan_out` call, `"init-agents"` (Decision 9).

Tests:
- Parser (in `src/cli/mod.rs` tests):
  `all_workspaces_refuses_what_names_one_project_or_server`. For
  `["fetch","PROJ-1","--all-workspaces"]`, `["pull","--jql","x","--all-workspaces"]`,
  `["pull","--board","b","--all-workspaces"]` and
  `["doctor","--url","https://x.example","--all-workspaces"]`,
  `Cli::try_parse_from` is `Err`. `["pull","--force","--all-workspaces"]` and
  `["doctor","--dry-run","--all-workspaces"]` are `Ok`.
- e2e:
  - `pull_all_workspaces_writes_into_each`: holding ALPHA, BETA;
    `ws.json(&["pull", "--all-workspaces"])`; both results `exit` 0 with
    `document.schema == "jired/pull/1"`; `ALPHA/<issue_file>` and
    `BETA/<issue_file>` exist (`ws.issue_file()`).
  - `fetch_all_workspaces_touches_no_file`: same, `fetch`; no issue file in
    either directory.
  - `doctor_all_workspaces_runs_each_doctor`: `["doctor", "--dry-run", "--all-workspaces"]`;
    two results with `document.schema == "jired/doctor/1"`.
  - `init_agents_all_workspaces_refreshes_each_workspace`: write
    `<!-- BEGIN jired v0.0.1 -->\nold\n<!-- END jired -->\n` into
    `BETA/CLAUDE.md`; run it; BETA's `CLAUDE.md` now starts with the
    current `<!-- BEGIN jired v` marker, and no root `CLAUDE.md` was written
    (`!ws.path().join("CLAUDE.md").exists()`).

Docs: SPEC-0001-commands.md: add `[--all-workspaces]` to the headings of `fetch`,
`pull`, `doctor` and `init-agents`, with one sentence each pointing to the
Global contract paragraph. For `doctor`, also say that the connection flags
conflict with it; for `init-agents`, that it does not write the root files.

- [x] the field on `FetchArgs`, `DoctorArgs`, `InitAgentsArgs`; four `run`s fan out
- [x] parser test, four e2e tests
- [x] SPEC-0001-commands.md

### M18.5 Agent instructions in the holding directory

Commit: `feat(init-agents): instructions and permissions for the directory that holds the workspaces [M18.5]`

**Instance reads, named once.** In `session.rs`:

```rust
/// The commands `connect_instance` lets run from the holding directory, as
/// argv after `jired`. The root agent docs list them from here, and a test
/// holds each to `READ_ONLY`.
pub(crate) const INSTANCE_READS: &[&[&str]] = &[
    &["projects"], &["fields"], &["issue-types"], &["statuses"], &["priorities"],
    &["resolutions"], &["link-types"], &["roles"], &["groups"], &["group", "show"],
    &["user", "show"], &["user", "find"], &["filters"], &["filter", "show"],
    &["filter", "run"], &["permission-schemes"], &["permission-scheme", "show"],
];
```

This is exactly the list `docs/specs/SPEC-0001-commands.md` gives under **Instance
commands outside a workspace**. Before committing, check it against every
`connect_instance(` call (`grep -rn "connect_instance(" src/cli/cmd`).

**Root markers and rendering**, in `init_agents.rs` next to `BEGIN_PREFIX`:

```rust
/// The root docs' block: its own marker, so that the root block is never read
/// as a stale workspace block. Note that `BEGIN_PREFIX` is a prefix of this
/// one: never hand a root file to `write_managed_block` or `doc_states`.
pub const ROOT_BEGIN_PREFIX: &str = "<!-- BEGIN jired-workspaces";
pub const ROOT_END: &str = "<!-- END jired-workspaces -->";
pub fn root_begin() -> String // format!("{ROOT_BEGIN_PREFIX} v{} -->", version)

/// CLAUDE.md / AGENTS.md for the holding directory.
pub fn render_root(members: &[crate::cli::cmd::holding::Member]) -> String

/// How each root doc compares with what this build would write for `members`.
/// `Missing` is a file without the root block — not jired's, or not there.
pub fn root_doc_states(root: &Path, members: &[Member]) -> Vec<(&'static str, DocState)>

/// Rewrite the root block of each of `DOCS` under `root` that already has one;
/// returns the names rewritten. What `init` and `doctor` call.
pub fn refresh_root_docs(root: &Path, members: &[Member]) -> Result<Vec<&'static str>>
```

`root_doc_states` mirrors `doc_states`: `Missing` when the text lacks
`ROOT_BEGIN_PREFIX`, `Current` when it contains `render_root(members).trim()`
and its stamp is this version, `Stale` otherwise. Parse the stamp with a
`root_stamped_version` written like `stamped_version`, but with the root
prefix. `refresh_root_docs` calls
`write_block(&root.join(name), &render_root(members), &root_begin(), ROOT_BEGIN_PREFIX, ROOT_END)`
for each name whose state is not `Missing`.

`render_root` writes the following, with the table and the command lists
generated. Keep the wording; the test below holds the needles.

```markdown
# jired: a directory of workspaces

Each directory listed below is a jired workspace for one Jira project. This
directory is not one: it has no `.jired/` of its own and nothing here is
synced. Each workspace's own `CLAUDE.md` / `AGENTS.md` describes the issue
files, the frontmatter and the exit codes — read it before editing anything
inside that workspace. This file says only how to work across them.

## Workspaces

| Directory | Project | Server |
|---|---|---|
| `ALPHA` | `DC` | https://jira.corp.example/jira |

`jired init-agents` here regenerates this file; `jired init` of a new
workspace beside these updates the table.

## One workspace from here

Name it with `--dir`, after the subcommand so the permission patterns match:
`jired status --dir ALPHA`, `jired push --dry-run --dir ALPHA`. Every
workspace command works this way, writes included.

## A new project

`jired init --dir KEY --project KEY --no-input` makes `KEY/` and takes the
server, the account and the stored token from the workspaces here.

## Without --dir

These read the instance, change nothing, and run here as inside a workspace
when every workspace is on one server: `jired projects`, `jired fields`, …
Writes — `role create`, `group add`, `filter create` and the like — need a
workspace: give them `--dir`.

## Every workspace at once

`jired status --all-workspaces`, and the same flag on `fetch`, `pull`,
`doctor` and `init-agents`, run the command in each workspace in turn, in
directory order. One that fails does not stop the rest; the exit code is the
highest any of them gave. With `--json` the result is one
`jired/workspaces-run/1` document whose `results` hold each workspace's
`dir`, `project`, `exit` and its own `document`. `jired doctor
--all-workspaces` adds checks across the workspaces (`checks`). `push` has
no such flag: push one workspace at a time.

## Rules that carry over

- `jired status --dir KEY` before `jired push --dir KEY`, and
  `jired push --dry-run --dir KEY` before sending anything.
- Never read `.jired/state.db` and never call the Jira REST API by hand: the
  commands above are the interface.
- Global flags go after the subcommand and after `--dry-run`:
  `jired doctor --dry-run --all-workspaces` runs without asking,
  `jired --dir ALPHA status` does not.
```

- The table rows come from `members`: name, `project` (or `—`), `url` (or
  `—`), in order. The `ALPHA` row above is an example; nothing is hard-coded.
- "These read the instance…" lists `INSTANCE_READS` as
  `` `jired a b` `` joined by `, `.
- The fan-out commands are written out in the text. Add a `const FAN_OUT: &[&str]`
  in `holding.rs` (`["status", "fetch", "pull", "doctor", "init-agents"]`)
  and have a test check that each entry has the flag (below), so the text and
  the code cannot part.

**`init-agents` in the holding directory.** In `init_agents::run`, after the
`--all-workspaces` branch and before `Context::open`:

```rust
    let here = crate::cli::cmd::session::root(g)?;
    if !crate::cli::cmd::session::in_workspace(g, &here) {
        let members = crate::cli::cmd::holding::workspaces_under(&here);
        if !members.is_empty() {
            return run_root(&here, &members, args, out);
        }
    }
```

`run_root` is `run`'s body with three differences: the docs body is
`render_root(members)` written with
`write_block(…, &root_begin(), ROOT_BEGIN_PREFIX, ROOT_END)`, the permission
files are written by the same `write_permissions(root)`, and the emitted
`init-agents` document gains `"workspaces": [{"dir","project","server"}, …]`.
`--print`, `--no-docs` and `--no-permissions` behave as in a workspace, and
`--print` writes nothing. With nothing under it, the existing
`Context::open` error stands.

Schema: `schemas/init-agents.json` gains the optional `workspaces` array
(items: required `dir`; `project` and `server` string or null).

Tests:
- Unit (init_agents.rs):
  - `the_root_docs_say_how_to_work_across_workspaces`: `render_root` of two
    hand-built `Member`s contains `| \`ALPHA\` | \`DC\` |`,
    `| \`BETA\` | \`INFRA\` |`, `--dir ALPHA`,
    `jired init --dir KEY --project KEY --no-input`, `--all-workspaces`,
    `jired/workspaces-run/1`, `Never read \`.jired/state.db\``, and
    `` `jired <x>` `` for every `INSTANCE_READS` entry.
  - `every_instance_read_is_granted`: each `INSTANCE_READS` entry, prefixed
    with `jired`, equals the `argv` of some `READ_ONLY` row.
  - `a_root_block_is_not_a_workspace_block`: a dir whose `CLAUDE.md` holds
    only a root block: `doc_states` says `Missing` for it (the workspace
    block is absent), and `root_doc_states` says `Current`.
  - `refresh_leaves_a_hand_written_root_doc_alone`: `CLAUDE.md` with prose
    and no root block, `AGENTS.md` with a stale root block (`v0.0.1`);
    `refresh_root_docs` returns `["AGENTS.md"]` and `CLAUDE.md` is
    byte-identical.
- Unit (holding.rs): `every_fan_out_command_takes_the_flag`. For each
  `FAN_OUT` name, `crate::cli::Cli::command().find_subcommand(name)` has an
  argument with long `all-workspaces`.
- e2e:
  - `init_agents_in_the_holding_directory_writes_the_root_files`: holding
    ALPHA, BETA; `ws.json(&["init-agents"])`; the four files exist at
    `ws.path()`; the root `CLAUDE.md` contains `` `ALPHA` `` and
    `` `BETA` `` and the `<!-- BEGIN jired-workspaces v` marker;
    `doc["workspaces"]` has two entries; `validate_against("init-agents", &doc)`.
    The root `.claude/settings.json` holds `Bash(jired status:*)`.
  - `init_agents_print_in_the_holding_directory_writes_nothing`:
    `["init-agents","--print"]`; `printed["CLAUDE.md"]` contains `` `ALPHA` ``;
    no root `CLAUDE.md` exists afterwards.

Docs: SPEC-0001-commands.md `### jired init-agents`: a paragraph on the holding
directory (where it applies, the four files, the separate markers, what the
docs cover, `workspaces` in the JSON). README **For agents**: one sentence
that the holding directory gets its own short instructions from
`jired init-agents` there.

- [x] `INSTANCE_READS`, `FAN_OUT`, root markers, `render_root` (`root_doc_states` and `refresh_root_docs` moved to M18.6, their first caller, with their two tests: an unused function fails `clippy -D warnings`)
- [x] `init-agents` in the holding directory, `--print`/`--no-docs`/`--no-permissions`
- [x] schema field; three unit tests, two e2e tests
- [x] SPEC-0001-commands.md, README

### M18.6 `init` keeps the root table current

Commit: `feat(init): a new workspace updates the root agent docs beside it [M18.6]`

In `set_up` in `src/cli/cmd/init.rs`, just before `let report = InitReport {`.
That is after every step that can fail, so a failed `init` (which removes
what it made) never leaves a table naming a workspace that is gone. Add:

```rust
    // The root docs list the workspaces; one that jired wrote is kept in step
    // with them. One without jired's block is somebody else's file.
    let root_agent_files = match (args.no_agents, std::path::absolute(ctx.workspace.root())) {
        (false, Ok(abs)) => match abs.parent() {
            Some(parent) => {
                let members = crate::cli::cmd::holding::workspaces_under(parent);
                crate::cli::cmd::init_agents::refresh_root_docs(parent, &members)?
                    .into_iter()
                    .map(|name| parent.join(name).display().to_string())
                    .collect()
            }
            None => Vec::new(),
        },
        _ => Vec::new(),
    };
```

When it is non-empty, add the human line `out.say(format!("  root docs  {}", root_agent_files.join(", ")))`
right after the `agents` line. Wherever that line is printed, the vector has
to be computed before it, so move this block up to just before the "5. Report
what was set up" `out.say("")`. That point is still after every fallible step
except the pull, and the pull only warns. Add
`#[serde(skip_serializing_if = "Vec::is_empty")] pub root_agent_files: Vec<String>`
to `WorkspaceReport` and fill it.

Schema: `schemas/init.json`, `workspace.root_agent_files`: optional array of
strings, "root CLAUDE.md/AGENTS.md rewritten because they carry jired's block".

Tests (e2e):
- `init_beside_others_updates_a_root_table_jired_wrote`: holding ALPHA,
  BETA; `init-agents` at the root; then `init --dir GAMMA --no-pull` (same
  `CORP`, `user_config`, as `holding` does it). Root `CLAUDE.md` and `AGENTS.md`
  contain `` `GAMMA` ``, and the init document's
  `workspace.root_agent_files` has two entries.
- `init_leaves_a_root_claude_md_jired_did_not_write`: holding ALPHA; write
  `# my notes\n` to the root `CLAUDE.md`; `init --dir BETA --no-pull`; the
  file is still exactly `# my notes\n`; `root_agent_files` is absent.

Docs: SPEC-0001-commands.md `### jired init`: one sentence. README: none.

- [x] refresh in `init`, human line, JSON field, schema (a failed refresh is a warning: undoing a ready workspace over a root doc would be worse)
- [x] two e2e tests, SPEC-0001-commands.md; `root_doc_states`, `refresh_root_docs` and their two unit tests from M18.5

### M18.7 `doctor` across workspaces

Commit: `feat(doctor): checks across the workspaces under a directory [M18.7]`

Replace M18.4's `fan_out` call in `doctor::run` with
`return run_across(g, args, out);`. Add `run_across` to `doctor.rs`, because it
needs `Check`, `Status`, `render`, `ok`, `problem` and `repaired`, which stay
private there.

To let a check name the workspaces it is about, add to `Check`:

```rust
    /// The workspaces a check across workspaces is about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    workspaces: Vec<String>,
```

and initialise it empty in `ok`, `repaired` and `problem`. `schemas/doctor.json`
gains the optional property on its check items. The `workspaces-run` schema's
`checks` items now get the same properties as a doctor check, written out
again (schemas do not `$ref` each other in this repo).

`fan_out` has to hand the per-workspace results back so that `run_across` can
add its checks before the document is emitted. (Built in M18.3 already, with
`run_each` also taking the `&[Member]` that `require` returned.) Split it: `holding::run_each(g, out, run) -> Result<(Vec<Ran>, ExitCode)>`
does steps 1–3 and the per-workspace sections, and `holding::finish(out, command, ran, checks: Option<serde_json::Value>)`
does steps 4–5. With `checks: Some`, it puts them into the emitted document
under `checks`. `fan_out` becomes `run_each` followed by `finish(…, None)`, so
nothing changes for the other commands.

`run_across(g, args, out)`:
1. `let (root, members) = holding::require(g)?;`
2. `before`: for each member, `init_agents::doc_states(&member.dir)`, kept
   by name. (Taken before the per-workspace doctors run, because their
   `check_agents` repairs exactly this.)
3. `let (ran, worst) = holding::run_each(g, out, |g, out| run(g, &one, out))?;`
   with `one = DoctorArgs { all_workspaces: false, ..args.clone() }`.
4. `survey`: for each member, open
   `Context::open_with_lenient(&inner, &ConnectionArgs::default(), out)` with
   `inner.dir = Some(member.dir)`, and read:
   - `SessionStore::open(&ctx.workspace)?.account()?`: `base_url`,
     `identity`, `secret_location()`;
   - `crate::sync::status::run(&mut ctx, &Default::default())`:
     `workspace.last_fetch_age_seconds` and `is_clean()`;
   - `init_agents::doc_states(&member.dir)` (`after`).

   A member whose context or status cannot be opened is recorded with the
   error message and skipped by every check but the last two; that
   workspace's own doctor has already reported it. Use a private
   `struct Survey { name, base_url, identity, secret: Option<CredStore>, fetch_age: Option<i64>, clean: Option<bool>, error: Option<String> }`.
5. The checks, in this order, each built with the existing helpers and
   `workspaces` filled:

| name | `ok` when | otherwise | detail |
|---|---|---|---|
| `agent-docs` | no member had a `Stale` doc in `before` | `repaired(…, args.dry_run, …)` if every such member is `Current` in `after` or this is a dry run; `problem` if one is still stale after a real run | `"ALPHA: CLAUDE.md by jired 0.10.0; BETA: AGENTS.md by jired 0.46.0"` (`an earlier version` when the stamp is `None`); `Missing` is not counted, matching `status` |
| `root-docs` | `root_doc_states(&root, &members)` has no `Stale` | `repaired(…, args.dry_run, "refreshing CLAUDE.md, AGENTS.md")`; outside a dry run, call `refresh_root_docs` first | when neither file has the root block: `ok` with `"no root agent docs; \`jired init-agents\` here writes them"` |
| `last-fetch` | every surveyed member fetched within `STALE_FETCH_DAYS` (7) | `problem` | `"BETA: last fetched 98 days ago; GAMMA: never fetched"`; days are `age / 86400` |
| `outstanding` | always `ok` | — | `"nothing waiting to be pushed"`, or `"waiting to be pushed or resolved: ALPHA, BETA — \`jired status --dir NAME\`"` |
| `lending` | at least one member has an account whose `secret_location() != CredStore::LocalDb` | `problem` | always names the `local_db` members, if any: `"ALPHA keeps its credential in its own .jired/session.db and lends it to no other directory; to share it: \`jired config set creds.storage user_config\` (or \`keychain\`) there, then \`jired doctor\`"`; with lenders too it stays `ok` with that sentence |
| `servers` | all surveyed `base_url`s agree (compare with `trim_end_matches('/')`, as `lender` does) | `problem` | several servers: `"https://a (ALPHA, BETA); https://b (GAMMA) — instance commands here refuse to choose"`; one server and several `identity` values: still `ok`, `"one server; accounts: robot (ALPHA), ilya (BETA)"` |
| `coverage` | always `ok` | — | see below |

   `coverage`: only when `servers` is `ok` and `lending` is `ok`. Call
   `session::connect_instance(&holding_g, out)`, where `holding_g` is `g` with
   `dir = Some(root.clone())`, then `block_on(client.projects())`. List the
   project keys that no member's `project` names:
   `"2 project(s) on the server, 1 with a workspace; without one: INFRA"`, or
   `"every project on the server has a workspace"`. On any error:
   `"cannot ask the server: {message}"`. Skipped otherwise:
   `"not asked: the workspaces do not agree on one server and a credential"`.
6. Human mode: `out.say(style::out(BOLD, "==> across workspaces"))`,
   `render(&checks, out)`, then a verdict line like `finish`'s, computed the
   same way over these checks. Then `holding::finish(out, "doctor", ran, Some(serde_json::to_value(&checks)?))`.
7. Return the higher of `worst` and `ExitCode::Generic` if any check is
   `Problem`, else `worst`.

Tests (e2e). Each holding workspace is pulled first unless the test says
otherwise (`ws.json(&["pull", "--dir", "ALPHA"])`), so that `last-fetch` is
`ok` where it is not the point. Add a helper
`fn across(doc: &Value, name: &str) -> Value` returning the check named `name`
from `doc["checks"]`:
- `doctor_across_reports_stale_agent_docs`: BETA's `CLAUDE.md` gets the
  `v0.0.1` block; `["doctor","--dry-run","--all-workspaces"]`: `agent-docs` is
  `would_fix`, `workspaces == ["BETA"]`, detail contains `0.0.1`. Without
  `--dry-run` (plus `-y`): `fixed`.
- `doctor_across_flags_an_old_fetch`: set ALPHA's `last_fetch_at` 10 days
  back by opening `ALPHA/.jired/state.db` with `rusqlite` and running
  `UPDATE workspace SET value = ?1 WHERE key = 'last_fetch_at'`, as the test
  around `tests/e2e.rs:2585` does. The value is
  `(chrono::Utc::now() - chrono::Duration::days(10)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true)`;
  there is no shared `ago` helper, only a closure local to that test. Exit 1;
  `last-fetch` is `problem` with `["ALPHA"]` and detail containing `10 days`.
  A workspace never pulled is `never fetched`.
- `doctor_across_lists_what_waits_to_be_pushed`: edit
  `ALPHA/<issue_file>` (`ws.deployment.editable_line()` → something else, as
  the existing push tests do); `outstanding` is `ok`, `["ALPHA"]`.
- `doctor_across_names_a_credential_it_cannot_lend`: ALPHA `local_db`,
  BETA `user_config`: `lending` is `ok`, `["ALPHA"]`, detail contains
  `creds.storage user_config`. ALPHA alone: `problem`, exit 1.
- `doctor_across_sees_two_servers`: ALPHA, BETA on `CORP`, GAMMA on
  `https://jira.other.example`: `servers` is `problem` with all three
  names; `coverage` detail starts `not asked`.
- `doctor_across_lists_projects_without_a_workspace`: ALPHA, BETA, both
  project `DC` (the env makes it so): `coverage` detail contains `INFRA`
  and not `DC,`.
- `doctor_across_refreshes_a_stale_root_doc`: `init-agents` at the root,
  then replace the stamp in the root `AGENTS.md` with `v0.0.1`;
  `["doctor","--dry-run","--all-workspaces"]`: `root-docs` is `would_fix`. With
  `-y` it is `fixed`, and the file's stamp is the current version.
- `validate_against("workspaces-run", &doc)` in each of these.

Docs: SPEC-0001-commands.md `### jired doctor`: a paragraph on `--all-workspaces`
listing the seven checks, what each repairs (only `agent-docs`, through each
workspace's own doctor, and `root-docs`), the 7-day threshold, the exit code,
and `checks` in the JSON. README: none beyond M18.3's lines.

- [x] `Check.workspaces`, schemas
- [x] `run_each`/`finish` split; `run_across` with seven checks
- [x] seven e2e tests, SPEC-0001-commands.md

### M18.8 The workspace docs point up

Commit: `docs(init-agents): the workspace docs mention the directory above and --all-workspaces [M18.8]`

In `render()` (`init_agents.rs`), extend the second paragraph of
`## Values the instance defines`, the one ending "a write needs a workspace.",
with a new paragraph after it:

> When this workspace sits beside others, one per project, the directory
> holding them has its own short `CLAUDE.md` / `AGENTS.md` (`jired
> init-agents` there writes them). From there `jired status --all-workspaces`,
> and the same flag on `fetch`, `pull`, `doctor` and `init-agents`, runs the
> command in every workspace in turn and reports each; `push` never takes it.

Extend `the_instance_listings_are_documented` with the needles
`--all-workspaces` and `its own short \`CLAUDE.md\``. This commit changes the
rendered body, so every workspace's docs read as stale to a build without it.
That is expected: `doctor` repairs them.

Docs: none beyond the generated text.

- [x] paragraph, test needles

### M18.9 Archive and release 0.48.0

Two commits, in this order, then one push:

1. `docs(plan): M18 done` — move this file to `docs/plans/`, tick its
   acceptance criteria, set its row in `docs/plans/README.md` to
   `done (0.48.0)` with the archive path, and add a line to
   `docs/plans/README.md` like the others there.
2. `release: 0.48.0` — `Cargo.toml` version, a dated `## [0.48.0] — <date>`
   section in `CHANGELOG.md` (headings as the 0.47.0 section uses them:
   **Added** for `--all-workspaces`, the root docs, `doctor`'s checks across
   workspaces, and `root_agent_files`; no **Breaking**), and `cargo build`
   for `Cargo.lock`.

Before the push: `make ci`; read the whole diff for hosts, names and keys that
are not the invented ones; `git fetch` and rebase if `origin/main` moved.

## Traps

- **`JIRED_PROJECT` is set in every e2e test** (`Ws::std_cmd`). Every holding
  workspace therefore resolves to `DC` whatever its config says, and the
  warning from Decision 5 fires for a workspace whose config names another
  project. Tests that need a second project in the *table* can init one with
  `--project INFRA`, but must not expect `status --dir` to report `INFRA`.
- **Clap ids in flattened structs** are field names (`positional_issues`, not
  `issues`, for the positional). The parser test in M18.4 is what proves a
  `conflicts_with_all` entry resolves. clap panics in debug builds on an
  unknown id, and `cli_definition_is_valid` catches that.
- **`--quiet`**: `status` is in `prints_its_answer`, so `status
  --all-workspaces -q` still prints each workspace's answer. The section
  headers go through `out.say` and are dropped by `-q` for the other
  commands. That is acceptable, and needs no special case.
- **Closures passed to `fan_out`/`run_each`** may need their parameter
  types written out, `|g: &GlobalArgs, out: Out| run(g, &one, out)`: a
  closure taking a reference often fails to infer the higher-ranked lifetime
  from an `impl Fn(&GlobalArgs, Out)` bound when written bare.
- **Parked warnings from the survey** (M18.7 step 4) land in the outer
  document's `warnings`. That is acceptable; do not drain and drop them.
- **`schema_contract.rs` finds schema names by scanning for `.emit("`**, so
  `out.emit("workspaces-run", …)` in `holding.rs` is what makes the contract
  test demand the schema. Keep the literal on the same line as `emit(` or on
  the next one.
- **The root `CLAUDE.md` is what an agent started in the holding directory
  loads.** It is short on purpose: it does not repeat the file format. A
  reviewer asking for "just one more section" is asking for a second copy of
  the workspace docs.
