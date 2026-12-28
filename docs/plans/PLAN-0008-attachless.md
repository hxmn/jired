# M8 — Attachless mode (size: M)

**Goal:** a workspace can say it wants no attachment content:
`attachments.mode = attachless`. A pull then makes no attachment request,
creates no attachment folder and writes no stub. What each issue has attached
is still known — name, size, type, author, date — from the issue payload jired
stores anyway, and content arrives only when someone asks for it, by issue or
by file.

Depends on: M3.3, which this narrows. Nothing new is asked of the server: the
metadata is in every issue payload already, and `fetch` already keeps it in
`state.db`'s `attachment` table.

## Status

**Done** — 0.40.1 (M8.1) and 0.41.0 (M8.2–M8.9). Two things moved in the
building, each written down where it happened: `prune`'s reasons gained
`unverified` and `deleted in Jira` beside the three planned (M8.8), and
`attachments pull` with a key the workspace does not have still downloads
nothing rather than failing, since an exit code that changes is **Breaking**
by this project's rules; only the new `--name` form refuses one (M8.5).

The by-hand pass against a real Data Center project under *Verification* has
not been run.

Before this milestone there was one policy, ADR-0005: on `pull`, an attachment up to
`attachments.auto_download_max` (256 KiB) is downloaded, and a larger one
becomes `<name>.jiredstub`, a JSON file in the issue's dot-folder. That is lazy,
not attachless. Setting the threshold to `0` does not get there either: every
attachment still gets a stub and every issue with one still gets a hidden
folder, a zero-byte attachment is still fetched, and a bare
`jired attachments pull` still downloads everything the workspace knows about.
On a project of ten thousand issues with pasted screenshots that is thousands
of requests at 4 rps on Data Center (ADR-0026), and thousands of folders nobody
asked for.

What planning turned up, each one a task below:

- **A downloaded attachment that is then deleted in Jira is uploaded back.**
  Reproduced on 2026-11-30 against the Data Center fixtures: `pull` (which
  downloads `ldap-audit.log`), remove the attachment on the server, `pull`
  again. The pull reports `attachments -1` and, in the same breath, the issue
  as locally edited; `push --dry-run` plans `upload_attachment ldap-audit.log`.
  `StateStore::replace_attachments` forgets the row, the file stays in the
  folder, and `pending_uploads` takes any file the table does not name for one
  the user dropped in. This is a bug in lazy mode today, it is not caused by
  this milestone, and attachless needs the same bookkeeping to tell a download
  from a staged file (M8.1).
- **A forgotten attachment's stub stays for ever.** Read from the code, not
  run: nothing in `sync_folder` removes the stub of an attachment the server no
  longer lists (M8.1).
- **Nothing records what an uploaded file was.** `mark_attachment_downloaded`
  has one caller, the download. A file jired uploaded sits in the folder with
  no hash on its row, so nothing can later say the local copy and the server's
  are the same bytes (M8.1).
- **No command needs an attachment's bytes for its own work.**
  `JiraApi::download_attachment` has two callers: `sync_folder`, from `pull`,
  and `attachments pull`. Push reads only local files; rename, reset, clean,
  status and diff look at names. So "download only when it has to" comes down
  to "download when asked", and the mode is a gate at one call site (M8.3)
  plus a way to ask precisely (M8.5).
- **The issue file does not depend on what is downloaded.** `render_issue`
  writes the `## Attachments` lines and the embedded-image targets from the
  payload alone. The mode therefore needs no second rendering, and switching
  it cannot dirty a file. A test should hold that, because it is the property
  everything else leans on (M8.3).
- **`init` pulls.** Without a way to choose the mode at `init`, a new
  workspace downloads before anyone can set anything (M8.2).
- **The stub is the only place an attachment's author is shown.**
  `attachments list` prints key, id, name, size, type and whether the content
  is here; `author` and `created` are in `state.db` and nowhere in its output.
  Without stubs they would be out of reach (M8.4).
