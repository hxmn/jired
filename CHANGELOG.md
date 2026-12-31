# Changelog

Notable user-facing changes. Anything that changes a command's spelling, its exit
code, or what it does without asking is called out as **Breaking**; internal
refactors are not listed.

Versions follow [semantic versioning](https://semver.org). Before 1.0 a minor
bump is where breaking changes go, so read the **Breaking** section of every
version between the one you have and the one you are moving to.

## [0.49.0] — 2026-12-31

### Breaking

- **`jired version --changelog` prints this version's entry only.** It used to
  print the whole changelog, which is now `jired version --full-changelog`.
  `--changelog --since VERSION` works as before.
- **`jired --version` and `jired version` no longer print the `target:` line.**
  `jired version --json` still has it as `target`.
- **Building from source needs Rust 1.100.1** (was 1.89), the version
  `rust-toolchain.toml` pins. The prebuilt binaries are not affected.

### Added

- **`jired --changelog`, `--full-changelog` and `--agents-help`.** The first
  two print what changed in this version and in every version. `--agents-help`
  prints the instructions `init-agents` writes and the help of every command
  as one Markdown document, about 150 KB. None of them needs a workspace or a
  server, and a command beside one does not run. With `--json` they give
  `jired/version/1` and `jired/agents-help/1`.
- Agents may run `jired --agents-help` without asking. `jired init-agents`
  adds it to the permission files of a workspace that already has them.

### Changed

- An error names every cause behind it, not the first one alone.
- `checklist.apply_wait` is a day at most.

### Fixed

- A malformed comment or worklog heading, or a malformed attachment line,
  crashed every command that read the issue file. The heading is now reported
  as an error that names it.
- A span too long for a date (`log --limit 9999999999999w`, `fetch
  --updated-since 99999999999w`) and a `report time` window outside the years
  1 to 9999 crashed. The first two are now usage errors, as the last is.

### Security

- zbus 5.19.2 and zvariant 5.15.2, which jired uses to reach the keychain on
  Linux, for RUSTSEC-2026-0724, RUSTSEC-2026-0740 and RUSTSEC-2026-0741.

## [0.48.3] — 2026-12-12

### Changed

- Dependencies are at their latest releases: rusqlite 0.44, which bundles
  SQLite 3.55.0 (was 3.54.1), and rustls 0.23.49, tokio 1.54.2 and chrono
  0.4.46, with patch releases further down the tree. Nothing jired reads,
  writes or sends changes; the local database is opened as before.

## [0.48.2] — 2026-12-09

### Fixed

- A workspace command run without `--dir` in the directory that holds the
  workspaces said to run `jired init`, which would have made a workspace on
  top of them. It now says the directory holds N workspaces but is not one
  itself, and the hint names them and both ways on: `jired pull --dir KEY`,
  or `jired pull --all-workspaces` for the commands that take it. Under
  `--json` the usage error carries the directory and the workspace names as
  `details.dir` and `details.workspaces`. Anywhere else the message is as it
  was.

## [0.48.1] — 2026-12-09

### Changed

- Dependencies are at their latest compatible releases: comrak 1.4, rand
  0.10.5 and unicode-segmentation 1.14, with patch releases further down
  the tree, and jsonschema 0.65 for the tests. Nothing jired reads, writes
  or sends changes.

## [0.48.0] — 2026-12-09

### Added

- **`--all-workspaces` on `status`, `fetch`, `pull`, `doctor` and
  `init-agents`.** Run from the directory that holds a workspace per
  project, the command runs in each workspace under it, one after another,
  each in its own section, and ends with a line per workspace. A workspace
  that fails does not stop the rest; the exit code is the highest any gave.
  `--json` gives one `jired/workspaces-run/1` document holding each
  workspace's own. Inside a workspace, or with none under the directory, the
  flag is exit 2; `--project` beside it is exit 2, and the parser refuses it
  beside issue keys, `--jql`, `--sprint`, `--board` and the connection
  flags. `push` takes no such flag.
- **Agent instructions for the directory that holds the workspaces.** `jired
  init-agents` run there writes its own short `CLAUDE.md` and `AGENTS.md` —
  a table of the workspaces, `--dir` to reach one, how to add a project,
  what runs there without `--dir`, `--all-workspaces` — and the same
  read-only permission files a workspace gets, so an agent started there no
  longer asks before every `jired status`. The JSON lists the `workspaces`.
  `jired init` of a new workspace beside them updates the table where jired
  wrote it, and reports the files in `workspace.root_agent_files`.
- **`doctor --all-workspaces` checks across the workspaces**: agent docs
  written by another jired, the root docs out of date (rewritten), a fetch
  older than a week or never made, edits waiting to be pushed, a credential
  kept in a workspace's own `session.db` that no other directory can borrow,
  workspaces on more than one server, and the server's projects with no
  workspace. Each check's `workspaces` names the ones it is about.
- The workspace `CLAUDE.md` mentions the directory above and
  `--all-workspaces`.

## [0.47.0] — 2026-12-08

### Added

- **What the instance lets the built-in fields hold, listed.** `jired
  issue-types [TEXT] [--subtask|--standard] [--for-project KEY]`, `jired
  statuses [TEXT] [--for-project KEY]`, `jired priorities`, `jired
  resolutions` and `jired link-types [TEXT]` ask the server for the values
  `type:`, `priority:`, `resolution:`, `transition --to` and `link` take,
  including the ones no synced issue uses yet. `--for-project` narrows issue
  types to those the project can create, and statuses to those its workflows
  use, with `by_issue_type` saying which type uses which. Each has a `--json`
  schema (`jired/issue-types/1` and so on).
- **Instance commands run from the directory that holds the workspaces.**
  Read-only commands about the instance rather than a project — the five
  above, `roles`, `groups`, `group show`, `permission-schemes`,
  `permission-scheme show`, `user show`, `user find`, `filters`, `filter
  show|run`, `projects` and `fields` — work one level above the workspaces,
  using the account of a workspace beneath. Workspaces on more than one server
  exit 7 with `details.servers`; a credential kept in a workspace's own
  `.jired/session.db` is not lent, and the error says how to move it. Writes
  still need a workspace. `fields` outside a workspace asks the server instead
  of the cache.
- **`init-agents` documents where these values come from**, and tells agents
  to use the listings rather than reading `state.db`.

## [0.46.0] — 2026-12-08

### Added

- **`jired push --no-notify` edits issues without Jira e-mailing anybody.**
  Backfilling a fix version across a few hundred closed issues used to mail
  every watcher, assignee and reporter about each one. With the flag, every
  field and description edit goes out as `PUT /issue/{key}?notifyUsers=false`,
  and `--dry-run` shows the parameter on each one. Every command that pushes
  what it staged (`set`, `label`, `assign`, `transition`, `release create`
  and the rest) takes the same flag, and `push.notify = false` makes it the
  workspace's default. Jira honours it only for an account with Administer
  Projects in the issue's project or Administer Jira, so jired asks first. An
  issue it would not honour fails with nothing sent (exit 3, the permission
  named) instead of going out with notifications. Creating, assigning,
  transitioning, comments, worklogs, links, attachments and sprint moves
  have no such parameter, and still notify.

### Changed

- serde_json 1.0.157, past three advisories published against 1.0.154.

## [0.45.3] — 2026-12-05

Nothing in jired itself changed.

### Changed

- **The plan in `docs/plan/` is checked against the code and brought up to
  date.** Finished milestones, the Cloud campaign's results and the August
  usability review move to `docs/plan/archive/`; what they left undone is
  gathered in `docs/plan/open-items.md`. The decisions table, the database
  schemas, the sync and conversion rules and `commands.md` describe 0.45.2
  as it is, and the four questions once marked as needing confirmation are
  recorded as settled the way they shipped.
- The README's command table names the flags it had left out.

## [0.45.2] — 2026-12-05

### Changed

- Dependencies are at their latest compatible releases: comrak 1.3 and
  rustls 0.23.48 among them, with patch releases further down the tree.
  Nothing jired reads, writes or sends changes.

## [0.45.1] — 2026-12-02

### Fixed

- **An issue whose description was written on Windows can be pushed.** On
  Data Center such a description keeps `\r\n` line endings, and a table that
  comes into the file as a read-only region (an empty cell is enough) was
  always reported as edited, even in a file just pulled. `status` said
  `lossy_touched: true`, and `push` stopped the issue with exit 6, whatever
  the change was; `reset` and `pull --force` did not help. A workspace that
  is already in this state can push without pulling again.
- **`set` and the other staging commands stage only the change they make.**
  A file keeps the formatting of the jired version that wrote it until the
  issue changes in Jira. Once a command edited such a file, every difference
  from today's formatting counted as an edit too, and would have been
  pushed: a checklist item shown as `\[02.11\]`, or an image with parameters
  shown as `!image-1.png\|thumbnail!`, which would have reached Jira as
  text. `set`, `label`, `assign`, `parent`, `link`, `transition`,
  `comment`, `logwork`, `edit` and the rest now first rewrite a file that
  has no local edits in today's formatting, as `jired reset` would. A file
  you edit by hand keeps its formatting; run `jired reset` on it first.

## [0.45.0] — 2026-12-02

### Added

- **Screens as files.** With `jired config add admin.sync screens`, a pull of
  the whole project writes `admin/screens/`: one file per screen the project
  uses, its tabs in order and the field ids on each in order, and a read-only
  `scheme.toml` saying which screen each issue type gets for create, edit and
  view. Move, add or remove a field, rename, reorder, add or delete a tab, and
  `jired push` sends the fewest calls that make the screen match — a field
  moved five places is one call — checked first and read back after. A screen
  both sides changed is left for `--strategy` to settle. On Data Center the
  wiring is read from the project's settings page, which a personal access
  token opens.
- **`jired doctor` says what the account may administer**: whether it
  administers Jira, and on Data Center whether the server keeps a web session
  for the credential — without one, the Move wizard and the admin screens are
  out of reach — and whether the admin screens open, ask for secure
  administrator access, or send it to sign in. Reported, never counted as a
  problem.
- **`jired whoami --refresh` says whether the account administers Jira**;
  `--json` gains `administers`: `system`, `jira` or `none`.

### Changed

- `admin.sync` takes `screens` as well as `roles`.

## [0.44.0] — 2026-12-02

### Added

- **Users and groups on the server.** `jired user show|find` looks people up
  in the server's directory; `jired user create|edit|deactivate|activate|remove`
  changes accounts. `jired groups` and `jired group show` list groups and who
  is in them; `jired group create|delete|add|remove` change them. Every write
  takes `-n`, asks before a deactivation, removal or deletion, and reads the
  result back: a change the server answered but did not keep is exit 10. jired
  will not deactivate or remove the account it is signed in as, take it out of
  a group, or delete a group it is in without `--swap`. On Cloud, `user create`
  is an invitation, and `edit`, `deactivate` and `activate` are exit 10 —
  those accounts are changed at admin.atlassian.com.
- **Project roles.** `jired roles` lists them and `jired role create|edit|delete`
  changes them. With `jired config add admin.sync roles`, a pull of the whole
  project writes `admin/roles.toml` — who holds each role in this project, as
  `user:NAME` and `group:NAME` — which `jired status` reports and `jired push`
  sends back as members added and removed, merged and checked as
  `permission-scheme.toml` is. `jired push admin/roles.toml` sends it alone.
- **Permission schemes as objects.** `jired permission-schemes` lists them,
  marking the project's; `jired permission-scheme show` prints one;
  `create` makes one, empty or `--copy-of` another; `edit` renames one without
  touching its grants; `assign` gives a project another scheme, rewriting
  `permission-scheme.toml` in the workspace's own project; `delete` removes one.

### Changed

- `jired config add` checks a value as `jired config set` does, for a list
  setting with a fixed vocabulary: `admin.sync` takes only `roles`.

## [0.43.2] — 2026-12-02

Nothing in jired itself changed.

### Added

- **A plan for administering an instance**, in `docs/plan/`: what each
  deployment's API can do for users, groups, roles, permission schemes,
  screens and workflows, what was found by asking a live Data Center, and
  task lists for the parts that are ready to build. `admin-handoff.md` is
  where to start reading.
- **Two more of a Data Center's own API descriptions**, under
  `specs/datacenter/10.7.4/`: the workflow designer's and the project
  settings'. No command uses them yet.

## [0.43.1] — 2026-12-01

### Fixed

- **`status --json` lists each warning once.** Every warning appeared a
  second time, as a `file: message` string after the structured entry. In
  plain `status`, a warning that is about no one file no longer starts with
  a bare `: `.

## [0.43.0] — 2026-12-01

### Breaking

- **An edited `key:` or `id:` stops the push of that issue** (exit 2), naming
  the value to put back. Both identify the issue; the edit used to be ignored,
  and `jired doctor` would rename the file after the new key. `status` warns
  about it, and `doctor` now reports it instead of renaming.
- **A new line under `## Children` stops the push of that issue** (exit 2),
  and the line stays in the file. A line without a key asks for a new
  sub-task, which push cannot create yet; it used to be dropped without a
  word, taking your text with it. The hint names `jired create --parent`.
- **`fetch --updated-since` refuses a time it cannot read** (exit 2). See
  below for what it reads.
- **`fetch` or `pull` of issues none of which exist is exit 2**, naming them
  under `details.missing`. It used to report fetching nothing and exit 0.

### Fixed

- **`fetch --updated-since` understands the time it is given.** The value
  went into the Jira query as typed, and Jira Cloud answered a timestamp like
  `2026-12-01T00:00:00Z`, or `2h`, with no issues and no error. It now takes
  an ISO-8601 timestamp, a date or time on your own clock (`2026-12-01`,
  `2026-12-01 10:00`), or a time ago (`2h`, `30m`, `3d`, `1w`).
- **An issue named to `fetch` or `pull` is found straight after it was
  created.** Named issues are read by key rather than searched for: Jira's
  search catches up with a new issue only after a while, and Cloud answers a
  key it does not have with an empty result. A key that is not found is now a
  warning.
- **`init --url` takes the page you pasted.** A board or issue link such as
  `https://acme.atlassian.net/browse/PROJ-1` is cut to the site, where it used
  to fail with "answered with a web page". A Data Center context path such as
  `/jira` is kept. The host is lower-cased, so `ACME.atlassian.net` is no
  longer offered as a second Jira beside `acme.atlassian.net`.
- **An `http://` Cloud URL is used as `https://`.** jired used to send the
  credential over plain http, Jira Cloud answered with a redirect, and the
  failure was reported as a rejected token. A server that redirects elsewhere
  now gets a 401 that names the redirect and the URL to use instead of
  blaming the token. The exit code is still 3.
- **On Cloud, an epic is set through the parent.** An `epic:` edit is sent
  as `parent:`, and `create --epic` makes the issue under that epic; both
  used to be warned about or left out. `push --verify` no longer reports
  `epic` as wrong after a parent change that brought it along. Data Center,
  where the epic is the Epic Link field, is unchanged.
- **`set` splits a custom list field on commas.** `set --field
  customfield_… --value red,blue` sets two values on a multi-select, checkbox
  or labels field; it used to send one value `red,blue`, which Jira refused
  or, for labels, kept as one label with a comma in it. On Cloud, text set on
  a paragraph field is sent as formatted text, which Cloud requires.
- **`push --verify` no longer reports correct custom values as wrong.** A
  date-time Jira returns in your profile's time zone, and a cascading select
  Jira returns with its own ids added, are compared by what they say.
- **An unfinished create is reported by `doctor` as well**, which no longer
  renames its `NEW-` file away from it.

## [0.42.4] — 2026-12-01

### Fixed

- **An incremental fetch west of UTC no longer misses recent updates.** Jira
  reads the date in a JQL query in your profile's time zone, and jired wrote
  the last fetch's time in UTC. At UTC−8 the query started eight hours after
  the last fetch, so anything updated in those hours never arrived; east of
  UTC, every fetch re-read the last few hours. The time is now written in the
  zone Jira shows your timestamps in. If a fetch may have missed updates,
  `jired fetch --full` reads everything again.

## [0.42.3] — 2026-12-01

### Fixed

- **A create that was interrupted is no longer created a second time.** When
  a push stopped after Jira had made the issue but before its file was
  rewritten, a following `pull` wrote the issue a second file, and the
  `NEW-` file left behind was treated as a new issue for the next push to
  create again. `pull` now leaves such an issue alone and warns, `status`
  says the create is unfinished, and `push` (or `push --resume`) finishes it
  from its file. A file being renamed also gets its new text before its new
  name, so an interruption can no longer leave a file whose name and
  `key:` disagree.

## [0.42.2] — 2026-12-01

### Fixed

- **`fetch --updated-since` no longer marks the rest of the project deleted.**
  Every issue the fetch did not read was recorded as gone from the server, so
  `status` and `clean` listed its file as removable. A workspace a fetch like
  that already marked recovers with `jired fetch --full`.

## [0.42.1] — 2026-12-01

### Fixed

- **`story_points` is the field the board estimates with.** A Cloud site with
  both project styles has two story-point fields, `Story Points` and `Story
  point estimate`, and jired took whichever Jira listed first. A board's
  estimate could come back under `custom:` with no `story_points:`, an edit
  could go to the field the project does not use, and an edit to a file
  carrying both could clear the board's estimate on the server. Both fields
  are now `story_points:`, never `custom:`. The value is read from the one
  that holds it, and a push writes the one the issue's screen carries. A copy
  an earlier version left under `custom:` is not sent; `jired doctor` takes it
  out. `set --field customfield_…` naming either field writes
  `story_points:`.

## [0.42.0] — 2026-12-01

### Added

- **The project's permission scheme as a file.** A pull of the whole project
  writes `permission-scheme.toml` beside the issues: every project permission
  and who holds it, one holder per line.

  ```toml
  # Edit Issues
  EDIT_ISSUES = [
      "group:dc-ops",
      "projectRole:Developers",
      "reporter",
  ]
  ```

  Add a holder to grant a permission, remove one to revoke it, and
  `KEY = []` leaves it to nobody. `jired status` lists the grants added and
  removed. `jired push permission-scheme.toml --dry-run` prints the calls,
  `jired push permission-scheme.toml` sends the scheme alone, and
  `jired push` with no issue sends it after the issues. `--push` on other
  commands never sends it.
- **Checked before it is sent, read back after.** Every added grant is
  checked against the server first: the permission exists, and so does the
  role, group or user. A problem is exit 2 with nothing sent. Deleting a
  permission's line is refused instead of being read as revoking it from
  everyone. Grants go out before revokes, so swapping administrators never
  leaves a project with none. A grant the server answered but did not keep is
  exit 10.
- **Grants merge, never conflict.** A pull brings the server's grants and
  revokes in beside your edits. A push refused because someone changed the
  scheme since your last pull (exit 5) goes through after `jired pull`, or
  with `--force` on top of their change.
- Reading a scheme needs project or Jira administration, and changing one
  needs Jira administration. A pull from an account without either works as
  before, without the file. `jired config set permissions.sync false` keeps
  the file out of a workspace. A scheme is often shared, and every project
  that uses it changes with it.
- `--json`: `permission_scheme` on `fetch`, `pull`, `push` and `status`.

## [0.41.2] — 2026-12-01

### Added

- **Prebuilt binaries.** Every release now carries an archive for Linux
  (x86_64 and arm64, glibc or a static musl build), macOS (Intel and Apple
  silicon) and Windows, each with a `.sha256` beside it, and
  `brew install hxmn/taps/jired` installs it with its shell completions.
  Nothing in jired itself changed.

## [0.41.1] — 2026-12-01

### Changed

- Nothing in jired itself: each version pushed to `main` gets its tag again,
  `v0.41.1` the first since `v0.39.21`, and a GitHub release whose notes are
  its section of this file. Dependabot no longer proposes dependency updates.

## [0.41.0] — 2026-11-30

### Added

- **Attachless workspaces.** `attachments.mode = attachless` keeps attachment
  metadata only: a pull makes no attachment request and writes no hidden
  folder and no `.jiredstub`. What each issue has is still in its
  `## Attachments` section and in `jired attachments list`, and content
  arrives only when asked for. `jired init --attachless` sets it before the
  first pull; `jired config set attachments.mode attachless` changes an
  existing workspace. The default stays `lazy`, which behaves as before, and
  the issue files are the same bytes in both modes, so switching leaves every
  issue clean.
- **`jired attachments pull ISSUE --name FILE`** fetches one file, by name
  or by attachment id; `--name` repeats. `--all` asks for the whole workspace,
  and `--dry-run` says what would be fetched and how much, offline. In an
  attachless workspace a bare `jired attachments pull` is exit 2 naming both
  forms; in a lazy one it still means every missing file.
- **`jired attachments prune [ISSUES…|--all]`** frees downloaded content. A
  file is removed only when its bytes hash to what jired fetched or sent;
  a staged upload, a copy you changed and a file it cannot check are kept and
  listed with the reason. It lists before it asks; `--dry-run` stops there,
  and a non-interactive run needs `--yes`. In a lazy workspace a stub takes
  the file's place.
- **`jired doctor` brings attachment folders into line with the mode**:
  removing stubs in an attachless workspace, writing them in a lazy one.
  Content is never touched.
- `jired attachments list --json` carries each attachment's `author`,
  `created` and `file`, the content's path in the workspace or `null`, and
  the human output tells a stub from content that is simply not here.
  `jired attachments pull --json` carries `file` on each download, and
  `dry_run`.

## [0.40.1] — 2026-11-30

### Fixed

- **An attachment deleted in Jira is no longer uploaded back.** Once Jira
  dropped an attachment jired had downloaded, the copy in the issue's folder
  read as a file you had added: `pull` reported the issue as locally edited
  and the next `push` uploaded it again. That copy is now removed by the
  pull, and between a `fetch` and that pull it is not offered for upload. The
  same holds for a file jired uploaded itself. A copy you changed is kept,
  and offered for upload as any file you add is.
- **The stub of a deleted attachment goes**, and with it a folder that held
  nothing else.

## [0.40.0] — 2026-11-30

### Added

- `jired pull` names each issue by its summary beside its key, on every line
  that lists one — new, updated, gone, conflicting, decided and failed:

  ```
    new       PROJ-150  Rotate IdP certificate
    updated   PROJ-142  Fix login flow
                status             In Progress → In Review
  ```

  The keys are padded so the summaries start in one column. `--json` carries
  it as `summary` on each entry of `created`, `updated`, `deleted`,
  `conflicts`, `decided` and `failed`. It is the server's summary as of the
  pull, so an issue renamed there goes by its new name; `null` for an issue
  whose snapshot holds none.

### Changed

- A failed issue's error is on the line beneath it in `jired pull`'s output,
  as a field's change is, rather than after the key, where it would have run
  on from the summary.

## [0.39.23] — 2026-11-30

### Fixed

- An encrypted credential whose stored nonce is not the length the cipher
  takes — the `kdf` line of `credentials.toml` cut short or edited by hand — is
  reported as damaged, with exit 3 and the hint to run `jired init --force`.
  Before, jired panicked on it.

### Changed

- The dependencies Dependabot proposed are taken: comrak 1.2, rusqlite 0.43,
  rand 0.10, sha2 0.11, chacha20poly1305 0.11, scrypt 0.12 and dirs 7, and for
  the tests jsonschema 0.63, rexpect 0.7 and nix 0.32. A credential stored by
  an earlier version opens as before, and files, hashes and the config
  directory are where and what they were.
- With comrak 1.2, a long run of `~` in an issue no longer takes time that
  grows with its square to read, and lists nested more than about fifty levels
  deep have their deeper markers read as text.

## [0.39.22] — 2026-11-30

### Changed

- Nothing in jired itself: the GitHub Actions workflow is removed. No hosted
  CI tests a push on Linux, macOS and Windows any more, and none tags each
  version, so `v0.39.21` is the last tag made that way. `make ci` runs the
  tests, the lints and the audit on your own machine.

## [0.39.21] — 2026-11-28

### Changed

- Nothing in jired's behaviour: the plan gains M7, verifying jired against a
  real Jira Cloud site, which it has so far only been tested against fixtures
  written by hand.

## [0.39.20] — 2026-11-28

### Changed

- Nothing in jired's behaviour: the sync engine's reports are drawn by the
  command line rather than by the engine.

## [0.39.19] — 2026-11-28

### Fixed

- A board, sprint, version or project that the server sends in a shape jired
  cannot read is now left out with a warning that names it and says why.
  Before, it was silently missing from `jired list`, `jired sprint` and
  `jired release`.

## [0.39.18] — 2026-11-28

### Changed

- Nothing in jired's behaviour: 0.39.17's changelog named the wrong commands.

## [0.39.17] — 2026-11-28

### Changed

- `jired pull` and `jired init` no longer render the agent instructions
  document to throw it away: `pull` did it on naming the local edits
  `--strategy theirs` would discard and again on its closing workspace state,
  and `init` on its own.
- Otherwise nothing in jired's behaviour: the sync engine is driven through
  options of its own instead of the command line's, and the module layering is
  checked by a test.

## [0.39.16] — 2026-11-27

### Changed

- Nothing in jired's behaviour: the Jira client is one type for both
  deployments, and its interface is split by what each part of Jira serves.

## [0.39.15] — 2026-11-27

### Fixed

- On Data Center, an issue with more worklogs than a search embeds had the
  rest read with paging parameters the server's description does not declare;
  they are now read in the one call that route answers with all of them.

## [0.39.14] — 2026-11-27

### Changed

- Nothing in jired's behaviour: its interactive screens and prompts are now
  tested on a real terminal.

## [0.39.13] — 2026-11-27

### Changed

- Nothing in jired's behaviour: the rules behind `sprint`, `release` and
  `filter` moved out of their command handlers.

## [0.39.12] — 2026-11-27

### Changed

- Nothing in jired's behaviour: the interactive form screens share one
  controller for their keys.

## [0.39.11] — 2026-11-27

### Changed

- **`fetch` writes each page of issues in one commit** rather than several
  per issue, so a large first fetch spends less time on the database, and an
  interrupted one never keeps half a page.

## [0.39.10] — 2026-11-27

### Changed

- Nothing in jired's behaviour: internal clean-up of how a push tracks its
  operations and how commands reach the server.

## [0.39.9] — 2026-11-27

### Fixed

- **An attachment deleted in Jira is forgotten.** `pull` kept trying to
  download it, and a file of the same name added locally was never offered
  for upload.
- **A newly created issue keeps its history.** After `push` gave a `NEW-`
  issue its real key, its change log and cached transitions stayed under the
  temporary key.

## [0.39.8] — 2026-11-27

### Changed

- **`fetch` and `pull` are faster on issues with many comments or web
  links.** The extra requests for each issue now run a few at a time rather
  than one after another, within the same request rate as before.

## [0.39.7] — 2026-11-27

### Changed

- The exit-code table in the agent docs `jired init-agents` writes is
  generated from jired's own definitions; code 10 now reads "or a change it
  accepted and did not apply", as the README does. `jired status` reports
  existing docs as stale until `jired init-agents` rewrites them.

## [0.39.6] — 2026-11-27

### Changed

- Nothing in jired itself: fewer dependencies are built, and none of the
  test tooling compiles C any more.

## [0.39.5] — 2026-11-27

### Fixed

- **Credential handling is tighter.** The encryption key and the request
  header built from your token are wiped from memory after use; a
  `credentials.toml` edited to demand absurd key-derivation work is refused
  rather than run; two `jired init`s at once no longer drop one of their
  entries from the shared `credentials.toml`. On Windows, where jired sets
  no file permissions of its own, the security notes now say so.

## [0.39.4] — 2026-11-27

### Fixed

- **Two read-only regions in one text can no longer be mixed up.** Their
  short ids could clash in a long description, and the second region was
  then sent back with the first one's content.

## [0.39.3] — 2026-11-27

### Fixed

- **Pasting into an interactive screen no longer submits it.** A line break
  in pasted text acted as Enter, so a form ended with half the paste — and
  `sprint add` created a sprint named after the first line — while the rest
  spilled into the shell. A paste is now typed into the field you are in,
  line breaks as spaces, except in a description, which keeps them.

## [0.39.2] — 2026-11-27

### Changed

- Nothing in jired itself: CI pins its actions by commit, checks the
  declared minimum Rust version (1.89) and the API docs, and tags each
  release.

## [0.39.1] — 2026-11-27

### Fixed

- **Bold, italic or struck-through text that is just `*`, `_` or `-` keeps
  its mark on Data Center**; it came back as plain text after any edit.

## [0.39.0] — 2026-11-27

### Added

- **An interrupted `fetch` goes on from where it stopped.** Each page of
  issues is stored as it arrives; after a network failure, the next fetch
  asks only for what it had not reached, and reports `"resumed": true`. A
  first fetch of a large project no longer starts over, or holds the whole
  project in memory.

## [0.38.1] — 2026-11-27

### Fixed

- **Dependencies with security fixes.** rustls, tokio, url and cookie are at
  the releases that fix their published advisories, and the bundled SQLite
  is the one that fixes CVE-2026-119375.

## [0.38.0] — 2026-11-27

### Breaking

- **`JIRED_FIXTURES` does nothing in an installed `jired`.** It replaced the
  server with a recorded fixture directory in every build, so a stray value
  in a shell made `init` and `push` report success against nothing. It now
  works only in a build with the `fixtures` feature, as the test suite uses;
  `jired-record` is built only with it too.

## [0.37.1] — 2026-11-27

### Fixed

- **Ctrl-C at the token prompt no longer leaves your terminal without
  echo**, and on Windows the token you type or paste is now hidden too, as
  the prompt says it is.

## [0.37.0] — 2026-11-27

### Breaking

- **A yes-or-no setting that is neither is an error** (exit 2). A value such
  as `JIRED_NO_INPUT=ture` used to be read as "no" without a word. `true`,
  `false`, `yes`, `no`, `on`, `off`, `1` and `0` are accepted.

### Fixed

- **A config file with a syntax error no longer locks you out of fixing
  it.** `config edit`, `config path` and `doctor` now run, reading the
  broken file as empty and saying so; `doctor` reports it as the config
  problem. A broken global config used to stop every command everywhere.
- **`config set` no longer crashes** when a parent of the key is already set
  to a plain value; it says which one is in the way.
- **A setting jired does not know is warned about** — a typo such as
  `[tsl]` used to be accepted and ignored.

## [0.36.0] — 2026-11-27

### Breaking

- **`--config PATH` is read inside a workspace, above its own config.** It
  was silently ignored there and stood in for the workspace's file outside
  one. A value it supplies now reports its source as `extra-config` rather
  than `local-config`.

## [0.35.0] — 2026-11-27

### Breaking

- **A database error is exit 9 only when the database is damaged.** Any
  other SQLite failure is now a generic error, exit 1; "corrupt state" sent
  people to delete a database that was fine.

### Fixed

- **A `--json` error says what went wrong.** A file that could not be
  written, or a database that failed, came out as `"i/o error"` or
  `"database error"` and nothing more. The message now includes the cause,
  as on a terminal, and `details.cause` carries it alone; `init-agents`
  names the file it could not write.

## [0.34.1] — 2026-11-27

### Fixed

- **`--json` documents match their published schemas.** A warning folded
  into an error document, or into `status` where warnings are objects, broke
  the schema an agent validates against; `config path`/`config edit` lacked
  a required field; a declined `push` returned a document missing most of
  what `jired/push/1` requires. Every schema now declares `warnings`,
  `status` lists every warning as an object with a `message`, and a declined
  push returns its full plan with `"cancelled": true`.

## [0.34.0] — 2026-11-27

### Added

- **`jired schema NAME --json`** returns `jired/schema/1`, the schema under
  `document`; it printed nothing before. `jired schema --json` is
  `jired/schemas/1` through the same path as every other document, so
  `--fields` works on it.
- **`jired init-agents --print --json`** returns what it would write, by
  path, under `printed`.

### Fixed

- **`--quiet` no longer hides what a reading command was run for.**
  `jired schema push -q` printed nothing; `show`, `list`, `search`, `log`,
  `status`, `schema` and the other commands that only read now print their
  answer under `--quiet`, which drops only narration and progress.

## [0.33.1] — 2026-11-27

### Fixed

- **With `--json`, stderr carries only the structured error.** A mistyped
  flag printed clap's text instead of a `jired/error/1`, a retry warning or
  another log line could appear on stderr beside a successful result, and a
  crash printed a Rust panic and exited 101. Warnings now go into the
  document's `warnings`; a bad flag and a crash are `jired/error/1` like any
  other error, the crash with exit 1. `-v` and `JIRED_LOG` still log to
  stderr.

## [0.33.0] — 2026-11-27

### Breaking

- **Exit codes for throttling and conflicts.** A request Jira kept
  answering with 429 is now a network error (exit 4, with a hint to wait),
  and a 409 is a conflict (exit 5); both were exit 1.

### Fixed

- **A login page in front of Jira is reported as one.** A web page where the
  API should have answered was "malformed JSON"; it is now an authentication
  error that says a sign-in page is in the way.
- **Downloads, uploads and document fetches ride out throttling** the way
  other requests do, instead of failing on the first 429 or 503.
- **Large attachments transfer.** The one-minute limit applied to the whole
  transfer; it now applies to each wait for data.
- A missing sprint, filter or version no longer says "the issue may not
  exist".

## [0.32.0] — 2026-11-27

### Breaking

- **`report time` counts days in your timezone.** Its columns were UTC days,
  so an evening's work west of UTC showed under the next day. `since` and
  `until` in `--json` are now your local midnights, still written as UTC
  instants.

### Fixed

- **`report time` counts booked time as Jira does.** An entry was read from
  its text with an 8-hour day, so on an instance with a shorter day `1d 30m`
  was counted too long; Jira's own seconds are used now. Time not pushed yet
  is still read from its text, and `1.5h` is understood.

## [0.31.8] — 2026-11-27

### Fixed

- **`status` and `push` no longer crash on a read-only region with a
  no-break space on a line of its own.** Inside a list or a quote, such a
  region panicked the check for edited regions with exit 101.

## [0.31.7] — 2026-11-27

### Fixed

- **What you type in angle brackets reaches Jira.** `http://<host>:<port>`
  went as `http://:`, `Vec<String>` as `Vec`, and an HTML block such as
  `<details>` vanished. They are sent as the text they are. A link whose
  address contains `&amp;` keeps it.
- **A task item with a list or a second paragraph under it is not sent
  short.** Only its first line was sent, and a plain item in a task list
  became a task; `push` now stops that issue (exit 6) and names it, and
  `--allow-lossy` sends it anyway.

## [0.31.6] — 2026-11-27

### Fixed

- **A read-only region copied into another text is refused rather than
  lost.** Quoting a panel from the description into a new comment, for
  instance, sent the comment without it, text and all. `push` now stops
  that issue (exit 2) and says which text holds a region that is not its
  own.
- **Region markers shown inside code stay as written.** A code block or
  code span showing `<!--jired:raw:…-->` went back to Jira with an internal
  placeholder in its place.

## [0.31.5] — 2026-11-27

### Fixed

- **Moving a sub-task to another parent works on Data Center.** The Move
  wizard's form was posted to a malformed address — the configured URL with
  the form's relative action glued on — so it failed with a DNS error or a
  404. It is now posted beside the page it came from, and a form that points
  at another site is refused.

## [0.31.4] — 2026-11-27

### Fixed

- **A long non-ASCII summary no longer stops `pull`.** File names were cut
  at 120 characters, which a summary in Chinese or Japanese can fit inside
  while going past the 255 bytes most filesystems allow; the write failed,
  and every issue after it was never written again. Names are now also
  capped at 200 bytes, and an existing file whose name is longer is renamed
  on its next write.
- **An issue whose file cannot be written fails alone in `pull`**, listed
  under `failed` with the error, and the rest are written.

## [0.31.3] — 2026-11-27

### Fixed

- **Two `jired` processes can no longer hold one workspace at once.**
  Releasing the workspace lock removed `.jired/lock`, so a process already
  waiting on the old file and one starting fresh could both get the lock.
  The file now stays in place.

## [0.31.2] — 2026-11-27

### Fixed

- **Regrouping no longer deletes your files.** `by-parent/`, `sprints/` and
  `boards/` were deleted whole and rebuilt on every pull and push, taking
  anything else in them along: notes of your own, or an edit your editor
  saved in place of a link. Only the links jired made are replaced now;
  anything else is left where it is and named in a warning.

## [0.31.1] — 2026-11-27

### Fixed

- **A closed pipe no longer hides a failure.** With `jired push | head` or
  `| grep -q`, once the reader stopped reading, jired exited 0 and said
  nothing, even when an issue failed after that point; `diff --exit-code`
  exited 0 with changes to report. Only the output that would have gone to
  the closed pipe is dropped now. The exit code and any error on stderr are
  the command's own.
- **Bold text that starts like a nested list marker stays bold on Data
  Center.** `*# 0*` went to Jira as literal text.

## [0.31.0] — 2026-11-27

### Breaking

- **Data Center markup that would come back changed is read-only.** Editing
  one word of a description rewrote parts jired had misread: a `{code}`
  block's title, a `{color}` span at the start of a line (split into its own
  paragraph), a `{code}` in the middle of a sentence (its braces escaped), a
  table row mixing header and plain cells, a list inside a table cell. Each
  now comes into the file as a read-only region and goes back as it came,
  and the issue reads `lossy: true`.