- **Content can be asked for by issue, never by file**, and never previewed:
  `attachments pull` has no `--dry-run` (`PLAN-0020-usability-review.md` §F says so too). For
  "only what I need" the grain has to be one file, and the cost has to be
  visible before it is paid (M8.5).
- **Content cannot be given back.** Nothing removes a downloaded copy. A
  workspace that turns attachless after a year keeps its gigabytes (M8.7,
  M8.8).
- **`SPEC-0002-markdown-format.md`'s example file shows a note jired never wrote**:
  `(stub — run jired attachments pull PROJ-142)`. The line carries the size
  and nothing else (M8.9).

## Acceptance criteria

- [x] With `attachments.mode = attachless`, `pull` makes no attachment request, creates no dot-folder and writes no `.jiredstub`, on Cloud and on Data Center fixtures
- [x] The issue files a pull writes are byte-identical in both modes, and changing the mode leaves `status` clean
- [x] `jired attachments list --json` says, offline, everything a stub said and more: id, name, size, type, author, created, whether the content is here and where
- [x] `jired attachments pull ISSUE --name FILE` fetches exactly one file, verified by size and recorded by sha256; `--dry-run` names what would be fetched and its total size without a request
- [x] In attachless mode a bare `jired attachments pull` is exit 2 naming `--all`; in lazy mode it does what it did
- [x] A file staged with `attach`, or dropped into the dot-folder, uploads on push in attachless mode exactly as in lazy mode
- [x] An attachment deleted in Jira is never uploaded back from the copy jired downloaded or uploaded, in either mode; a copy the user changed is kept and offered as an upload
- [x] `jired doctor` brings an existing workspace's folders into line with the mode, and `jired attachments prune` frees downloaded content without ever deleting a file the server does not have
- [x] `init --attachless` creates a workspace whose first pull is already attachless
- [x] The default stays `lazy`: an existing workspace behaves exactly as before until it is told otherwise

## The two modes

| | `lazy` (default, ADR-0005) | `attachless` |
|---|---|---|
| `pull` | downloads ≤ `auto_download_max`, stubs the rest | no request, no folder, no stub |
| `## Attachments` lines, images and `[^file]` links in the text | written from the payload | the same bytes |
| Where the metadata is | `state.db`, the file's section, the stub | `state.db`, the file's section |
| `attachments list` | `downloaded` or `stub` per file | `downloaded` or `not downloaded` per file |
| `attachments pull` with no issue | every missing file in the workspace | exit 2, hint: name issues or pass `--all` |
| `attachments pull ISSUE… [--name F]` | fetches | fetches |
| `attach`, or a file dropped in the folder, then `push` | uploads; the copy stays | uploads; the copy stays ⚠ |
| `doctor` | writes a stub where content and stub are both missing | removes stubs and the folders that leaves empty |
| `attachments prune` | content → stub | content removed, an emptied folder with it |
| `attachments.auto_download_max` | the eager threshold | ignored, as its documentation says |

The link in `## Attachments`, and an embedded image in a description, point
into the dot-folder in both modes. In attachless mode the target is not there
until it is fetched, so a Markdown viewer shows a broken image. That is the
cost of the file not depending on local state, and it is the right way round:
a file that changed when content was downloaded would read as edited.

## When content is downloaded

In attachless mode, exactly here and nowhere else:

1. `jired attachments pull ISSUE…` — every missing file of the issues named.
2. `jired attachments pull ISSUE --name FILE` — one file.
3. `jired attachments pull --all` — the whole workspace, said out loud.

Nothing downloads as a side effect: not `pull`, not `init`, not `edit`,
`show` or `open`, not a push that renames the issue. A test holds this the way
M8.3 describes, by serving no attachment bodies at all.

A file the user puts in the folder is not a download and is never refused.
Attachless is about what jired fetches, not about what an issue may hold.

## Tasks

Each task is one commit that builds and passes on its own: `cargo test
--all-targets`, `cargo fmt --check`, `cargo clippy --all-targets -- -D
warnings`. M8.1 is a fix with no new surface and ships first, as its own patch
release. M8.2–M8.7 are one change set and one minor release, the release commit
(version, changelog, lockfile) last. M8.8 is a new command and may go with them
or follow as its own minor.