- **A `{code}` block that names no language is ```` ```java ````** in the
  file, which is how Jira draws it; it went back as `{noformat}` before.

## [0.30.0] — 2026-11-27

### Breaking

- **Cloud content the file cannot hold is read-only rather than reshaped.**
  A paragraph or heading with alignment or indentation, and a table with
  merged or coloured cells, a header column, numbered rows, or a cell of
  more than one paragraph, now come into the file as read-only regions, and
  the issue reads `lossy: true`. Before, any edit to the description pushed
  them back flattened: the alignment gone, merged cells split, a cell's
  paragraphs and lists run into one line. Plain tables are editable as
  before; their column widths are reset by an edit.

### Fixed

- **A task list written on Cloud carries the ids ADF requires** for the list
  and each item.

## [0.29.0] — 2026-11-27

### Breaking

- **On Cloud, `search` and `fetch` use `POST /rest/api/3/search/jql`.**
  Atlassian is withdrawing the search jired used before; where it is gone,
  every fetch, pull and search failed. The new one does not say how many
  issues match, so on Cloud `search --json`'s `total` counts the issues read,
  plus one while more remain, and is exact only once all are read;
  `search --count` and the match count `filter create` reports are
  Atlassian's approximate count. Data Center is unchanged.

## [0.28.12] — 2026-11-27

### Fixed

- **An attachment is always written inside its issue's folder.** Its name
  came from the server as it was, and a name holding `../` or starting with
  `/` was written wherever it pointed. Path separators in an attachment's
  name now become `_`, and an issue whose key is not a Jira key is refused.

## [0.28.11] — 2026-11-27

### Fixed

- **Your token is sent only to your Jira.** It went with every request
  jired made, including downloads from whatever URL an attachment named and
  a form action the server's page gave, so another host, or plain `http://`
  for an `https://` server, received it too. A request anywhere but the
  configured server's scheme, host and port now goes without it.
- **`init` warns when the server is plain `http://`**, unless it is this
  machine: every request would carry the token unencrypted.

## [0.28.10] — 2026-11-27

### Fixed

- **A file jired writes is never left half written.** Issue files,
  attachments, config and the credentials file were truncated and then
  written, so a crash, a killed `jired` or a full disk part way through
  could cut an issue file holding unpushed edits short, or leave an
  attachment truncated and counted as downloaded. Each is now written to a
  hidden file beside it and renamed into place, and the credentials file is
  created readable by you alone rather than restricted after the write.

## [0.28.9] — 2026-11-27

### Fixed

- **Deleting `state.db` no longer costs your edits or your new issues.**
  After `rm .jired/state.db && jired fetch`, the next `pull` wrote every file
  fresh from the server, replacing anything edited since the last sync. A
  file that was edited is now a conflict, kept with `--strategy ours` and
  replaced with `--strategy theirs`; files nobody touched are written as
  before. Issues created with `jired create` and not yet pushed come back
  from their `NEW-` files instead of vanishing from `status` and `push`.
- `jired.content_hash` in a file is now the hash of the server's copy it
  was written from, so a file a merge kept a local value in reads as edited.

## [0.28.8] — 2026-11-27

### Fixed

- **A fetch that comes back incomplete does not mark issues deleted.** When
  the server returned fewer issues per page than jired asked for, or a
  response broke off part way, a full fetch stopped early and marked
  everything it had not reached as deleted on the server; `pull` reported
  them gone and `jired clean` offered to remove them. Pages are now read
  until the server's total, and a search or a response that ends short is
  an error.

## [0.28.7] — 2026-11-27

### Fixed

- **Pulling one issue does not hide edits to the others.** `pull PROJ-1`
  moved the point later pulls fetch from, so another person's edit to
  PROJ-7 made before it never came in, push refused PROJ-7 as stale, and
  only `pull --full` recovered. Only a fetch of the whole project moves that
  point now, and an issue named by key is always fetched, however long ago
  it changed. `status`'s `last_fetch_at` is therefore when the whole project
  was last fetched.
- **A full fetch of a sprint or a board does not mark the rest of the
  project deleted.**

## [0.28.6] — 2026-11-27

### Fixed

- **An issue whose create was never answered is not created twice.** When
  the answer to a create was lost (a timeout, a proxy's 502) or `jired`
  stopped before it came, the next push created the issue again. It now
  looks first for an issue you made in the project since then with the same
  summary, and finishes that one; when several match, it stops that issue
  and names them.
- **An issue created by a push that then failed is finished by the next
  one.** If the read-back after a create failed, the file stayed
  `NEW-….md`, nothing listed it, and a later pull wrote the issue a second
  file. The next push now renames it to the real key, keeps what had not yet
  reached the server (status, sprint, checklist, links) and sends that as an
  ordinary edit.

## [0.28.5] — 2026-11-27

### Fixed

- **A comment or worklog is not posted twice after a push that failed part
  way.** When a later operation on the issue failed, the re-read after the
  push failed, or the push was interrupted, the file still had `### [new]`
  for an entry Jira already held: the pull that followed kept both copies,
  and the next push, or `push --force`, posted it again. Each comment and
  worklog now gets its server id in the file (`### [c-10900]`,
  `### [w-10500]`) the moment it is made, and nothing else in the file is
  rewritten until the issue has gone out.

## [0.28.4] — 2026-11-27

### Fixed

- **A request that adds something is sent once.** When Jira was slow, or a
  proxy answered 502–504, jired sent the request again up to five times,
  whatever it did: an issue was created twice, a comment posted twice, time
  booked twice. Creating an issue, a comment, a worklog, a link, a sprint or
  a version, and a transition, are now retried only when the server cannot
  have acted on them (it was unreachable, or answered 429). Otherwise the
  error says the outcome is unknown (`details.outcome` in `--json`) and to
  check the issue before trying again. Reads, searches, moves to a sprint and
  watches are retried as before.

## [0.28.3] — 2026-11-27

### Fixed

- **Two edits to the same paragraph conflict, even when one sits inside the
  other.** When `pull --strategy merge` met a local rewrite of several lines
  and a server change to one of them, or the other way round, it merged them
  without markers, and lines one side had deleted came back; the next push
  sent that text. Such edits are now a conflict, as overlapping edits already
  were when they started on the same line.

## [0.28.2] — 2026-11-27

### Fixed

- **A heading named like a section of the file stays in the text.** A Jira
  heading called `Attachments`, `Comments`, `Description` or another of the
  file's own section names ended the description at that heading, and the
  next push sent it without the rest. It is now written `## Attachments ##`;
  Markdown reads the same heading, and the file does not take it for a
  section. A file pulled earlier is rewritten the next time its issue changes
  on the server.

## [0.28.1] — 2026-11-27

### Fixed

- **A code block that holds a fence line stays one code block.** Code with
  a ```` ``` ```` line in it is written inside a wider fence, but reading the
  file closed it at that line, so what followed was taken for the file's own
  structure: a `### [new]` heading in another person's code block became a
  new comment that `push` would post under your name, and a description was
  cut short at the inner fence. A fence now closes only on a run of the same
  character at least as long.

## [0.28.0] — 2026-11-22

### Added

- **An issue that cannot be converted fails alone in `pull`.** It is listed
  under `failed` with the error, its file is left as it was, and the next
  pull tries it again; every other issue is pulled, and the exit code is 1.
  One such description used to stop the whole pull with exit 101, and an
  issue new to the workspace that held one could never be pulled, nor
  anything named alongside it.

### Fixed

- **A wiki table whose cells start with a non-ASCII character is a table.**
  `||Имя||Тип||` panicked every `pull` and `doctor` in the workspace.
- **`doctor` repairs the files it can** when one issue cannot be converted,
  and names that one as its problem; it used to stop, so files written by an
  older jired kept Rank and the other computed fields.
- **A computed field left in an old file is not a change.** `diff` listed a
  stale Rank as sendable once anything else in the file was edited; `push`
  never sent it, and still says so in a warning.
- **`pull` does not convert an issue level with the server**, so a
  description it cannot read stops nothing until that issue moves.
- **Jira's braced marks and padded code spans are read as marks and code.**
  `run{{{}make build{}}}` came into the file as `` `{}make build{`} ``,
  `a{*}b{*}c` as `a{**}b{**}c`, `{_}x{_}` as a read-only macro. A mark inside
  a word is now also sent in that braced form, where it used to reach Jira as
  literal stars.
- **A warning is in the JSON once.** Every warning `push --json` gave was
  listed twice.
- A conversion that panics in any command is an error naming the issue and
  the place, not a crash.

## [0.27.1] — 2026-11-15

### Fixed

- **A change in the same second as the last sync is pulled.** Whether the
  server had moved on was decided by `updated` to the second, so an
  attachment upload and an edit straight after it read as one write: `pull`
  reported nothing changed and left the file behind the server. Jira's own
  milliseconds in the payload now settle a tie.
- **`push --verify` compares what a description says, not its spelling.** A
  description the server held exactly as asked failed with exit 10 because
  the file had `~x~` or `_x_` where the read-back has `~~x~~` or `*x*`.
- **An attachment link stays one link when the folder name has spaces or
  brackets.** `## Attachments` wrote the path bare, so a summary like
  `Scratch (safe to delete)` broke the link; such a path is now written in
  `<…>`.
- **`--` is sent as written** on a line that also has a strikethrough, so
  Jira still draws it as a dash.

## [0.27.0] — 2026-11-15

### Breaking

- **`config add`/`remove ignored_custom_fields` rewrite the issue files.** In
  a workspace they now take the field out of every file that carries it, or
  put it back, which is the repair `jired doctor` used to be needed for, and
  list the files under `rewritten`. A `--global` change still leaves that to
  `jired doctor` in each workspace.
- **Text that is literal in the file is sent to Data Center as literal text.**
  A `+`, `-`, `^`, `~`, `*`, `_`, `??` or `!` that wiki markup would pair into
  formatting is sent with a backslash: `a +b+ c` used to go out as an
  underline, `-x-` as a strikethrough, `!name.png!` as an embedded image. A
  delimiter with nothing to pair with, a hyphen in a word and `--` are sent as
  written. In a table cell `|` is escaped too.
- **Jira's underline, superscript, subscript and citation come back as
  read-only regions** (`+x+`, `^x^`, `~x~`, `??x??`), like the panels and
  colours before them: read as text, the escaping above would have turned
  them into literal characters on the next push. An issue that has one now
  reads `lossy: true`.
- **`jired/show/1` no longer requires `key` at the top level**: given several
  issues, they are listed under `issues` instead.

### Added

- **Images and attachment links point into the attachment folder.** An
  embedded `!shot.png!` is written in the file as
  `![](<.PROJ-7. Summary/shot.png>)`, so it shows in a Markdown viewer, and
  `[^logs.zip]` as a link to the file there; both go back as Jira wrote them,
  whichever attachment folder the path names. An image with parameters is kept
  as a read-only region.
- **Fields Jira computes stay out of the issue files**: the development panel,
  Rank, time in status, date of first response and SLAs, recognised by their
  type rather than their id. A file written by an older jired keeps them until
  `jired doctor`.
- **`pull` warns about a custom field that changed in every issue it
  updated** (three or more), and names the `config add` that keeps it out.
- **`push --show-body`** prints each planned description, comment and worklog
  note as it will be sent — wiki markup on Data Center, ADF on Cloud.
- **`show` takes several issues, and `--section description,comments,…`**
  prints only those parts of each, as the file has them; the JSON adds their
  text under `sections`.
- **`diff --stat` names what changed**, `summary, Description, +50 -7`, and
  counts sections apart from fields; `jired/diff/1` has `stat.sections`.

### Fixed

- **A backslash before a letter survives a pull.** A description holding
  `\n` pasted from JSON came into the file as `n`, reported clean and not
  lossy, so the next edit pushed it without the backslash.
- **A bare link keeps its text.** `[https://host/x]` came into the file as
  `[](https://host/x)`, which shows nothing; it is `<https://host/x>` now.
- **A change between two long values shows where they differ.** The
  development-summary field read `{summaryBean=com.atlassian.jira…` on both
  sides of every pull.
- **A `!` written before a link stays text**, rather than making the link an
  image.
- **Issue keys are read the same way on both sides.** The Markdown reader took
  a one-letter project (`A-1`) or a key after a `/` for a key and found keys
  across a backslash escape; the wiki reader did not, and an untouched Data
  Center description could change between pull and push.

### Documentation

- **The generated agent docs have a "Markup conversion" section**: what each
  Markdown construct is sent as on Data Center, what is escaped, what comes
  back read-only, and how to preview the wire text.

## [0.26.1] — 2026-11-12

### Fixed

- **A link heading whose text holds a bracket stays in the comment it is in.**
  A comment or worklog body with a heading such as `### [a\]b](https://…)` —
  a link whose text contains a `]`, which Markdown writes escaped — was cut
  off at that heading: it was read as the `### [c-1]` marker of a new entry,
  and the comment above it kept an empty body that a push would have sent
  back. The marker's closing bracket is now the first one that is not escaped.

### Documentation