### M8.1 A deleted attachment is not uploaded back (fix, patch release)
- [x] The test first, in `tests/e2e.rs` on the Data Center fixture: `pull`, empty the issue's `attachment` list in the fixture and move `updated` on, `pull`, then `status` is clean and `push --dry-run` plans no `upload_attachment`. It fails today
- [x] Migration in `store/state.rs`: `ALTER TABLE attachment ADD COLUMN deleted_remote INTEGER NOT NULL DEFAULT 0`, as `comment` has. `replace_attachments` keeps an unlisted row that has a `sha256` as a tombstone and deletes one that has none, as now. `attachments()` leaves tombstones out, so `list`, `render` and the upload check see what they saw
- [x] `fetch` never touches files, so the tombstone has to hold between a fetch and the pull that follows: `pending_uploads` does not offer a file whose name and sha256 match one. Only a file whose name matches is hashed
- [x] `pull`, for each issue it writes: a local file matching a tombstone is removed and the tombstone dropped; a file of that name with different bytes is the user's, stays, and becomes the staged upload it is. The stub of every name in base's `## Attachments` and not in the server's goes too
- [x] A confirmed upload records the sha256 of the bytes sent on the new row (`downloaded = 1`), so a file jired uploaded is covered by the same rule
- [x] Unit tests beside `pending_uploads` and `replace_attachments`: tombstone kept, tombstone ignored by `attachments()`, a changed file still offered
- **Done when:** the e2e test passes, and reverting the `pending_uploads` change alone makes it fail.

### M8.2 The setting
- [x] `KeyDef` `attachments.mode`, env `JIRED_ATTACH_MODE`, `Kind::Enum(&["lazy", "attachless"])`, no flag, not asked; `("attachments.mode", "lazy")` in `config::DEFAULTS`, so `init` writes it with its comment and `doctor` adds it to an older config
- [x] One reader, `sync::attachments::Mode::from_context`, so no second call site spells the string
- [x] `auto_download_max`'s doc says it applies in lazy mode only
- [x] `init --attachless` writes `mode = "attachless"` before `init`'s own pull runs. No prompt: the four askable values stay four
- [x] `config set attachments.mode attachless` on a workspace that holds stubs or downloaded content says how many, and that `jired doctor` and `jired attachments prune` deal with them
- **Done when:** `config list` shows the key with its source, `config set attachments.mode nope` is exit 2 naming both values, and a fresh `init`'s config holds `mode = "lazy"` under `[attachments]`.

### M8.3 `pull` fetches nothing
- [x] `sync/pull.rs`: the attachment pass is skipped in attachless mode — no client call, no `create_dir_all`, no progress bar. `--no-fetch` keeps meaning what it means
- [x] e2e, both deployments: `init --attachless`, delete the fixture's `attachments/` directory so that any download would be a warning, `pull`. No warning, no dot-folder, no `.jiredstub`, and `## Attachments` lists the file with its size
- [x] e2e, mode independence: the same fixtures pulled in a lazy and in an attachless workspace give byte-identical `.md` files; then `config set attachments.mode` each way leaves `status` clean
- [x] `tests/scale.rs` (ignored by default): give the generated issues an attachment each and serve no bodies. The attachless pull writes no folder and no warning, and its time per issue stays what the run without attachments reports
- **Done when:** the three tests pass, and removing the gate fails the first with a `cannot download` warning.

### M8.4 Metadata without the stub
- [x] `attachments list` rows gain `author`, `created` (UTC, ADR-0022) and `file`: the content's path relative to the workspace when it is here, `null` when not. `schemas/attachments.json` gains the three; `downloaded` stays
- [x] Human output: `not downloaded` where there is no stub file, `stub` where there is one, `downloaded` otherwise, and a last line with the count and total size of what is not here
- [x] `list` stays offline: a test runs it with the fixture directory removed
- **Done when:** in an attachless workspace `attachments list PROJ-142 --json` validates against the schema and carries every field `Stub` had.