- **The README opens with what jired does**: a terminal session of the whole
  cycle, a diagram of where the snapshot and the files sit, the reasons to
  use it, and a contents list. The reference below it is the same, less three
  commands the table listed twice.

## [0.26.0] — 2026-11-11

### Breaking

- **Two boards with the same name get a folder each, `boards/<name> (<id>)/`.**
  Jira names a project's boards after the project, so `DELTA board` is often
  two boards, and they shared `boards/DELTA board/`. A board whose name is its
  own keeps its plain folder.

### Added

- **`jired init` takes the server from the workspaces beside `--dir`.** With no
  `--url`, the directories next to the new one are read: when they all name
  one server it is used, with the deployment, sign-in method and account they
  agree on, so the credential already stored for it is found too. Adding a
  project is `jired init --dir ../DELTA --project DELTA --no-input`. Several
  servers there is exit 7 listing each one, and the workspaces using it, under
  `details.servers`; interactively they are offered as a list. A flag, the
  environment or a config file still wins.
- **`init` and `pull` end with the workspace state.** In place of "next: jired
  status", the output ends the way `status` does: `nothing to push, no
  conflicts`, or the staged, dirty and conflicted lists. `jired/init/1` and
  `jired/pull/1` carry the same lists in a new `state` object, with `clean`
  for the one-word answer. A pull leaves it out after `--dry-run` and when it
  reported conflicts of its own.
- **`init -h` says what is filled in when left out** (`--dir` created; `--url`,
  `--deployment`, `--auth`, `--email`, `--token` worked out) and shows a call
  that needs no prompts.
- **`diff` lists a card moved between board columns** as a `status` row with
  `"origin": "board-move"`, so it no longer says "no differences" while
  `status` lists a staged transition. `diff --exit-code` counts it.
- **`status` says how to drop a staged transition:** set `status:` back, or
  move the link back (`jired doctor --regroup` puts every card back).

### Fixed

- **A fresh pull stages no board moves.** Two boards sharing a folder judged
  each other's cards, so `status` reported `Backlog → Backlog (board-move)`
  for every card one board maps to a status the other board's same-named
  column does not hold, and `push` would have sent those transitions. A move
  to the status the issue already has is never staged now, and columns whose
  names come out as one folder are judged together.
- **A failed `init` leaves the directory as it found it.** It used to make
  `.jired/` first, so an exit-7 run for a missing URL left `.jired/logs` and
  `.jired/templates`, and later commands took the directory for a workspace.
  The sign-in comes first now, and a failure after it removes `.jired/`, or
  `--dir` when the run created it.

## [0.25.0] — 2026-11-02

### Breaking

- **`jired pull ISSUES…` writes only the issues named.** The keys bounded the
  fetch but not the merge, so every issue an earlier fetch or push had left
  behind was written too: `pull TSK-793` reported eighteen others as updated.
  A plain `jired pull` still writes everything that is behind.
- **A worklog change in `pull`'s `changes` is counted like a comment change:**
  `added`, `removed`, and `to: "N edited"`, in place of `from`/`to` entry
  counts. A corrected entry used to read `10 entries → 10 entries`.
- **A custom checklist status is written in the plugin's own spelling,
  `- [IN QA] Title`, instead of refusing the section.** Read off the text field
  it used to land in the item's title; now it is the item's status, in
  backticks like `IN PROGRESS`. A name the instance does not have is dropped by
  the plugin, and push's re-read reports that as a failed `update_checklist`.

### Fixed

- **Checklist text that starts in brackets keeps them.** Smart Checklist reads a
  bare `[…]` ahead of an item's text as a custom status name, so `- [ ]
  [03.11 18:00] Check the release` reached the server as `Check the release`,
  push failed waiting for a checklist that never matched, and the next pull
  met the plugin's copy as a conflict. A leading `[…]` is now sent escaped,
  `\[03.11 18:00\]` — the vendor's documented spelling — and `\[`/`\]` read
  back as plain brackets rather than with the backslashes showing.
- **A checklist conflict records what each side holds.** No marker can stand in
  a checklist, and the record held three nulls, so `resolve --list` had nothing
  to show. The checklist, children, preamble and extra sections are now
  recorded as the file spells them.
- **Conflict records with no local edits behind them are cleared by the next
  pull.** Versions before 0.21.0 conflicted on `links:` and recorded every
  conflict without values; those records stood in `status` over files with no
  markers, since nothing cleared them. An issue whose file equals its base has
  nothing left to decide.
- **`--fields` merges paths at every depth.** `results.ops.kind,
  results.ops.status,results.ops.error` kept only the last path's `ops`, which
  `--json-compact` pruned to `{}` on every op that had not failed.
- **`pull` no longer reports `updated KEY []`.** Attachments and the reporter
  are reported when they change, a reworded checklist item or child shows as
  lines changed rather than `2/3 done → 2/3 done`, and an issue the server moved
  without changing anything the file shows lists `updated` with its two stamps.

## [0.24.0] — 2026-10-27

### Added

- **Saved filters: `jired filters` and `jired filter show|run|create|edit|share|delete`.**
  A JQL could be run but not kept: saving one meant the browser, or calling
  `/rest/api/2/filter` by hand with a token taken out of `.jired/`.
  - `filter create NAME --jql JQL [--description T] [--share SPEC]…` runs the
    JQL on the server first; a query Jira cannot parse is exit 2 with Jira's
    message and nothing saved. The id, the `/issues/?filter=ID` link and the
    match count come back.
  - `filter edit` sends only what is passed; `filter share --add/--remove SPEC`
    changes who can run it, `project:KEY`, `group:NAME`, `user:NAME`,
    `authenticated` or `global`; `filter delete` asks first, and needs
    `--yes` (exit 7 without it) when nobody is at a terminal.
  - `filter run FILTER` takes `search`'s `--limit`, `--count`, `--columns` and
    `--keys`, and prints what `search` prints.
  - `FILTER` is an id or a name. A name two filters share, or a number that is
    one filter's id and another's name, is exit 2 with the ids; `id:10400`
    means the id alone.
  - Every write takes `-n/--dry-run`, which prints the calls and sends none.
  - A new filter is a favourite unless `--no-favourite` is passed, as Jira's
    "Save as" does. Data Center has no filter search, so there `filters` and a
    name see only your favourites, and an unstarred filter is reached by its id.
  - `jired filters`, `jired filter show` and `jired filter run` are in the
    read-only list `init-agents` grants.

## [0.23.0] — 2026-10-27

### Breaking

- **A bare sprint number that is one sprint's id and another sprint's name is
  refused (exit 2), naming both.** The id used to win silently. On an instance
  whose sprint ids run two ahead of the names, `--sprint 17` meant `TSK Спринт
  15`, and would still have meant it once `TSK Спринт 17` existed. A number is
  now taken only when every reading of it finds the same sprint. The full name,
  or the new `id:17`, says which.

### Added

- **`report time` tables in a page's own style.**
  - `--names short` writes `Ilya A`; two people who would shorten alike keep
    their full names.
  - `--hours decimal` writes `40.5` for `40h 30m`.
  - `--sort key` orders rows by key (`TSK-9` before `TSK-10`) and people by
    name.
  - `--links` makes each key in a Markdown table a link to the issue.
  - `--total-label` names the totals row and column.

  Each has a setting (`report.names`, `report.hours`, `report.sort`,
  `report.links`, `report.total_label`), so a workspace states its house style
  once.
- **`--sprint id:N`** names a sprint by its id and nothing else.
- **`differs` on each issue a staging command reports**: false when the edit put
  the file back to the server's copy.

### Fixed

- **A dry run of a staging command leaves the files as they were.** `link …
  --push --dry-run` wrote the link into the file and left it staged, so the next
  plain `push` sent it. The same was true of `label`, `set`, `assign`, `parent`,
  `sprint add|remove`, `comment`, `logwork`, `transition` and `attach`. Each
  file is now put back to what it held before, not to base, so an edit already
  waiting in it survives. A rename the change made is undone along with its
  attachment folder, and an attachment the dry run copied in is taken back out.
- **`--dry-run` works without `--push`** on every staging command and on
  `create`. It is the dry run of the push the command would make; it used to be
  refused.
- **Undoing a staged change is not reported as staged.** `unlink` of a link that
  was only ever staged put the file back to the server's copy and still said
  `"staged": true`, with a push to run that had nothing to send.
- **`users` no longer lists a person's account id among their other names.** A
  payload or a mention with no display name carries the id where the name goes,
  and that was counted as a name the person had once had.

## [0.22.0] — 2026-10-27

Every common ask in the field report that prompted this version — counts per
sprint, a week's worklog table, a sprint history, a person's id, linked release
tasks — needed `jq`, Python or `grep` around jired. Each is now one command.

### Added

- **`jired report issues --by FIELD[,FIELD]`** counts issues by one field, or
  by two as a matrix with totals. `--by sprint,type --jql "project = TSK"
  --format md` is the per-sprint chart in one command, where it used to be 75
  searches and `jq`. It reads the working copy offline, or the server with
  `--jql`. An issue counts under every sprint it has been in, the way JQL's
  `sprint = X` matches.
- **`jired search --count`** prints only how many issues match, from one
  request.
- **Search rows carry what the next question needs**: type, parent, epic, the
  sprint history, fix versions, labels, priority, components, created, updated
  and the assignee's id. `--columns` prints any of them the way `list
  --columns` does, and `--keys` prints keys alone. A page is fetched as a
  listing rather than `*all`, so it costs no descriptions, comments or
  worklogs. `--limit` pages past 100, up to 1000, instead of clamping.
- **`list --columns` takes `parent`, `epic`, `priority` and `fix_versions`**:
  the stories of a sprint with the issue each hangs from, without a second
  lookup per key.
- **`report time --since DATE --until DATE`** counts a window named by its
  dates, both ends included, rather than only `--days N` back from today.
- **`report time --rollup parent`** files each sub-task's time under the issue
  at the top of its `parent:` chain. The row lists what it folded in
  (`rolled_up`), and a parent with no file of its own is still a row, named
  from the snapshot.
- **`report time --columns people --format md`** prints issues against people as
  a Markdown table with a total row and column, ready to paste into a page.
  `--format md` with the default columns gives people against days. `report-time`
  JSON gains `account_id` and `also_known_as` per person, `type`, `parent` and
  `rolled_up` per issue row, and a top-level `issues` list with who booked each
  issue.
- **`log --field NAME`: one field's history as flat rows.** Each change of
  `Sprint`, `status` or any field the changelog names is one row carrying its
  issue, time and author beside `from` and `to`. Getting this out of the
  timeline took a recursive `jq`, and the one an agent wrote kept the values and
  dropped the dates. No default cap; `--reverse` is oldest first.
- **`jired users [TEXT]`: the people the workspace knows, with the mention to
  paste.** It reads the snapshots and the files offline, gives one entry per
  account id under the newest name, and keeps earlier names in
  `also_known_as`.
- **`show ISSUE --path` prints the issue's file.** File numbers are zero-padded
  (`TSK-0710. …`), so `ls TSK-710*` found nothing. `show`'s JSON now always
  carries `file`.
- **`jired link` and `jired unlink`** write and remove `links:` lines:
  `jired link TSK-740 is blocked by TSK-739`. The direction is checked against
  the link types the last fetch listed and written the instance's way. They
  stage like `label`, with `--push` to send now. Linking issues no longer means
  a script that edits the YAML.
- **Web links in `links:`.** `- web: https://wiki.example/x "Release notes"` is
  a link to a page. Fetch reads an issue's remote links, push creates and
  deletes them, and `link --web URL --title T` writes one. A Confluence page no
  longer has to go into the description.
- **`push --verify`** (and `create --push --verify`). Every pushed issue is read
  back, and each field the server does not hold as the file asked is listed
  under `verify`, with exit 10. A write Jira accepted and dropped is caught by
  the push that made it. Links are held to the change: each link the file has
  must be there and each it removed must be gone. A link another issue in the
  same push made is not a difference.
- **`version --changelog --since VERSION`** prints only the releases after that
  one.
- **The agent docs `init-agents` writes** now have:
  - **First command of a session**: check `status` for `stale_agent_docs`, read
    `version --changelog --since` the version that wrote the docs, and
    regenerate them.
  - **No result envelope**: rows are `.issues[]` and counts `.total`, not
    `.result`.
  - **Recipes**: one command for each common ask. A test parses every recipe,
    so one cannot drift from the CLI.
  - **Traps**: what stages and what goes straight to the server, zero-padded
    file names, `--fields` not being a count, and when to use `list` rather
    than `search`.

### Fixed

- **An inverse link made in the same second as its issue now reaches the
  file.** An issue counted as behind the server only when its `updated` moved
  by a whole second, so creating an issue and linking another to it at once
  left the other file without `is blocked by`.

## [0.21.0] — 2026-10-27

### Breaking

- **A `sprint:` no board knows refuses the issue at plan time (exit 2).** `push`
  used to warn and carry on, and the warning went unseen while the exit code
  said success. That is how a new issue created with `--sprint 17` landed in the
  backlog. Both updates and a create's follow-ups now fail the issue before
  anything is sent, and the hint lists the open sprints.
- **`create --sprint` is resolved when the issue is staged**, the way `sprint
  add` resolves it, and the file carries the sprint's own name. A sprint the
  workspace does not know is exit 2 before anything is written.

### Added

- **A bare number names the sprint whose name ends in it**: `--sprint 17` for
  `TSK Sprint 17`, on `create`, `sprint add` and the sprint commands that take a
  name. Taken only when one sprint answers to it, and exit 2 naming them when
  several do. A sprint's id still wins.
- **`staged` and `next` in the JSON of `sprint add|remove`, `label`, `parent`,
  `assign` and `set`.** Without `--push` these commands only write the files.
  The hint saying so went to stderr, which an agent reading `--json` never sees,
  so `"pushed": false` was easy to take for a detail. `next` is the push to run.
- **`staged` in `create`'s JSON**: whether the file is still a draft waiting for
  `push`.
- **A recorded conflict carries its values.** `resolve --list` shows the base,
  local and remote values of a conflicted frontmatter field, comment, worklog or
  description, where every one used to be `null`.

### Fixed

- **A link pushed to one issue no longer deletes a link from the other.** With
  `A blocks B` and `B blocks C`, `push A B` refused B as stale, because the
  link from A had changed B on the server. The merging pull that followed called
  B's links a conflict, kept the file's list and dropped the inverse link. The
  next `push B` read that as a deletion and removed `is blocked by: A` on the
  server. Three changes fix it. Links merge as a set (the server's, less what
  the file removed since base, plus what it added), so they never conflict and a
  link the server gained cannot look like a deletion. After every link it makes
  or removes, push re-reads the other end and merges it into its file. That is
  also what lets the whole chain go out in one push.
- **`create --push --dry-run` leaves nothing behind.** The `NEW-*` draft it
  planned from stayed staged, and the next plain `push` created it.
- **`resolve --ours`/`--theirs` work after `pull --strategy merge`.** That pull
  had already moved base to the server's copy, so the merge `resolve` re-ran
  found nothing to write. It reported success while the file kept the local
  values and markers, and both conflicts stayed listed. Such an issue is now
  settled in the file: `--theirs` takes each recorded field from the server's
  side and the remote lines between the markers, and `--ours` keeps the local
  ones. Every resolved record is cleared.

## [0.20.0] — 2026-10-20

### Breaking

- **`pull --strategy ours`/`theirs` report what they settled under `decided`,
  and exit 0.** These conflicts were written, but they used to be listed under
  `conflicts` and the pull exited 5. That broke the schema's own promise: a
  non-empty `conflicts` means nothing was written unless the strategy is
  `merge`. `resolve --ours`/`--theirs`, which run that pull, had the same
  problem: their `pull.conflicts` listed the issue they had just resolved.
  `conflicts` now holds only conflicts still standing.

### Added

- **`checklist.apply_wait`**: how long `push` waits, in seconds, for Smart
  Checklist on Data Center to apply a checklist (default 90; 0 reads once).

### Fixed

- **A checklist the plugin applies late is no longer reported as failed.**
  Smart Checklist applies its issue property on its own schedule — a minute
  later on the instance this was reported against. `push` re-read once, called
  the write unapplied (exit 10), and left base behind, and the next `pull` raised
  a conflict on the checklist. `push` now re-reads until the checklist shows,
  backing off, for up to `checklist.apply_wait`. If it shows only after that,
  the op still fails with the edit kept. The next `pull` then finds the same
  checklist on both sides, takes it in without a conflict, and clears the op
  from `pending_ops`: a pull that leaves an issue level with the server now
  clears whatever the push journal still held for it.
- **A note no longer comes back with a stray `> `.** With no note on the server
  to learn the spelling from — any newly created issue — jired wrote a note as
  `>> text`. The plugin reads that as a nested quote and stored `> > text`, so
  the note read back as `> text`. It now writes `>`, the plugin's own spelling
  in every vendor guide. A note already stored as `> > text` reads as `> text`;
  remove the `> ` in the file and push, and it goes back as written.
- **`diff` shows a checklist's notes.** It compared the checklist without them,
  so a difference only in a note — the case above — showed as none while `pull`
  reported a conflict on it.
## [0.19.0] — 2026-10-19

### Breaking

- **On Data Center a checklist edit is an `update_checklist` op, not part of
  `update_fields`.** It is written to Smart Checklist's issue property,
  `PUT /issue/{key}/properties/com.railsware.SmartChecklist.checklist`, instead
  of the `Checklists` text field. A script that looked for the checklist inside
  an `update_fields` request body finds it as the body of its own op. Cloud is
  unchanged.
- **A follow-up to a create that fails now fails the push.** The issue's result
  is `"ok": false` with `new_key` set, it counts in `summary.failed`, and the
  exit code is the failure's — where it used to be `ok: true` and exit 0.

### Fixed

- **A checklist can be written on Data Center whatever the edit screens carry.**
  `PUT /issue` takes a custom field only where the issue type's edit screen has
  it, and an instance whose `Checklists` field was on no screen refused every
  checklist — at plan time with exit 2, or with a 400 from the server. The
  plugin's issue property is not a field, so no screen governs it; it is the
  route the vendor documents for Data Center, and the plugin keeps it in sync
  with its own storage. The re-read checks the plugin took it up: a property
  nothing reads fails the op at exit 10 with the edit still in the file.
- **A new issue keeps the part of its file a failed follow-up did not apply.**
  A checklist the server refused after the create came back as an empty
  `## Checklist`, base advanced over it, `status` called the issue clean and the
  text was gone. The file is now renamed to the real key with that part — the
  checklist, the sprint, the status or the links — still in it. `status` reports
  it as an edit, `pending_ops` carries the op under the real key, and
  `push --resume` sends it as an ordinary update.
- **`transition --fields` and `boards --project` are accepted.** Each command's
  own `--field` and `--for-project` replaced the global flag that shares its
  internal name, so both commands refused the global one while every other
  command took it.

## [0.18.2] — 2026-10-19

### Fixed

- **A parent's `## Children` lists its sub-tasks as soon as they exist.**
  Jira does not touch a parent's `updated` when a sub-task is created under it,
  moved away, renamed or resolved, so an incremental fetch never brought the
  parent back and its children stayed whatever they were the day the parent
  itself was last edited — seven sub-tasks created and pushed left an empty
  `## Children` through any number of pulls. A parent's list is now kept in step
  with the sub-tasks' own snapshots after every fetch and push: the push that
  creates or moves a sub-task rewrites the old and new parents' files before it
  returns, and one created or moved in Jira's UI reaches its parent in the next
  `pull`. A parent with edits of its own is merged into, not overwritten, and
  `status` calls it clean afterwards. A workspace already in this state heals on
  its next `pull`.

## [0.18.1] — 2026-10-15

### Fixed

- **Staging a field no longer cuts a description short at its first heading.**
  Jira's `h2.` is a `## ` in the file, and so are the file's own sections; the
  reader took the one for the other. A description that opened with a heading
  read as empty, the text from its first heading on was moved below
  `## Attachments` by any command that rewrites a file to stage a field — `set`,
  `transition`, `assign`, `label`, `sprint add`, `release create --issues` — and
  the push planned an `update_description` that would have emptied it in Jira.
  A comment or a worklog with a `## ` heading was cut short the same way, and
  one with an `h3.` stopped the file parsing at all. Inside the description,
  a comment or a worklog, only one of jired's own section names now ends the
  text, and staging a frontmatter field leaves the body of a file jired wrote
  byte for byte as it was.
- **A file an earlier rewrite already damaged is refused, not pushed.** Its
  description's headings are still sitting below `## Attachments` as sections
  of their own. Push now recognises a section named after a heading the
  issue's description, comments or worklogs have on the server, and refuses
  that issue at plan time — exit 2, in `--dry-run` — with `jired reset KEY` as
  the way back. Run `jired push --dry-run` to find any.
- **A comment with Windows line endings in a code block is no longer planned
  as an edit.** The `\r` survived into the snapshot's rendering and not into
  the file read back, so once the issue was staged for anything else the
  untouched comment compared as edited. Rich text is written with `\n` alone.

### Changed

- **A `## ` heading written under `## Description` is part of the
  description.** It used to become a section of its own, kept locally and
  moved below `## Attachments` on the next rewrite; it now goes to Jira with
  the description, which is what its place in the file says. A section added
  after `## Attachments` is still yours alone.

## [0.18.0] — 2026-10-15

### Breaking

- **One argument holding several issue keys is refused, exit 2.** `jired push
  "TSK-487 TSK-556 TSK-578"` — which is what zsh hands over for an unsplit
  `$keys` — read exactly like a file name, a key followed by a summary, so it
  pushed TSK-487 alone, reported `ok: 1` and said nothing about the other two.
  Every command that takes an issue now refuses an argument made of nothing but
  keys, naming them and saying how to pass them. A real file name — a key and
  then a summary, or anything ending in `.md` — is one issue, as before.
- **`jired push KEY` for an issue the workspace does not have fails, exit 2.**
  It answered "nothing to push" and exit 0, which read as the issue being clean.
  It is now a failed result of its own, beside the results of the issues that
  were there; named alone, it no longer widens into "every issue".
- **The state database moves to schema 4**, for the version cache below. An
  older jired refuses a workspace a newer one has opened; deleting
  `.jired/state.db` and running `jired fetch` rebuilds it, as always.

### Added

- **`jired releases` and `jired release create|edit|ship|archive`** — a
  project's versions, without the web UI. `fix_versions:` could name a version
  and nothing could make one, so a sprint whose tasks were already scripted
  still needed a browser for the version its release task points at. `releases`
  lists them — unreleased by default, `--all` for the history — and `create`
  makes one, with `--start`, `--release-date`, `--description`, and `--issues`
  to add it to those issues' `fix_versions:` (staged, or sent with `--push`).
  `edit` renames, re-dates or re-describes, `archive` archives, and `ship` marks
  it released: like `sprint close` it names the issues in the version that are
  not done, by status category, and `--move-unfixed-to` moves them to the next
  version and pushes that before releasing. Like the sprint commands these go
  straight to the server and take `-n/--dry-run`, a version is named by its name
  or its id, and what Jira would answer with a 400 — a duplicate name, a release
  date before the start, releasing what is already released — is exit 2 first.
  The group is `release` because `jired version` already says which binary this
  is. Cloud and Data Center both; the routes are checked against Data Center
  10.7.4's own description of its API.

### Changed

- **An unknown version in `fix_versions:` or `affects_versions:` is refused at
  plan time.** Jira answers one with a 400 after the issues ahead of it in the
  push have already gone out. A name an edit adds is now checked against the
  project's versions before anything is sent — exit 2, shown by `--dry-run`,
  with the versions there are and the `jired release create` that would make
  the missing one — the way an undefined link direction already was. The list
  is the one `fetch`, `releases` and every `release` write keep in the cache,
  so a version made a moment ago can be used with no fetch in between; a
  workspace that has never listed them checks nothing.

## [0.17.0] — 2026-09-10

### Changed

- **`jired log` gives one person's run on one issue a single heading.** Jira
  records a transition, the comment explaining it and the time booked against it
  as three separate things, so a log that heads each of them separately makes one
  afternoon's work look like three afternoons'. Neighbouring events that share an
  issue and an author now print under one heading, with their rows in the order
  they happened. Only neighbours: the timeline is already in the order it will be
  printed, so a block is a run of rows whose headings would have been identical —
  somebody else's edit in the middle ends it, and nothing moves away from where
  its timestamp put it. A block that did not all happen at once is headed with
  the span it covered rather than with the newest of its times —
  `08-16 11:05–14:03` within a day, where the date is already on the left of the
  dash, and `08-14 11:00–08-15 13:30` across one — because the newest alone would
  be the heading claiming an issue was touched once when it was touched three
  times. `--json` is unchanged: one document per event, since a block is how a
  screen reads a run and not a fact about the history.

## [0.16.0] — 2026-09-08

### Added

- **`--silent`, on every command** — say nothing at all unless the run fails.
  `-q/--quiet` already drops the narration and the progress bars; what it leaves
  on stderr is the warnings and the `warn`-level log, which is where the HTTP
  retries live. A `jired pull --quiet` against a server that is not answering
  writes a line per attempt; `jired pull --silent` writes nothing, and a cron job
  that mails stderr mails you only when there is something to read. The error and
  the exit code survive it — an exit code with no reason is not something anyone
  can act on — `JIRED_LOG` still wins over the log floor, and `--silent -v` is
  refused rather than reconciled. Under `--json` the result document is
  untouched, warnings included: silence is about the streams a person reads.

## [0.15.0] — 2026-09-07

### Added

- **`jired watch`** — which issues this account is a watcher of, as a screen of
  tick boxes over the workspace's issues, newest first. Jira offers watching one
  issue at a time from that issue's own page, which makes "am I watching the
  things that moved this week" a question you answer by opening twenty tabs.
  `space` ticks a row, `a` ticks or unticks the lot, `⏎` sends what the ticks add
  up to and `esc` throws it away — nothing leaves the machine while the screen is
  open, which is what makes one key for "watch everything" safe to offer. The
  boxes start from the server, asked as a single `watcher = currentUser()`
  search, because somebody else can add you as a watcher and a week-old answer
  about watching is worse than none; when that search cannot be run the last
  fetch stands in and says so.
- **`jired watch --all`** watches every issue in the workspace without a screen,
  for a script or a terminal that cannot draw one. The scope is what `fetch`
  brought in — for an `init` workspace, the project — and an issue already
  watched is not sent again, so a second run costs one search and no writes.
  Without a terminal and without `--all`, exit 7 names the flag.

### Changed

- **`jired --help` lists its commands alphabetically.** They were in the order
  somebody works in — fetch, pull, push, diff — which is a fine tutorial and a
  poor index: a help listing is where you go having half-remembered a name, and
  the only order that answers "is there one called `watch`" is the one a
  dictionary uses.

## [0.14.1] — 2026-09-07

### Changed

- **`jired log` separates its entries.** One blank line between them, the way
  `git log` separates commits: an entry is as many rows as it changed things,
  and without a gap a three-field edit and three one-field edits read the same.
  The key is bold as well as cyan, being what the eye lands on to find where an
  entry starts. A blank line now means only one thing, so quoted text — a prose
  diff, a comment, a worklog note — prints under a `│` gutter; a description
  with a blank paragraph in it used to split its own entry in two.

## [0.14.0] — 2026-09-07

### Breaking

- **`jired log` prints a different shape, and `--json` says what kind each entry
  is.** Every entry now carries `kind` — `change`, `comment` or `worklog` — plus
  the issue's `summary`; a comment or a worklog carries `text` (and a worklog
  `time_spent`) where a change carries `items`. A consumer that assumed every
  entry was a field change gets entries with an empty `items`, so switch on
  `kind`. The printed form changed with it, from a key-and-author heading with
  padded field columns to one row per event and one row per field beneath it.

### Added

- **`jired log` is the issue's history, not just Jira's changelog.** Comments
  posted and time booked are as much of what happened as a status that moved,
  and jired already had both in the snapshot `fetch` stores — so they are merged
  into the same timeline, at no extra request, as `+comment:` and `+worklog:`
  rows. A worklog is dated by when it was booked rather than by when the work
  started, because a log answers "what happened today"; `report time` is the
  command that reads a worklog the other way round.
- **`jired log --links`** makes each key a link to the issue in a browser: an
  OSC 8 hyperlink on the key itself where something can click it, so the rows
  stay the width they were, and the plain URL at the end of the row when the
  output is a pipe or a file, where the escape sequence would be noise.

### Changed

- **A log row says which issue it is about, and in words.** Each entry now heads
  with the time, the key, *the issue's summary* and the author — a key alone
  does not say what an issue is, which is the whole problem with scanning a
  workspace-wide log. The timestamp prints only what the reader does not already
  know: `14:03` within a day, `08-16 14:03` beyond one, `2025-11-02 16:20` in
  another year.
- **A field that gained or lost a value says so with a sign.** `+labels: auth
  backend` where there was nothing before, `-Sprint: Sprint 11` where there is
  nothing now; a field that swapped one value for another still reads
  `old → new`. `(none) →` is gone — a sign does it in one character.

## [0.13.1] — 2026-09-07

### Fixed

- **`jired log` diffs a changed text field instead of printing both copies of
  it.** Jira's changelog carries the whole old and new text of a description, so
  `description  <the old page> → <the new page>` was a page of prose fed through
  a column layout: the newlines landed mid-row and finding the arrow was how you
  told the two apart. A field whose values are prose now prints a unified diff
  under its name, headed with what it gained and lost and coloured the way
  `jired diff` colours one. Which fields those are is decided by the values —
  a newline, or a value too long for the row — and not by a list of names, so an
  instance's own "Acceptance Criteria" is diffed and a status is not: short
  changes still read as `from → to`. One field's diff stops at 30 lines and says
  how many it left; `--json` is unchanged and still carries both texts whole.

## [0.13.0] — 2026-09-07

### Added

- **`jired log --limit` takes a span as well as a count.** `--limit 1d` is
  everything from the last day, however many entries that is; `2w`, `36h`,
  `90m` and `1d12h` work the same way, and a bare `--limit 20` still means the
  newest twenty. "What happened since yesterday" was a count you had to guess
  and then guess again, which over a whole workspace is a different guess every
  day. A span is calendar time — a day is twenty-four hours, a week is seven
  days — and is deliberately *not* the working time `logwork "1d"` books, where
  the instance's day may be eight hours.

### Fixed

- **`jired log` no longer says an issue has no history when the limit hid it.**
  A window with nothing in it, or `--limit 0`, printed the same line as an issue
  the server has never changed. It now says what the window was and offers twice
  it, so an empty screen is not read as a lost changelog.

## [0.12.0] — 2026-09-07

### Breaking

- **`list --json` reports `sprint` as an array, not a string.** It was the
  current sprint — the last of the ones the issue has been in — while the
  file's own `sprint:` carries the whole history, so splitting carry-over from
  new work meant parsing the `.md` files instead of using `--json`. It is now
  the history, oldest first, exactly as the file has it; an issue in no sprint
  gets `[]` rather than `null`. A consumer that wants the current sprint takes
  the last entry. Nothing else moved: `--sprint` still filters on where the
  issue *is*, and the `sprint` column still prints that, the way the
  `assignee` column prints a name out of the `@[Name](id)` the JSON carries.

### Added

- **`jired sprint start SPRINT [--goal T] [--start TS] [--end TS]`** moves a
  sprint from `future` to `active`. Nothing did: `sprint` had `create`, `add`
  and `remove`, so starting a sprint that already existed with its dates and
  its issues — every other step of it scriptable — went through the Jira web
  UI. Like `create`, a sprint has no file to stage into, so this sends
  immediately and `-n/--dry-run` prints the call.
- **`jired sprint edit SPRINT [--goal T] [--name T] [--start TS] [--end TS]`**
  changes a sprint that exists. `create --goal` set a goal only at creation,
  and after that the field was unreachable — `set` writes issue frontmatter,
  and a sprint has no file. The endpoint merges, so only the flags given are
  sent and what is not sent is what the sprint keeps; `--goal ''` is how a goal
  is taken back off. `--name` renames, and says to `pull` afterwards, since
  issue files spell a sprint by name.
- **`jired sprint close SPRINT [--move-incomplete-to SPRINT]`** finishes one,
  and is the half that strands issues: closing a sprint in the UI leaves
  everything unfinished pointing at a closed sprint with no carry-over, and
  jired had no view of that beyond reading `jired list --sprint` and comparing
  it against the board by eye. It now always names them, and
  `--move-incomplete-to` carries them into the next sprint — moved and pushed
  *before* the close, since an issue cannot be got out of a sprint that is
  already closed, and the close is abandoned if the carry-over fails.
  "Unfinished" is Jira's own status category rather than a status name, so it
  means the same on a workflow that says `Done` and one that says `Готово`.
- **The two 400s Jira answers without saying why are refused at plan time**, as
  exit 2 with the reason: a sprint with no dates cannot be started — the
  message names which half is missing, and passing `--start`/`--end` sets them
  and starts it in one call — and a board runs one sprint at a time, so a
  second is refused naming the one in the way, with the command to close it.
  A sprint already `active`, already `closed`, or not yet started says so
  instead of sending.

### Fixed

- **A status a fixture transitioned to carried no category.** No server sends
  one, and the category is what `list --category` and `sprint close` read for
  "is this finished", so an issue moved to `Done` under `JIRED_FIXTURES` looked
  unfinished to both. Only recordings were affected, never a real instance.

## [0.11.0] — 2026-09-07