### M8.5 Asking for content
- [x] `attachments pull ISSUE --name FILE` (repeatable): the name as `attachments list` prints it, or the attachment's id. With `--name`, exactly one issue; a name the issue does not have is exit 2 listing the ones it has
- [x] `--all`, and in attachless mode exit 2 when neither an issue nor `--all` is given, with both in the hint. Lazy mode keeps the bare form, and a key the workspace does not have still downloads nothing; only with `--name` is that exit 2
- [x] `--dry-run`: what would be fetched and the total size, no request, no lock taken for writing
- [x] Each `downloaded` row carries `file`, so an agent can read what it asked for without building the path. `schemas/attachments-pull.json` gains `file` and `dry_run`
- [x] The folder is created by the download, not before it: a refused or failed pull leaves no empty dot-folder behind
- **Done when:** in an attachless workspace, `attachments pull PROJ-142 --name login-trace.har` leaves exactly that file, `attachments list` reports it downloaded with its path, and a second run downloads nothing.

### M8.6 Uploads in an attachless workspace
- [x] e2e: `init --attachless`, `pull`, `attach PROJ-142 notes.txt`, `push`. The upload is `done`, the folder holds `notes.txt` and nothing else, `list` shows it downloaded and the fixture's own attachment not
- [x] The next `pull` (the server's `updated` moved) still writes no stub for the other attachment
- [x] `status` and `reset` report a staged upload as they do in lazy mode
- **Done when:** the test passes on both deployments. No code change is expected here; if one is needed, the reason goes in the commit.

### M8.7 An existing workspace changes mode
- [x] `doctor` check `attachments`: in attachless mode, remove every `.jiredstub` and each dot-folder that leaves empty; count the downloaded content left and its size, and name `jired attachments prune`. In lazy mode, write the stub for each attachment that has neither content nor stub. Offline in both directions. `--dry-run` reports and changes nothing
- [x] A dot-folder holding anything else — a staged upload, a file jired does not know — is never removed
- [x] `schemas/doctor.json`: `attachments` joins the check names its `name` field lists
- **Done when:** a lazy workspace with one stub and one downloaded file, switched to attachless and run through `doctor`, has no stub, still has the downloaded file, and `doctor` run again reports nothing to do; switched back, the stub returns.

### M8.8 `jired attachments prune [ISSUES…] [--all] [-n|--dry-run] [-y]`
- [x] Frees content the server certainly has: a file is removed only when its row is live, has a `sha256`, and the file on disk hashes to it. Anything else is kept and listed with the reason: `staged`, `changed locally`, `unknown to the server`
- [x] Lists before it asks, as `reset` and `clean` do; non-interactive without `-y` is exit 7; no issues and no `--all` is exit 2
- [x] Lazy mode leaves a stub where the content was; attachless removes the folder when it ends up empty
- [x] `schemas/attachments-prune.json`, registered in `cmd::schema::SCHEMAS`: `{"removed":[{key,filename,size}],"kept":[{key,filename,reason}],"freed":BYTES,"dry_run":false}`
- [x] A workspace pulled before M8.1 has downloaded rows with a hash and uploaded rows without one. The second kind is kept as `unverified` — "unknown to the server" was wrong, the server has it — and the hint says to remove it by hand and fetch the server's copy with `attachments pull --name`, since `attachments pull` skips a file that is present. jired's own copy of an attachment Jira dropped is kept as `deleted in Jira`: the next pull removes it, and it is not content the server has
- **Done when:** after `prune --all -y` in a workspace holding a download, a staged file and a locally changed download, only the first is gone, and `attachments pull` brings it back byte for byte.

### M8.9 Docs, contract, plan, version
- [x] `docs/specs/SPEC-0001-commands.md`: `attach` / `attachments` rewritten for `list`'s fields, `pull --name/--all/--dry-run`, `prune`; the mode in the configuration section
- [x] `docs/specs/SPEC-0002-markdown-format.md` §Attachments: both modes; the example file's attachment line as jired writes it
- [x] `docs/architecture.md`: the `attachment` table as it is now (`content_url`, `deleted_remote`), and that `pull`'s attachment pass depends on the mode
- [x] `src/cli/cmd/init_agents.rs`: the dot-folder row and the section rules say a link or image may point at content that is not here, that `jired attachments list KEY --json` says which, and that `jired attachments pull KEY --name FILE` fetches one — true in both modes, so the generated text does not depend on the workspace. The command table there says what `attachments pull` writes and what `attachments prune` deletes, beside `attachments list`, which stays read-only. The agent-docs drift test passes
- [x] `README.md`: an Attachments subsection under Commands (the two modes, turning attachless on, fetching one file, freeing space), a paragraph under Configuration, the commands table
- [x] `docs/plans/README.md`: this row's status, ADR-0005 and ADR-0028 as built, the ⚠ items below settled or removed
- [x] `CHANGELOG.md` and `Cargo.toml`: the fix under **Fixed** in its patch release; the mode, the flags, the new `--json` fields and `prune` under **Added** in the minor. Nothing is **Breaking**: the default is `lazy` and every existing field and flag keeps its meaning
- **Done when:** the verification list below passes and no document describes stubs as the only way a workspace holds attachments.

## Verification

Before each push:

```sh
cargo test --test e2e attach
cargo test --test schema_contract
cargo test --test scale -- --ignored --nocapture   # M8.3 only
cargo test --all-targets
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
```

By hand, once, against a real Data Center project with attachments:

```sh
jired init --attachless          # then: find . -name '*.jiredstub' -o -type d -name '.[A-Z]*-*' | wc -l  → 0
jired attachments list --json | jq '[.attachments[].size] | add'   # what was not fetched
jired attachments pull KEY --name shot.png --dry-run
jired attachments pull KEY --name shot.png && jired status         # clean
jired -vv pull 2>&1 | grep -c /secure/attachment/                  # 0
```

And once: remove the gate in `pull.rs` and watch M8.3's test fail; revert
M8.1's `pending_uploads` change and watch its test plan the upload.

## Risks

| Risk | Handled by |
|---|---|
| The mode leaks into the issue file, and switching it dirties a workspace | The file is rendered from the payload alone; M8.3's byte-identity test |
| `prune` or `doctor` deletes the only copy of something | `prune` removes a file only on a sha256 match with a live row; `doctor` removes only `.jiredstub` files and folders they leave empty; both have `--dry-run`, and `prune` asks |
| The tombstone hides a file the user really means to upload | It matches name **and** hash; a file with other bytes is offered as before, and M8.1 tests exactly that |
| An agent in an attachless workspace reads a dead link as a missing file and reports the issue broken | The generated agent docs say what the link means and which command answers it (M8.9) |
| A bare `attachments pull` in a script breaks when the workspace turns attachless | Exit 2 with the fix in the hint, the CHANGELOG entry, and lazy mode unchanged |
| Cloud's download redirects to the media host and has never been run for real (M7) | Unchanged by this milestone, and attachless makes it rarer; M7.7 and M7.10 still own it |

## Not in this milestone

- **Two attachments with one name.** Jira allows it, and pasted screenshots
  make it common on Cloud. Both map to one path in the folder, so the second is
  never written. It is a fault in lazy mode today and attachless does not make
  it worse; `--name` accepting an id (M8.5) is the first half of an answer.
- **Fetching only what a description embeds** (`attachments pull KEY
  --embedded`). The converter knows the names; worth doing if `--name` proves
  too manual.
- **An `eager` mode** that downloads everything. The enum leaves room for it.
- **Whether dot-folders are gitignored**, open item 4 in the plan README. An
  attachless workspace has few of them, which may settle it.

## Decided

The three items left open by the plan were built as recommended:

1. **Bare `attachments pull` is refused in attachless mode** (M8.5): one typo
   would otherwise undo the mode.
2. **An uploaded file's local copy stays** after a push (M8.6): it is the
   user's file, and `prune` frees it.
3. **The spelling** is `attachments.mode = "lazy" | "attachless"`.