### Added

- **`list --columns key,type,status,assignee,summary`** prints the fields it
  names, in the order it names them, out of `key`, `type`, `status`,
  `assignee`, `summary`, `sprint`, `labels` and `file`. The default line — key,
  status, summary — could not say which of 64 issues were `Task`s or who had
  them on an instance whose nine type names differ by a prefix, and the answer
  was `--json` through a parser. The layout follows the stream rather than a
  flag: padded to line up when stdout is a terminal, one tab per boundary when
  it is not, so `jired list --columns key,type | cut -f2` needs no JSON parser.
  An issue with nothing in a column gets an empty cell rather than a
  placeholder, and a tab inside a summary is flattened rather than allowed to
  forge a column boundary. `assignee` is the readable half of `@[Name](id)`;
  the id is still in `--json`. Nothing about the default listing changed.

### Documentation

- **`--issue-type` says that it matches the whole name.** It was documented as
  "issues of this type", which reads as a substring next to `--assignee` ("any
  part of the name, or the id") one row above it — and under a substring
  `--issue-type sub-task` would have swept up `Analytics sub-task`,
  `(АБВ) sub-task` and `Sub-task bug`. It is exact and case-insensitive, in
  `--help`, in the generated workspace docs and in the specification, and there
  is now a test holding it to that.
- **The generated workspace docs say what bare `jired list` prints.** They
  described `--keys` and `--json` and never the table in between, which left
  parsing the whole JSON document looking like the only structured option.
- `--issue-type` is spelled that way in `README.md` and `docs/plan/commands.md`,
  both of which advertised a `--type` the CLI has never taken.

## [0.10.0] — 2026-08-31

### Breaking

- **`## Checklist` is no longer read-only.** An edit to it used to be reported
  by `push` and undone by the next `pull`; it is sent now, so a file whose
  checklist was edited and left alone in the belief it could not be pushed will
  be pushed. `status` and the `pull` merge treat it like any other section a
  person writes: an unpushed checklist edit is dirty work, and a checklist
  changed on both sides is a conflict rather than a silent win for the server.

### Added

- **`push` writes the Smart Checklist.** 0.9.0 closed `links:`, which left the
  checklist as the one thing keeping the "create an issue from the CLI, then go
  and finish it in the browser" round trip open (the reported case: an issue
  created from the CLI whose two checklist items had to be typed into the web
  UI). Ticking a box, adding an item, grouping with `### `, writing a note — all
  of it goes back as the plugin's own syntax in the text field, carried in the
  ordinary `PUT /issue` alongside the rest of the issue, and as a follow-up
  after a create, where a plugin's field is rarely on the create screen. The
  derived fields are never written: the progress string and the object dump are
  the plugin's own.
- **`checklist.field`** (`JIRED_CHECKLIST_FIELD`) names the plugin's text field
  by id or by display name, for an instance that calls it something jired does
  not recognise. Recognition itself got better: the pair is matched by name with
  the schema deciding which is the writable text field (`string`) and which the
  object (`any`), so `Smart Checklist` + `Checklists` is read the same way
  `Checklist` + `Checklist Text` always was.

### Fixed

- **An empty checklist is an empty section.** Data Center answers for an issue
  with no checklist with the plugin's `toString()` of an empty list, and jired
  read that as text — so `## Checklist` held `- [ ] Checklist(id=871,
  issueId=50455, _items=[])`, complete with a checkbox that looked tickable, in
  every file whose checklist was empty. In the workspace this was reported from,
  292 of 299 files.
- **A note is read whichever way the plugin spells it.** `>` as well as `>>`:
  a note read as an item of its own is a note that gets pushed back as one.

### Notes

The checklist is a plugin's field, so a push writes it only where jired can
prove it reads the whole of it: rendering the *unedited* checklist has to
reproduce the text the server holds, line for line, and the note marker is
whichever of the two that text uses. Where it does not match, there is something
in the field this jired does not model — a mandatory item, a status the instance
configured itself — and the section is refused in `warnings` and left alone
while the rest of the issue goes. Only the four statuses the section can show
(`TO DO`, `IN PROGRESS`, `DONE`, `SKIPPED`) are writable; an instance that
exposes no text field keeps the section read-only and says so when it is edited.

## [0.9.0] — 2026-08-31

### Added

- **`push` sends `links:`.** The field was editable in the format, counted by
  `diff`, and had no call behind it — since 0.5.0 a push at least warned, and
  the links still had to be clicked together in the Jira web UI (the reported
  case: an issue created with four `is blocked by` lines arrived with none).
  An added line is now a `create_link` op (`POST /issueLink`), a removed one a
  `delete_link` (`DELETE /issueLink/{id}`, the id read out of the base
  snapshot), on both deployments. The direction the file spells — `is blocked
  by`, `blocks` — is resolved against the instance's own link types (`GET
  /issueLinkType`, fetched once per push and only when a link changed), and
  Jira's backwards convention is absorbed in the plan: the *inward* issue of
  the create call is the one that bears the type's *outward* description. A
  direction the instance does not define is refused at plan time (exit 2,
  visible in `--dry-run`), the hint naming the directions it does offer. On a
  `NEW-*` issue the links follow the create as their own planned ops, aimed at
  the key the create hands back. A removed link is deleted without an opt-in
  flag, unlike a comment or a worklog: the pair is exactly what was on the
  deleted line, and a revert puts it back. `jired/push/1` gains the two op
  kinds; `epic` remains the one editable field push cannot send, and still
  says so.

## [0.8.0] — 2026-08-30

### Breaking

- **`jired transition` and `jired assign` take several issues, and their JSON
  is per-issue.** Both now take `<ISSUES>...` the way `label`, `set` and
  `sprint add` always have — a bulk status change was a shell loop, and the two
  commands most worth piping `jired list --keys` into were the two that could
  not accept a list. The result documents changed shape with it:
  `jired/transition/1` and `jired/assign/1` now carry an `issues` array (one
  `{key, file, changed}` entry per file written; transition's entries also
  carry `to` and `transition_id`, which differ per issue even under one
  `--to`) where they used to carry one top-level `key`/`file`. A script
  reading `.key` reads `.issues[0].key` now. Each issue is validated against
  its own workflow: one that cannot move is a warning beside the ones staged,
  and only every issue failing fails the command. `transition --list` reads
  one issue at a time.

### Added

- **`jired list --category`, `--not-status`, and a repeatable `--status`.**
  "Everything in this sprint that isn't finished yet" had no expression:
  `--status` matched one exact name, and spelling the negation by hand breaks
  the day a workflow gains a status. `--category new|indeterminate|done`
  selects by Jira's own three buckets — the same vocabulary the picker's
  `ui.issues.filter` takes — read off the snapshots' `statusCategory`, so it
  works across differently-named workflows. `--status` repeats to mean "any
  of", and `--not-status` (repeatable) excludes by exact name.

- **`push` warns about work an earlier push left unfinished.** A push whose
  summary read `failed: 0` while failed operations sat in the journal waiting
  for `--resume` was telling the truth about what it attempted and hiding the
  queue: the only way to learn of the stuck operations was `jired status`.
  They are named in the push report's `warnings` now — for issues the push did
  not touch, since an issue in `results` already tells its own story.

### Fixed

- **`diff` agrees with `status` and `push` about an untouched file.** A file
  whose bytes are exactly what the last pull wrote holds no edit, but base
  re-rendered under today's rules can differ from it anyway — a field the
  renderer has learned since the file was written (`due_date` in 0.3.0), or
  `ignored_custom_fields` changed underneath it. `status` and `push` skipped
  such files on the recorded hash; `diff` re-rendered and reported the drift
  as a `"sendable": true` change no push would ever send, and telling which
  answer was true took a dry run. `diff` now skips on the same hash in its
  default mode, and the next `pull` rewrites the file in today's rendering.

- **A retried failing push no longer duplicates its journal.** Every attempt
  journaled a fresh set of `pending_op` rows and only success cleared them, so
  each retry of a failing operation added another byte-identical `failed` row
  for `status` to report. A re-plan now replaces the failed attempt's rows for
  that issue: two failed attempts at one operation are one unfinished
  operation.

## [0.7.0] — 2026-08-30

### Added

- **The generated agent instructions say which jired wrote them, and jired says
  when that is not this one.** The block in `CLAUDE.md` and `AGENTS.md` now opens
  `<!-- BEGIN jired v0.7.0 -->`. `jired status` reports every file whose block
  another version wrote in a new `stale_agent_docs` array — the file, the version
  stamped in it (`null` for a block written before the stamp existed), and the
  version running — and says so on its way past; `doctor`'s `agents` check names
  that version instead of only reporting that something differs. A stale agent
  doc is worse than none: it reads as authoritative and it is what an agent plans
  against before it runs anything, and until now nothing reported one. The marker
  is *found* by its `<!-- BEGIN jired` prefix, so a block an older jired stamped
  is replaced where it stands rather than left with a second one appended under
  it, and the closing marker is looked for after the opening one so prose above
  the block cannot truncate it.

- **The generated docs carry the flags a scripted caller actually reaches for.**
  Each of these was in `--help` and in no generated table, which left the long way
  round looking like the only way through:

  - `--fields` and `--json-compact` join the agent-flags table, with the dotted-path
    rules and worked examples. Asking for `results.key,results.ops.summary` is the
    difference between three values and parsing a whole `push --dry-run` document.
  - `diff --stat` and `--exit-code` join the safe-workflow block. Confirming only
    the intended changes is what `--stat` is for, and a script branching on whether
    there is anything to send wants a status code, not an empty array.
  - `jired list`'s filters — `--sprint`, `--status`, `--assignee`, `--label`,
    `--issue-type`, `--summary-contains`, `--keys` — get a section and a table,
    with `--keys` shown feeding the commands that take several issues. A test
    renders the flag list from `ListArgs`, so a filter added later cannot go
    undocumented.
  - `transition`, `assign`, `set`, `comment`, `label` and `logwork` get full
    signatures, the way `sprint` already had them. The status goes after `--to`;
    `jired transition KEY Done` is exit 2, and guessing it was two wasted
    round-trips on the most common write in the tool.
  - `pending_ops`, `push --resume` and `push --refresh-stale` are described: what
    the queue is, that the edit is still in the file, and how to clear it.

## [0.6.0] — 2026-08-30

### Breaking

- **An `assignee:` edit is sent as its own operation, not as a field.**
  `push --dry-run` now reports it as an `assign` op against
  `/issue/{key}/assignee`, where it used to appear inside `update_fields` as
  `body.fields.assignee` — a script reading the assignee out of the field
  payload must read the `assign` op instead. Assigning is not editing: Jira
  gives it a route because it is a permission of its own, and an instance whose
  edit screen does not carry `assignee` — an ordinary configuration — refuses
  the field update while accepting the route. Clearing puts the null on the id
  (`{"accountId": null}`) rather than on the field. Verified on the re-read like
  every other write that can be accepted and not performed.

- **Jira Data Center older than 10.0 is refused, where 9.0 was the floor
  before.** jired's Data Center routes are now checked in CI against the API
  description a Jira 10.7.4 publishes of itself, and that is the version the
  promise is made about. Nothing jired uses was removed between 9.12 and 10.7,
  so a 9.x instance would very likely still work — but "very likely" is not a
  support floor. `init` refuses with exit 10 before writing anything, naming
  the version it found and the one it needs.

### Added

- **A field the screen does not carry is refused before the server sees it
  (Data Center).** Jira configures fields per project, per issue type and per
  screen, so an issue can have a priority while the screen it is edited through
  offers no way to set one — and that write comes back a 400 naming a screen,
  after the rest of the push has already gone out. `push` and `create` now ask
  the edit and create screens first: a field they do not carry is exit 2 at plan
  time, visible in `push --dry-run`, naming the field, with the other issues in
  the push unaffected and the edit still in the file. A server that describes no
  screen refuses nothing. Note that a push which used to fail on the server's
  400 (exit 1) now fails at plan time with exit 2.

- **`jired assign --user` searches only the people who can be assigned that
  issue.** Assignment is a permission, held per project and per issue-security
  level, so the assignable users are a smaller set than the instance's
  directory — and jired had been searching the directory, offering names the
  server would then refuse on a push that had already got as far as sending.
  It now asks `user/assignable/search`, scoped to the issue in hand, on both
  deployments. A name that no longer resolves is a name that could not have
  been assigned.

- **Every Data Center route is checked against the server's own description in
  CI.** `src/api/datacenter/routes.rs` names the thirty-two REST routes jired
  calls by the `method id` Jira itself gives each one, and a contract test reads
  the vendored WADLs and fails the build on a route that does not exist, a
  method spelled wrong, or a query parameter the server never declared. The
  three things jired reaches that are not REST at all — the Move wizard, the
  attachment bytes, and the description endpoint itself — are listed beside the
  table with a reason each, and the test asserts none of them has quietly become
  a route.

- **jired carries the API description its Data Center routes are checked
  against.** `specs/datacenter/10.7.4/` holds the three WADLs a Jira Data
  Center 10.7.4 publishes for itself, recorded with the host replaced by a
  reserved name and otherwise byte for byte as the server sent them. The
  recorded Data Center fixtures replay the same files, so the description a
  test reads and the description `fetch-spec` writes are one document.

### Fixed

- **`pull` writes every comment, and every worklog, not the first page.** An
  issue payload carries the first 50 comments and 20 worklogs and states how
  many there are; jired read the page and dropped the count, so a long
  discussion produced a file showing fifty comments and no sign that seventy
  were missing. The worklog half had looked correct since it was written and
  never worked: the completed page was set on the parsed issue while `fetch`
  stored, and `pull` re-read, the untouched server payload — so everything it
  fetched was discarded on the way to disk. Both are now completed into the
  payload itself.

- **Data Center worklogs are fetched in one call, as the API declares.** The
  description declares no paging on `issue/{key}/worklog` and the server answers
  with all of them; jired had been sending `startAt` and `maxResults` and looping
  on a total. Cloud's route does page, and keeps its loop.

- **The scale benchmark runs again.** It looked for issue files by an unpadded
  name and had found none since filenames started zero-padding the issue
  number, so the suite CI runs on every push was failing on its own expectation
  rather than on anything it measures. It now names files through the same
  function the projector does. The numbers it records are unchanged.

- **`move_parent` and `assign` are in the published `push` schema.** 0.4.0 added
  the `move_parent` op without adding it to `schemas/push.json`, so a push that
  actually moved a sub-task emitted `--json` that failed validation against
  jired's own schema. Both op kinds are now in the enum.

## [0.5.1] — 2026-08-29

### Fixed

- **The sub-task move is refused under a credential that cannot reach it.**
  0.4.0 shipped the Move wizard without noticing what authenticates one. Data
  Center's web pages go through Seraph, which knows about basic auth and about
  a session cookie and not about a bearer token, so a personal access token —
  `init`'s own recommendation there, and fine for everything else jired does —
  is redirected to `SessionTimeoutMessage.jspa` the moment it asks for the
  wizard. Jira serves that page as HTTP 200, so nothing in the reply says the
  credential was refused: 0.4.0 read the page as the form, posted against it,
  and only the re-read afterwards caught that the parent had not moved.

  The credential is known before anything is sent, so the refusal is now made
  in the plan — exit 2, visible in `push --dry-run`, naming `auth.kind = basic`
  as the way out — instead of after every other operation in the push has
  already gone. `jired parent` warns while staging, for sub-tasks only; the
  staged line is still what the file should say once the move is made in Jira.

- **A wizard that never appeared says where the request landed.** The first
  reply now has to *be* the wizard: 0.4.0 treated a page with no form as the
  wizard having finished, which is true after a step has been posted and false
  before one has. When something else answers, the error carries the URL the
  request came to rest at — a status line reading 200 explains nothing, and
  `…/SessionTimeoutMessage.jspa` explains all of it. Reported with the debug log
  that made the cause findable at all; without it the failure named no reason.

## [0.5.0] — 2026-08-29

### Added

- **`jired fetch-spec` writes the server's own description of its REST API.**
  Atlassian publishes no OpenAPI document for Jira Data Center — the request for
  one has been open for years — and for the Agile API, where `boards`, `sprints`
  and every sprint move live, it publishes nothing at all. The instance itself
  serves both, for the version you actually run, and this fetches them.

  ```sh
  jired fetch-spec --output ./specs
  ```

  ```
  Corp Jira 9.12.4 at https://jira.corp.example/jira
    jira.corp.example-datacenter-9.12.4-api-2.wadl      1.2 MiB
    jira.corp.example-datacenter-9.12.4-agile-1.0.wadl  86.4 KiB
    auth-1 — this server does not serve one
  2 files into /home/you/specs
  ```

  One file per REST module the server describes, named for the server and the
  version that answered: a bare `application.wadl` in a directory is a file
  nobody can place later, and no two Jiras answer the same. A module a given
  Jira does not mount is reported rather than failing the run, and so is a module
  the credential may not read — a token without permission for the Agile plugin
  still gets the platform API. A 200 that is not a description is skipped with a
  warning instead of written, because an instance behind an SSO proxy answers its
  login page for every path, and an HTML login page saved as a `.wadl` lies for
  as long as it sits there. `--json` reports it as `jired/fetch-spec/1`.

  Jira Cloud has nothing to fetch and says so with exit 10: an Atlassian-hosted
  site serves no description of itself, and the OpenAPI document that covers
  Cloud is published by Atlassian rather than by the site. The hint names that
  URL rather than jired fetching it — the credential belongs to your Jira site
  and has no business travelling to `developer.atlassian.com`.

## [0.4.0] — 2026-08-29

### Breaking

- **A sub-task's `parent:` is sent on Data Center instead of refused.** 0.3.3
  made the change exit 10 at plan time, which was the honest answer while jired
  had no route for it; it now has one, and a push that used to fail applies the
  move. A workspace scripted around the refusal — treating exit 10 on a
  `parent:` edit as "leave it staged" — will find the edit gone through instead.
  The two moves Jira genuinely cannot make are still refused, now at exit 2: a
  sub-task with no parent at all, and a parent in another project.

### Added

- **Sub-tasks move between parents on Data Center.** Jira exposes this nowhere
  in its REST API — `PUT /issue` takes a sub-task's `parent`, answers success
  and leaves it where it was, which is [JRASERVER-68763], open since 2018 — so
  `push` drives the same Move wizard the UI does: it fetches the form Jira
  serves, posts back every field that form declared with the new parent filled
  in, and follows the confirm step. Reading the form rather than assuming its
  shape is what keeps it working across versions, and `push --dry-run` shows it
  as `move_parent` against `/secure/MoveSubTaskParent.jspa` rather than
  pretending it is a REST call. It is a web action, so success is never taken
  on its word: the re-read that already follows every push checks the parent
  actually moved, and one that did not is a failed operation with the edit
  still in the file. Cloud is unchanged — there the field update works, and it
  is still what goes out.

- **`jired parent ISSUES… --to ISSUE`** stages the same change without opening
  the files, across as many sub-tasks as you name — the case it exists for is
  the four sub-tasks filed under the wrong story. Staged like `label` and
  `sprint add`: `status` and `diff` show it, `push` sends it, `--push` sends it
  now. An issue already under that parent is reported and not staged; an issue
  named as its own parent is exit 2.

[JRASERVER-68763]: https://jira.atlassian.com/browse/JRASERVER-68763

## [0.3.3] — 2026-08-29

### Fixed

- **A push no longer believes the server.** Jira answers success to payloads it
  has no intention of applying, and `push` read that answer as the work being
  done: it marked the operation `done`, exited 0, rewrote the file from the
  server — and the edit that was never sent anywhere was gone, with the report,
  the exit code and stdout all saying it had worked. The re-read that rebuilds
  the file is now asked first whether the change is in it. An operation the
  server did not act on is `failed`, the issue is `ok: false` and the push exits
  10, base does not advance and the file is left exactly as it was written.
  Checked are `parent` and the sprint — the two whose payload and whose
  rendering can be compared without guessing, and the two Jira is known to
  swallow.

- **A sub-task's sprint and parent are refused before they are sent.** A
  sub-task is not a board item: it takes its sprint from its parent, and the
  board call for one is accepted and ignored. That is now exit 2 at plan time,
  the hint naming the parent to move instead. Its `parent:` is the same on Data
  Center, where Jira re-parents a sub-task only through the Move operation,
  which the REST API does not offer: exit 10. Both are decided in the plan, so
  `push --dry-run` shows them — a clean green plan was what made the silence
  worth trusting — and both leave the edit in the file.

- **A failed operation says what was sent.** `push --json` set `request` to
  `null` on anything but a dry run, so a failure carried the server's message
  and no way to see the call it answered. A failed op now carries its request;
  the error already names the HTTP status.

## [0.3.2] — 2026-08-28

### Fixed

- **The indent a region is written at is still not an edit — this time past the
  first line.** 0.3.1 took the container's prefix off the marker's own line,
  which is only where the indent is when the region starts one. A region that
  opens mid-line — a `{color}` macro inside a numbered item — runs onto lines
  the list indents and the store never saw, so 0.3.1 still refused those
  issues for anything at all. What comes off now is the indent the region's
  lines *share*, off both sides of the comparison, so indentation belonging to
  the region itself survives and a change to it still reads as one.

- **A read-only region in a comment or a worklog note is covered by the same
  gate.** Only the description was checked, so an edit inside a region anywhere
  else was dropped on the way out: the payload is rebuilt from the stored
  original either way, and `push` reported success having sent the original
  text back over a comment somebody else wrote. It now fails with exit 6 like
  the documentation always said it would.

- **`--allow-lossy` sends the edit it was reached for.** It skipped the gate and
  nothing else, so the conversion still rebuilt the region from the store: the
  edit was discarded and the original markup — the thing the flag says it
  replaces — went back to the server unchanged. The markers now come out of the
  text, and what the file says is what is sent, as plain Markdown.

- **`status` reports an edit to a comment that is already on the server.** It
  counted only new comments, so editing an existing one left the workspace
  reported clean while `push` went on planning the `update_comment` for it.
  `status` and `push` now ask the same question about regions too, instead of
  `status` looking at the description alone.

## [0.3.1] — 2026-08-28

### Fixed

- **A read-only region that is not at the left margin no longer blocks the
  whole issue.** A region inside a quote or a list is written with its
  container's indent on every line, the `<!--jired:raw:…-->` markers included.
  The comparison that decides whether the region was edited did not know about
  that indent, so it read it as an edit that had never happened — and `push`
  then refused the issue for anything at all, booking time against it or
  putting a label on it. jired contradicted itself in the process: `status`
  said `fields: ["worklogs"]` and `lossy_touched: true` in the same breath, and
  `diff` showed a description that had not moved. The indent is stripped before
  the comparison now; a real edit inside the region still stops the push.

- **`diff` no longer reports the entry above an appended one as changed.** Each
  section is joined with newlines, so its last line ended without one and
  growing a line ending counted as an edit. Booking time therefore accused you
  of rewriting the previous worklog's note, byte-identical text on both sides
  of the `-`/`+`, in exactly the place you read a diff to check that.

## [0.3.0] — 2026-08-28

### Added

- **`jired create --like PROJ-142`.** "Create a task like that one" had no
  expression, so it meant reading the model issue and typing six fields back.
  It copies type, priority, labels, assignee, components and custom fields —
  what describes the *kind* of issue — and never identity, status, summary,
  description, comments or worklogs, which belong to the issue that already
  exists. Flags and `--set` override it.

- **`jired show ISSUE [--raw]`.** An unset field is not written into a `.md`
  file, so the file cannot answer "is this empty, or does this instance not have
  that field?" — the answer was `sqlite3 .jired/state.db` and `json_extract`
  over `remote_raw`. `--raw` is the server's own payload; the default is the
  issue as jired models it, read from the file when there is one and the
  snapshot when there is not.

- **`jired fields [TEXT] [--custom]`.** `custom:` keys a value by its Jira id,
  the only name stable across instances and the only one nobody can read.
  Finding out what `customfield_10015` is meant reading `field_meta` out of the
  state database; it is now a command, filterable by name or id.

### Fixed

- **`due_date` is a field of its own, and can finally be read.** Jira's
  `duedate` is a system field, and `custom:` only ever collected
  `customfield_*` — so a due date set on the server reached no file, and one
  written into `custom:` by hand could be sent but never seen again. It is now
  named in the frontmatter, read from the server, sent back, and checked as a
  date before a push rather than after. `custom:` still accepts any field id,
  including a system one jired does not model, which the docs now say.

## [0.2.0] — 2026-08-28

### Added

- **`jired push --refresh-stale` recovers from a stale push in one step.**
  Sending a label to six issues and having one refused because somebody logged
  work on it meanwhile took three more commands — `pull --dry-run` to check the
  incoming change was not a conflict, `pull`, `push` — and a full pull of the
  workspace to send one label.

  The flag re-fetches the refused issues, merges them, and pushes again the ones
  that still merge cleanly. That is the right test for "the staleness does not
  touch what I am sending", and it is one that already existed: a three-way
  merge conflicts exactly when the incoming change and the local one touch the
  same field. A real conflict is still refused and now says why. Detection is
  unchanged — this is only the recovery path.

- **`jired create` takes the fields an issue is raised with.** It accepted only
  `--type`, `--summary`, `--parent`, `--description` and `--template`, so
  everything else meant creating the file, editing the YAML by hand and pushing:
  three steps and a hand-edit for one API call. It now takes `--assignee`,
  `--sprint`, `--labels`, `--priority`, `--component`, `--epic`, and
  `--set field=value` for anything else including custom fields by id.

  ```sh
  jired create -s 'Ship SSO' --assignee nilsson.m --sprint 'Sprint 44' \
               --labels regular --push
  ```

  `--template` now also takes a path, so a skeleton can live in the repository
  being worked on rather than being copied into every workspace, and a template
  no longer has to carry a placeholder `key:` to get past the parser — which the
  README had always said it did not.

- **`jired list` picks issues out of the working copy, offline.** `search` is
  JQL on the server; asking the local files "which issues say X" had no answer,
  so it was answered with `grep -l '^summary:.*\[ALL\]' *.md` — the caller
  writing regexes against jired's own file format, and getting it wrong whenever
  a filename and a summary disagree.

  ```sh
  jired list --summary-contains '[ALL]' --status 'In Progress'
  jired list --keys --label regular | xargs jired sprint add --sprint 'Sprint 44'
  ```

  Filters for summary, label, status, sprint, assignee and type, all
  case-insensitive and all conjunctive; `--keys` prints keys alone so the output
  is an argument list for the commands that take issues. It reads the files
  rather than the snapshot, so what it lists and what a following `label add`
  edits are the same set.

- **`--fields` and `--json-compact` cut a result document down.** A full
  document is a complete record, which is the wrong size when the caller wanted
  three values: reading them meant piping jired's own JSON through a script that
  re-printed a subset of it.

  ```sh
  jired status --json --fields dirty,new_issues
  jired push --json --fields summary,results.key,results.ok
  jired push --json --json-compact     # no nulls, no empty lists
  ```

  A `--fields` path walks objects and maps over arrays, so `results.ok` keeps
  the `ok` of every result rather than needing an index nobody knows in advance;
  `schema` always survives. Both are opt-in, because dropping keys by default
  would break every schema's `required` list for consumers who are not counting
  bytes — and a shaped document is deliberately no longer schema-valid.

- **`jired push --json` leads with a summary.** `{"ok": 5, "failed": 0,
  "stale": ["PROJ-194"]}`, first in the document, so checking whether a push
  went through is one read rather than a walk over every operation of every
  issue.

- **`jired label` and `jired set` edit fields across many issues.** Putting one
  label on six issues meant a script that rewrote `labels:` in the YAML — the
  caller parsing jired's own file format, which is the thing the format exists
  to spare people, and which breaks the first time the format moves.

  ```sh
  jired label add regular PROJ-60 PROJ-65 PROJ-193
  jired label remove regular PROJ-60
  jired label set a,b PROJ-60 --push

  jired set --field priority --value High PROJ-60 PROJ-65
  jired set --field components --value Auth,API PROJ-60
  jired set --field customfield_10456 --value Platform PROJ-60
  ```

  `label` has three verbs because labels are a list: `add` and `remove` touch
  one and leave the rest, `set` replaces them. `set` writes any name in the
  editable frontmatter list, or a `customfield_*` id, with commas separating a
  list and an empty value clearing the field. Both stage like `assign` does —
  the file is written, `status` and `diff` show it, `push` sends it, `--push`
  sends it now — and both report an issue that already had the value instead of
  staging a change that does nothing. `--json` reports them as `jired/label/1`
  and `jired/set/1`.

### Fixed

- **`push` no longer drops fields when it creates an issue.** A locally created
  issue sent `project`, `summary`, `issuetype`, `description`, `labels`,
  `parent` and `priority` and silently discarded the rest — `assignee` most
  visibly, but `components`, `fix_versions`, `affects_versions` and
  `story_points` went the same way. `diff` had promised to send them, `push`
  reported clean success, and the values were gone from the rewritten file with
  nothing saying so; the only way to notice was to re-read the file after every
  create.

  The cause was two independent lists of what a frontmatter field becomes on the
  wire: a field handled for updates was simply absent from the create path.
  There is now one mapping, read by both, and a test asserts every editable
  field is answered by it — sent, carried by another operation, or refused out
  loud.

- **A field push cannot send now says so instead of reporting success.** `epic`
  and `links` are in the file format and `diff` calls them sendable, but push
  has no call for either and never mentioned it. Both now produce a warning
  naming the field and the issue. They are still not sent — that is a feature,
  not a fix — but a push no longer claims to have done something it did not.

- **`push --dry-run` shows the operations that follow a create.** Moving the new
  issue into its sprint, and transitioning it to a status the workflow does not
  start in, happen after the create call and were invisible until the file came
  back. The plan now lists them, and a real run reports each one, so the plan
  and the outcome line up operation for operation.

## [0.1.0] — 2026-08-28

The first release: the whole offline-first cycle — `init`, `fetch`, `pull`,
`diff`, `push` — plus a usability pass over the CLI surface, covering what the
flags are called, what happens before something destructive, what an error says,
and what the docs claim.

### Breaking

- **`jired agent-docs` is now `jired init-agents`.** It no longer only writes
  docs: it also writes the permission files that let an agent run the commands
  that cannot change anything, and a name saying "docs" hid half of what it
  does. `jired init --no-agent-docs` is likewise `--no-agents`, the JSON field
  `workspace.agent_docs` is `workspace.agent_files`, the schema is
  `jired/init-agents/1`, and `doctor`'s `agent-docs` check is `agents`.

- **Connection flags moved to the commands that read them.** `--url`, `--token`,
  `--email`, `--auth`, `--deployment` and `--insecure-store` are now options of
  `jired init` and `jired doctor` instead of global flags. Elsewhere they were
  accepted and silently ignored, so `jired pull --url other` looked like it
  switched servers while using the stored account.
- **`--profile`, `JIRED_PROFILE` and `workspace.profile` are gone.** Nothing read
  them — the session store hardcodes the `default` profile — so they promised a
  feature that did not exist. They return with multi-profile support.
- **`clean --regroup` removed.** It returned before ever looking for orphans,
  disabling the command's own purpose, and duplicated `jired doctor --regroup`,
  which is now the way to rebuild grouping folders.
- **`diff --all` replaced by `diff --against base|remote`.** `--all` widens the
  scope on every other command; on `diff` it selected a comparison. The old
  spelling still parses but is hidden and deprecated.
- **`jired push` now asks before sending.** An interactive push prints the plan —
  the same lines `--dry-run` produces — and asks `send N operation(s) across M
  issue(s)?`. `-y` and non-interactive runs skip the question, so scripts are
  unaffected.
- `jired doctor` previews its repair list and asks before renaming files,
  rewriting config or moving credentials. `-y`, `--no-input` and `--dry-run`
  behave as before.
- `projects`, `boards` and `sprints` lost `--refresh`, which was a no-op, and
  `boards --project` is now `boards --for-project` (the old name shadowed the
  global `--project`).
- `search --pull` and `resolve --field` are hidden and now fail immediately with
  exit 2 instead of exit 1 after doing part of the work; neither is implemented.

### Fixed

- **A subtask whose summary ends in a space is no longer a permanent
  difference.** `## Children` is line-based, so reading a file back trims the
  title the snapshot still held: `diff` reported every issue with such a child as
  modified while `status` called the workspace clean and `push` had nothing to
  send — with no user edit involved, on a section a push cannot act on anyway.
  The title is now trimmed where it is built from the server, which is what the
  checklist already did to every title of its own, and again where the line is
  written, so what jired writes it reads back unchanged. No file is rewritten:
  the difference stops being reported at once.

- **`-v` shows the REST paths it always claimed to.** The flag is documented as
  revealing "REST paths, pids, causes" and no request was ever logged, so the way
  to find out whether a call had even been made was to read the source — which is
  the question a debug flag exists to answer. Every request now logs its method
  and path at `-v`, with the status and elapsed time when it returns, and the
  request body at `-vv`.

- **`push` no longer refuses an issue the server has not touched.** Jira reports
  `updated` to the millisecond and the snapshot in `state.db` keeps whole
  seconds, so the same instant reached the staleness check spelled two ways and
  every push against an issue whose `updated` had a non-zero millisecond was
  refused as a conflict — with a message printing what looked like two identical
  timestamps. `pull` could not clear it, because snapshot and server really did
  agree; only `--force` got through. The check now compares whole seconds, which
  is the precision both sides have.

  Its message also spells the offset on both timestamps (`2026-08-28T08:42:10+02:00`)
  rather than printing bare local time, so it can be checked against the UTC
  `jired.base_updated` in the file without doing the subtraction in your head.

### Added

- **`jired version --changelog` prints the changelog the binary was built
  from.** It is compiled in, so the question that follows "which version is
  this" no longer needs a checkout to answer — and answers it for *that* binary,
  rather than for wherever a `CHANGELOG.md` beside it has got to. `jired version`
  on its own is what `--version` prints; `--json` reports both as
  `jired/version/1`, with `changelog` null unless it was asked for.

- **`jired sprint add` and `jired sprint remove` move issues between sprints.**
  The scriptable single-field commands for an issue's sprint, alongside
  `transition`, `assign` and `comment`, and staging the same way — the
  frontmatter is written, `status` and `diff` show it, `push` sends it, `--push`
  sends it now:

  ```sh
  jired sprint add PROJ-142 PROJ-150 --sprint "Sprint 44"
  jired sprint remove PROJ-142            # back to the backlog
  ```

  `--sprint` takes a name or an id, and a name no board knows is an error while
  the typo is on screen rather than a warning after the push has skipped the
  issue. An issue already in the sprint is said so, not staged. `--json` reports
  it as `jired/sprint-move/1`.

  `jired sprint create --issues K1,K2 [--push]` does both in one command, since
  creating a sprint is almost always followed by filling it.

- **`jired init` grants agents the commands that only read.** Setting a
  workspace up now writes `.claude/settings.json` and
  `.codex/rules/default.rules` alongside `CLAUDE.md` and `AGENTS.md`, so Claude
  Code and Codex can run `jired status`, `jired diff`, `jired log`,
  `jired report`, `jired search`, `jired fetch`, the `--dry-run` form of `pull`,
  `push`, `reset`, `clean` and `doctor`, and the rest of the read-only surface
  without stopping to ask. An agent that has to be approved before every
  `jired status` is an agent nobody lets near the workspace, and approving each
  one by hand is how a blanket approval ends up granted instead.

  The line is drawn at "sends nothing to Jira and writes nothing into the
  working copy" — a refresh of the read-only snapshot under `.jired/` is
  allowed, since no file you edit depends on it — and every writing command is
  left out. One table in the source produces the allow-list, the Codex rules and
  the table in the generated docs, so the three cannot disagree; a test proves
  every granted command still exists and that no writer is on the list.

  Claude's file is merged rather than rewritten: entries jired did not put there
  survive, including ones for commands it no longer generates. Codex's rules
  live between `# BEGIN jired` and `# END jired`, so hand-written rules in the
  same file survive too, and Codex applies them once the project's `.codex/`
  layer is trusted. `jired doctor` refreshes both when they fall behind the
  binary, and `jired init-agents --no-docs` / `--no-permissions` rewrite one
  half on its own.

- **`jired sprint create` makes a sprint.** A form when a terminal can draw one,
  and `jired sprint create "Sprint 44" --board 12 --start 2026-09-01 --end
  2026-09-15 --goal "…"` when it cannot; `--json` reports it as
  `jired/sprint-create/1`. A sprint has no file to stage it in, so this is the
  one write that goes straight to the server rather than waiting for `push` —
  which is why it has a `-n/--dry-run` of its own that prints the exact call.
  Jira takes both dates or neither, so an end without a start is refused rather
  than sent and silently dropped, and the new sprint is always `future`.

  The form prefills the name the board is due — a board whose last sprint is
  `Sprint 42` is offered `Sprint 43`, renumbered when you change the board and
  left alone once you type over it — and offers the dates a sprint usually runs
  between. It says when a name is already taken on that board rather than
  refusing it, because Jira allows it.

- **`sprints --board` takes a name, and a project with one board needs no
  `--board` at all.** `jired sprints --board "Platform Board"` used to ask the
  server for a board by that literal id and fail; `jired sprints` with nothing
  named used to exit 7 even when there was only one board it could have meant.
  An id still goes straight through, so a board outside the workspace project is
  still addressable.

- **Colour across the read commands, and a `--no-color` to turn it off.**
  `log`, `search`, `projects`, `boards`, `sprints`, `whoami`, `transition --list`,
  `resolve --list`, `clean` and `doctor` printed plain text; they now follow the
  vocabulary `status`, `diff` and `push` already used — keys cyan, headings bold,
  meta dim, what was there red and what replaced it green, warnings yellow.
  Statuses and sprint states are coloured by Jira's own category rather than
  their names (`new` dim, `indeterminate` yellow, `done` green), so an instance
  that renamed its workflow still reads correctly and a category jired does not
  recognise is left uncoloured rather than guessed at. `jired search --json`
  gains `status_category` alongside `status`.

  Colour was already on for terminals and off for pipes, decided per stream;
  `--no-color` is the spelling every other tool uses, equivalent to the
  `--color never` this one always had. Naming both is a usage error rather than a
  precedence rule to remember, and an explicit `--color always` still outranks
  `NO_COLOR`.

- **Times print in your own timezone.** `jired log`, `jired status`,
  `jired report time` and every message jired writes to a terminal now show
  `2026-08-16 14:03:00` — your clock, no zone marker — instead of the UTC the
  server happened to record. (`report time` still counts whole UTC days, so its
  `2026-08-16 → 2026-08-22` span is unchanged; only the `last fetch` line moved.) What jired
  *keeps* is unchanged and still UTC: `--json` documents, issue files and their
  frontmatter, `.jired/state.db`, and everything sent to Jira, because a record
  has to mean the same thing on every machine that reads it. Where the two meet —
  a worklog's start time, which the `logwork` form shows you and then writes into
  the file — the offset is spelled out, so it reads as the clock you were looking
  at and still names one instant. `--started` and a hand-written `### [new]`
  worklog heading now accept a time with no zone (`2026-08-21 09:00`), reading it
  as yours; one that names its zone is kept exactly as written.

- **`jired log` with no issue reads like `git log`.** It merges every issue's
  history into one newest-first list, each entry tagged with the issue it belongs
  to; naming an issue still narrows to it. The first run fetches the changelogs it
  is missing, and every run after it is offline: freshness is now the issue's own
  `updated` at the time its changelog was cached, so an issue with no history —
  a real answer, not an empty cache — is no longer asked about on every run, and
  one the server has moved on from is refetched exactly once. `jired/log/1` gains
  `scope` and a per-entry `key`, and its top-level `key` is null in workspace mode.

- **The issue picker is a sortable table, and `jired comment` opens it too.**
  `edit`, `comment` and `open` all ask "which issue?" the same way now, on a
  screen showing key, summary, status, priority, assignee, reporter and the ages
  of `updated`, `created` and `viewed`. `^s` moves the sort to the next column
  (pointing the way that column is usually read — newest first for a clock,
  most urgent first for priority), `^r` reverses it, and `^f` narrows the list to
  one status or to a whole status category. Typing still filters on the key and
  the summary alone: an age or an assignee that happens to contain the letters
  typed must not pull a row in. Columns that do not fit are dropped from the
  right, keeping the key, the summary and whichever column is sorted, and rows
  with nothing in the sorted column go last in either direction. `edit` and
  `comment` list only the issues with a file, because that is where they stage
  the change; `open` lists every issue the workspace has a snapshot of, since a
  browser URL needs no file, and leaves out locally created `NEW-*` issues, which
  have no server key to browse. `comment`'s and `open`'s issue arguments are
  optional as a result, so a scripted `jired comment` with nothing after it now
  exits 7 naming what is missing rather than 2 from clap.
- **`ui.issues.sort` and `ui.issues.filter`**, which the picker writes back to
  the workspace config itself, so the list opens the way it was left — set them
  by hand (`jired config set ui.issues.sort priority:asc`) or with `^s`/`^r`/`^f`,
  which are the same thing spelled differently. `config set` rejects a value
  neither can read, naming the columns and the filters that exist.
- A `viewed` column, from a `viewed_at` stamp `state.db` now keeps: when *this
  machine* last went to an issue, written by `open` and by every command that
  stages a change. It is the one thing in that database a `fetch` cannot rebuild,
  which is deliberate — the server does not know it and never will, and losing it
  with the database costs one sort order and nothing else.

- **`jired reset [ISSUES…]`** drops local changes: every dirty file is re-rendered
  from its base snapshot, byte-identical to what the last pull wrote, so the issue
  has nothing left for `push` to send. The mirror of `pull --force` pointing the
  other way — backwards to the last sync rather than forwards to the server. It is
  offline and never reads the working copy to do its job, which makes it the way
  out of an edit that left a file unparseable. Recorded conflicts and the
  pending-op journal go with the edits that caused them, and a card dragged
  between board columns is put back. Staged attachment uploads and locally created
  `NEW-*` issues are reported rather than deleted, because base cannot bring
  either back; `--include-new` opts into deleting the second. `-n/--dry-run` lists
  what would go, field by field; the listing precedes the confirmation, and a
  non-interactive run needs `-y` or exits 7.

- **`jired report time`** — who booked how much time, as a grid of a row per
  person and a column per day, totalled off the `## Worklogs` sections already in
  the working copy, so it answers offline. `--days N` sets the window (whole
  days, today included, default 7) and `--show-issues` opens each person into the
  issues their time went to. In a terminal it is a screen whose keys re-ask the
  question without re-running the command: `i` for the issue level, `+`/`-` for
  the width of the window, `<`/`>` to walk it back over earlier weeks, `t` to
  return to today, `?` for the rest. A pipe, `--json` or `--no-input` gets the
  same grid as a table and as a `jired/report-time/1` document.

- **Install and licence.** `LICENSE-MIT` and `LICENSE-APACHE`, and a README
  install section: `cargo install --git … --locked --bin jired`, Rust ≥ 1.89, and
  what a Linux machine without a Secret Service provider needs.
- `make install` now writes the bash and zsh completions as well as the binary,
  into the XDG user directories, so an upgrade cannot leave a script completing
  flags the binary no longer takes. `make install-completions` refreshes them on
  their own, `make uninstall` removes them, and `BASH_COMPLETION_DIR` /
  `ZSH_COMPLETION_DIR` move them.
- **README sections** for the file format (editable vs read-only vs identity
  frontmatter, `### [new]` comments, checklist semantics, `links:`, `lossy: true`,
  conflict markers), for the ~17 commands it never mentioned, for grouping folders
  and board moves, and a "when something goes wrong" table from exit code to
  cause to command.
- Issue arguments accept a **file path** anywhere a key is accepted:
  `jired comment "PROJ-0142. Fix login flow.md" -m "on it"`.
- Positional `[ISSUES]…` on `fetch` and `pull`, so `jired pull PROJ-1` works like
  `jired push PROJ-1` always did. `--issues` remains as the flag spelling.
- Positional JQL on `search` (`jired search "project = PROJ"`), a
  `showing N of TOTAL` line, an explicit "no issues match", and a warning when
  `--limit` hits the server's 100-result ceiling.
- `jired config path` and `jired config edit`; `config list` names the file each
  value came from; `config set` validates every key against its declared type and
  suggests a near spelling for an unknown key. None of the `config` subcommands
  needs an initialized workspace any more, so the README's own
  `config set creds.storage user_config --global` recipe works before `init`.
- `pull` gained `-n`/`--dry-run`. `push --dry-run` gained `-n` and a visible
  `preview` alias.
- `$VISUAL`/`$EDITOR` support: `comment` without `-m` at a terminal opens an
  editor (empty buffer aborts), and `config edit` opens the config file.
- `create` prompts for what it needs interactively and takes `--push`.
- `--color auto|always|never` (honouring `NO_COLOR`), progress reporting during
  fetch/pull/push, git-style "what to run next" trailers in `status`, and a
  counted summary from `push`.
- `jired help <command>`, root and per-command examples, `st` as an alias for
  `status`, and `next_help_heading` so a command's own flags come before the
  global ones.
- Agent docs gained a conflict-recovery section, the `NEW-<hex>`/templates rules,
  and the `JIRED_SECRET_KEY`/`JIRED_NO_KEYRING`/`JIRED_LOG`/`JIRED_FIXTURES` rows
  that appeared in no table before. The editable/read-only/identity field lists
  are now rendered from the constants the parser enforces, with a test that they
  cannot drift.

### Changed

- `push` exit codes: when every per-issue failure shares one kind, the run exits
  with that kind's own code (all-lossy → 6, all-auth → 3) instead of collapsing to
  1. Mixed causes still exit 1.
- A lossy block is now a failed result for that issue rather than an error that
  aborts the run, so the other issues still push and the report of what already
  succeeded is never discarded.
- `pull --force` and `pull --strategy theirs`, and `resolve --theirs`, list the
  issues whose local edits would be lost and ask before discarding them.
- Errors name the thing that failed and carry a hint: HTTP failures say
  `assignee of PROJ-7: <what the server said> (HTTP 400)` and keep the REST path
  for `-v`, network errors show the innermost cause instead of the whole reqwest
  chain, database errors say *which* database, the lock error names the holding
  pid and when it started, and frontmatter parse errors give a line and column.
- `status --all` lists unchanged issues instead of parsing the flag and ignoring it.
- `--no-input` is honoured from `JIRED_NO_INPUT` and `ui.no_input`, not only from
  the flag.
- `AuthKind` and `Deployment` are proper enums in the CLI, so bad values are
  rejected with the accepted list, and `config <KEY>`/`schema <NAME>` complete.

### Fixed

- **`jired diff` no longer reports sprint history as a change.** `sprint:` is a
  list of the sprints an issue has been through, and only the last of them —
  where the issue is now — is something a push can act on. `status` and `push`
  already knew that; `diff` did not, so a workspace whose files were written
  before jired kept the whole list saw every one of them reported as modified,
  burying the changes that were real under changes nobody could send. The rule
  now lives in one place and all three follow it: an issue that differs only in
  sprint history is not listed, and on an issue that has real changes too the
  row is kept for context, marked `"sendable": false` in `--json` and
  `(history, not sendable)` on screen, and left out of the `--stat` counts.
- **A push that moves an issue rebuilds the grouping folders.** `sprints/`,
  `boards/` and `by-parent/` are views over base, and a push moves base — but
  only `pull` rebuilt them, and only when it wrote a file. Moving an issue into
  a sprint and pushing therefore left `sprints/` describing where the issue used
  to be, and the sprint just created had no folder at all until the next pull
  that happened to write something. The rebuild now runs at the end of a push
  that created, transitioned, re-parented or re-sprinted an issue, and reports
  as `groups` in `--json`. A push that only adds a comment, a worklog or an
  attachment leaves the tree alone, so a card dragged between board columns and
  not yet pushed still survives it.
- `sprint create` says where the sprint's folder will appear and when — a sprint
  with nothing in it has no folder, which reads like the sprint never happened.
- **`jired sprints` stops demanding `--board` when the boards all say the same
  thing.** Several boards over one project's backlog commonly share a sprint
  pool, and every answer to "which board?" was the same answer; the command asked
  anyway and exited 7. It now asks the boards in turn and prints what they agree
  on, stopping at the first one that disagrees — where there really is a choice,
  the error lists the choices exactly as before.
- **`jired boards` fills in `project_key` on Data Center.** The board listing
  leaves the project out there, so `--json` reported `null` for every board and a
  script had no way to tell which board belonged to the project it was working
  in. `boards` now asks the board itself for any that arrived unlabelled — one
  request each, in this command only. It is a column on screen too, which is what
  tells two similarly named boards apart.

  Two endpoints answer this and neither answers on both deployments:
  `location.projectKey` in the board's configuration is a Cloud field that Data
  Center omits from that payload entirely, so reading only it left every DC board
  `null` exactly as before. Each deployment now asks the one that answers it —
  the project listing on Data Center — and falls back to the other. A board whose
  filter spans several projects still reports `null`: one project is an answer,
  several is not one, and naming the first would be a guess a script would act
  on.
- `push --dry-run` no longer panics on a summary containing non-ASCII text (it
  sliced a `String` on a byte boundary).
- `jired status | head` exits 0 instead of panicking on a closed pipe.
- Error messages no longer print their cause twice.
- The `--insecure` and `--insecure-store` warnings go through the normal output
  channel, so `--json` stderr stays a single parseable document.
- `transition` without `--to` no longer emits a result document on stdout *and*
  an error on stderr.
- `--dir` pointing at a non-workspace says so instead of creating
  `.jired/session.db` there and then reporting missing credentials.
- `jired init` against a URL with no Jira behind it says so, instead of "the issue
  may not exist".
- `jired projects` outside a workspace no longer claims "this workspace has no
  stored credentials".
- The exit-5 documentation said "nothing was written"; `pull --strategy merge`
  writes conflict markers *and* exits 5. Corrected in the README and in the
  generated agent docs.
- A failed initial pull no longer turns a completed `init` into an error, and the
  "next:" block still prints. `init` gained `--no-agent-docs`.
