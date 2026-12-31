# Command specifications

## Global contract

**Flags on every command:** `--json`, `--no-input`, `-y/--yes`, `-q/--quiet`,
`--silent`, `-v/-vv`, `--color auto|always|never`, `--no-color`, `--dir PATH`,
`--config PATH`, `--project KEY`, `--ca-cert PATH`, `--insecure`,
`--fields PATHS`, `--json-compact`. They are
grouped under their own help heading and displayed after the command's own
options.

**Flags instead of a command:** `--version`, `--changelog`, `--full-changelog`,
`--agents-help` and `--help` say what the binary is. They need no workspace, no
server and no setting, and a command beside one of them does not run. `jired`
without a command and without one of them is exit 2. `jired-record`, the
development tool that records fixtures, takes the same flags, `--json`
(`jired/record/1`) and `-v`.

`-q/--quiet` drops the narration and the progress bars. A command that only
reads — `show`, `list`, `search`, `log`, `status`, `schema` and the like — still
prints its answer, which is not narration. `--silent` is the whole
of that plus the two things it leaves behind: the warnings, and the `warn`-level
log where the HTTP retries live — a `jired pull --silent` against a slow server
writes nothing where `--quiet` writes a line per attempt. It is the flag for a
cron job or a CI step that should speak only when something went wrong, so the
error and the exit code survive it: an exit code with no reason is not something
anyone can act on. `JIRED_LOG` still wins over the log floor, somebody who set it
having asked for those lines by name, and `--silent -v` is refused rather than
reconciled. Under `--json` the result document is untouched, warnings included:
silence is about the streams a person reads, and dropping a warning out of the
document a machine reads would be losing it rather than quieting it.

**Connection flags** — `--url`, `--token`, `--email`, `--auth`, `--deployment`,
`--insecure-store` — belong to `init` and `doctor`, the only commands that act on
them. Everywhere else they were accepted and ignored, which read like switching
servers; every other command uses the account `init` stored.

**Instance commands outside a workspace.** A command that only reads the
instance — `projects`, `fields`, `roles`, `groups`, `group show`, `user
show|find`, `filters`, `filter show|run`, `permission-schemes`,
`permission-scheme show`, `issue-types`, `statuses`, `priorities`,
`resolutions`, `link-types` — finds its server as every command does, in the
enclosing workspace (or `--dir`). Where there is none, it looks in the
directories directly under the current one (or `--dir`): the layout of a
workspace per project that `init` already reads its neighbours from. When
their accounts all name one server, the first workspace by name whose
credential is in the keychain or the user credential file lends its account;
one kept in a workspace's own `session.db` (`local_db`) belongs to that
workspace and is not lent — with nothing else there it is exit 3 naming the
workspaces. Several servers is exit 7 with `details.servers`, each `{"url",
"workspaces"}`. No workspace anywhere is exit 2. `fields` reads the cached
definitions inside a workspace and `GET field` outside one. Writes keep
needing a workspace: a change sent to whichever server the directories
happen to name is too implicit.

**Every workspace at once.** `status`, `fetch`, `pull`, `doctor` and
`init-agents` take `--all-workspaces`: run from the directory that holds a
workspace per project, they run in each workspace directly under it — each
directory holding a `.jired/config.toml`, listed again on every run, sorted
by name — one after another, each with its own lock, as if run with `--dir`
naming it. Nothing is stored at the root. Inside a workspace, or with no
workspace under the directory, the flag is exit 2 saying where it works.
Bare `jired pull` in the holding directory stays an error, since choosing
every workspace is not something to guess: exit 2 saying the directory holds
N workspaces but is not one itself, with the hint naming them and the two ways
on — `jired pull --dir KEY`, and `--all-workspaces` for the commands that take
it — and `details.workspaces` listing them under `--json`. Every command that
needs a workspace says so there, not `jired init`. A workspace that fails
does not stop the rest, and the exit code is the highest any of them gave.
The human output is a `==> DIR (PROJECT)` section per workspace with the
command's own output, then a line per workspace (`ok` or `exit N (kind)`) and
a count. With `--json` it is one document,
`{"schema":"jired/workspaces-run/1","command":"status","results":[{"dir","project","exit","document"}]}`,
`document` being the command's own document for that workspace or the
`jired/error/1` document it failed with; `--fields` and `--json-compact` apply
to this outer document, so `results.document.dirty` reaches into each. Flags
pass through to every workspace, except what names one project or one
server: `--project` is exit 2 with it (it, and `JIRED_PROJECT`, outrank each
workspace's own project — the variable cannot be refused, so a warning names
each workspace it overrides), and the parser refuses it beside issue keys,
`--jql`, `--sprint` and `--board` on `fetch`/`pull` and the connection flags
on `doctor`. A prompt — `doctor`'s repairs, `pull --force`'s overwrite — is
asked in each workspace's section, as it would be there. `push` has no such
flag: a push is reviewed one workspace at a time.

**Env vars:** `JIRED_URL`, `JIRED_EMAIL`, `JIRED_TOKEN`, `JIRED_AUTH`,
`JIRED_DEPLOYMENT`, `JIRED_PROJECT`, `JIRED_NO_INPUT`, `JIRED_SECRET_KEY`,
`JIRED_NO_KEYRING`, `JIRED_CREDS_STORAGE`, `JIRED_CA_CERT`, `JIRED_INSECURE`,
`JIRED_LOG`, `JIRED_NO_TUI` (forms fall back to line prompts or `$EDITOR`),
plus standard `HTTPS_PROXY`/`NO_PROXY`. `JIRED_FIXTURES` swaps the
server for a recorded fixture directory only in a build with the `fixtures`
feature, which the tests turn on and an installed binary does not have.
`config::keys::KEYS` is the full list of settings and `keys::ENV_ONLY` the
variables that are not settings; both feed the help text and the agent docs.
(`JIRED_NO_TUI` is missing from `ENV_ONLY` — the backlog.)

`--profile`/`JIRED_PROFILE`/`workspace.profile` were removed: nothing read them
(the session store hardcodes the `default` profile). They come back with
multi-profile support, not before.

**Colour:** on when the stream is a terminal, off when it is a pipe, decided per
stream (stdout can be redirected while stderr is not). `--no-color` is the
shorthand for `--color never` and conflicts with `--color`, so naming both is a
usage error rather than a precedence rule to remember. `NO_COLOR` and `TERM=dumb`
turn `auto` off; an explicit `--color always` outranks them, because it is a
preference someone just typed rather than one a profile set months ago. The
vocabulary is `style.rs`: issue keys cyan, headings bold, meta and hints dim,
what was there red and what replaced it green, warnings yellow. Statuses go
through `style::status`, which colours by Jira's category — `new` dim,
`indeterminate` yellow, `done` green — and leaves a category it does not
recognise uncoloured rather than guessing. Every column is padded *before* it is
painted: escape codes count towards a format width and would knock the following
columns out of line.

**Timestamps:** what jired *keeps* is UTC — `state.db`, issue files, API payloads
and every `--json` document — because a record has to mean the same thing on
every machine that reads it. What jired *prints* is the reader's own timezone:
`2026-08-16 14:03:00`, no zone marker, because on a screen UTC is a subtraction
the reader has to do and the offset is one they already know. The pair is
`model::format_timestamp` and `model::format_local`; anything going to a terminal
or a TUI uses the second. Where a printed value is also a record — a worklog's
start time, which the form writes into the issue file — `format_local_iso` keeps
the offset, so it reads as the author's clock and still names one instant.
`parse_local_timestamp` is the other direction: it fills in the reader's zone
when they leave it out, which they will, having just been shown a time without
one, and never second-guesses an explicit zone.

**Addressing an issue:** any command that names an issue accepts its key (any
case) or the path to its file — `jired comment "PROJ-0142. Fix login flow.md"`.
`fetch`, `pull`, `push`, `diff`, `resolve`, `reset` and `attachments pull|list|prune` take a
comma- or space-separated positional list; `--issues` survives on `fetch`/`pull`
as the same thing spelled as a flag.

**Resolution chain (highest first):** CLI flag → `JIRED_*` env → the file
`--config PATH` names (source `extra-config`) → `.jired/config.toml`
→ `$XDG_CONFIG_HOME/jired/config.toml` → built-in default → prompt. `--no-input` (or
non-TTY) disables the last rung; a missing required value then exits 7 with a JSON
error on stderr. Only `server.url`, `auth.email`, `auth.token` and
`workspace.project` are ever prompted for: a setting with a default is answered by
that default rather than by a question, so no command interrogates the user about
TLS, link style or attachment limits.

**Exit codes:** `0` ok · `1` generic · `2` usage · `3` auth · `4` network ·
`5` conflict · `6` lossy blocked · `7` missing value (non-interactive) · `8` locked ·
`9` corrupt state · `10` unsupported server, or a change it accepted and did
not apply (`--verify`, read-backs).

**`--json` mode:** stdout carries exactly one versioned result document
(`"schema":"jired/<name>/1"`); stderr carries the structured error and nothing
else:
`{"schema":"jired/error/1","code":5,"kind":"conflict","message":"…","details":{}}`.
Narration and warnings are suppressed — mixing prose into stderr would make the
error document unparseable, so commands that model warnings carry them inside
their result document instead. Ordering is deterministic in all outputs. A
section below that shows no `JSON:` line still emits a schema'd document:
`jired schema <name>` prints it, and `schemas/` is the authority over any
shape written here.

`--fields PATHS` keeps only the named paths and `--json-compact` drops nulls and
empty collections. Both are opt-in: dropping keys by default would break every
schema's `required` list, and the bytes matter to a caller reading three values,
not to everyone. A path walks objects and maps over arrays — `results.ok` keeps
the `ok` of every result — two paths under one head merge, a path nobody has is
left out rather than being an error, and `schema` survives both, because a
document that cannot say what it is has stopped being one. A shaped document is
deliberately no longer schema-valid.

## Commands

### `jired init`
`jired init [--url U] [--token T] [--email E] [--auth api-token|pat|basic|cookie|oauth2] [--deployment cloud|datacenter] [--insecure-store] [--project KEY] [--no-pull] [--force] [--no-agents] [--attachless]`
Interactively a three-question wizard — URL, identity, project — and nothing else:

* the URL decides the deployment (`*.atlassian.net`/`*.jira.com` → Cloud, anything
  else → Data Center) and the deployment decides the credential (Cloud: email + API
  token; Data Center: personal access token). The server's own `serverInfo` corrects
  the guess before anything is written. A pasted page is cut to its site — a
  Cloud host loses its whole path, a Data Center one only the part from Jira's
  own pages (`/browse/…`, `/secure/…`, `/projects/…`) on, keeping a context
  path such as `/jira` — and the host is lower-cased, so one site is one
  server however it was typed. A Cloud site is always `https://`: Cloud
  answers plain http with a redirect, after the credential has crossed the
  network in the clear. A 401 from a request a redirect took to another site
  names the redirect and the URL to use instead of the credential, which the
  client drops crossing sites (still exit 3).
* the token prompt links to the page that mints one, and offers to open it.
* a failed sign-in re-asks rather than aborting: re-enter the token, switch
  deployment, change the URL, or stop.
* an untrusted TLS certificate is fetched and shown — subject, issuer, validity,
  SHA-256 fingerprint — and pinned to `.jired/trusted-ca.pem` if the user accepts it
  (trust-on-first-use). An expired or wrong-hostname certificate is reported as
  unpinnable rather than half-trusted. Later runs reuse the pinned file silently.
* the project picker lists keys, filters on typing, and accepts an empty answer as
  "every project I can see".

* with no `--url`, `server.url` comes from the workspaces in the directories
  beside `--dir` — the place someone adding a project keeps the others — when
  they all name one server; their `server.deployment`, `auth.kind` and
  `auth.email` come along where they all agree, and never over a flag, the
  environment or a config file. Several servers there is exit 7 with each one
  and the workspaces using it under `details.servers`, before anything is
  written; interactively they are offered as a list with "Another Jira" last.
  The machine itself keeps no list of servers to read instead: a keychain
  cannot be enumerated.
* `creds.storage` decides where the credential goes — `keychain`, `local_db`
  (`.jired/session.db`), or `user_config` (`credentials.toml` in the user config
  directory, shared by every workspace). Unset means keychain-if-available. An
  existing credential for the same host and identity in a shared store is reused
  instead of asked for, except under `--force`.

Then: `GET /myself` verify → `.jired/`, a fully documented `config.toml` (every
setting, including the ones at their default), `.gitignore` entry,
`CLAUDE.md`/`AGENTS.md` and the agent permission files (unless `--no-agents`) →
optional initial pull. A
failed initial pull is a warning, not a failed init: the account is stored and the
closing hint says to run `jired pull`. The output ends on the workspace's state the
way `status` reports it — `nothing to push, no conflicts`, or the staged, dirty and
conflicted lists — rather than on "next: jired status"; JSON carries the same lists
under `state`, with `clean` for the one-word answer.
Errors: 3 bad creds; 7 missing url/token with `--no-input`. The sign-in happens
before anything is written, and a run that fails anyway — a credential that cannot
be stored where `creds.storage` says, say — removes what it made: `.jired/`, and
`--dir` itself when the run created it. A directory that existed keeps everything
else it held.
JSON: `{"schema":"jired/init/1","account":{…,"tls":{…}},"workspace":{…},"pulled":{…},"state":{"clean":true,…}}`.
Agent example:
`jired init --url https://x.atlassian.net --email a@b.c --token "$JIRED_TOKEN" --project PROJ --no-input --json`;
beside an existing workspace, `jired init --dir ../DELTA --project DELTA --no-input`.
`init -h` ends with what is filled in when left out — `--dir` created, `--url`,
`--deployment`, `--auth`, `--email` and `--token` worked out — and a call without
prompts, because each of those used to be learned by trying it.
Where the directory holding the new workspace has a root `CLAUDE.md` or
`AGENTS.md` carrying jired's `jired-workspaces` block (`init-agents`), that
block is rewritten so its table lists the new workspace too, unless
`--no-agents`; a file without the block is not jired's and is left alone. The
rewritten paths are `workspace.root_agent_files`, absent when there were
none; a refresh that fails is a warning, not a failed `init`.

### `jired fetch`
`jired fetch [ISSUES…] [--jql Q] [--sprint S] [--board B] [--issues K1,K2] [--updated-since TS] [--full] [--slim] [--all-workspaces]`
`--all-workspaces` fetches in every workspace under the holding directory
(Global contract); it conflicts with the issue keys and the three scopes, each
of which names something in one project.
Incremental by default (`updated >= last_fetch − 5min` skew buffer); paginated
(100/page, 4 parallel); 429/`Retry-After` aware (ADR-0026). Updates remote snapshot only —
never touches files. Resumable after network failure.
`last_fetch` is when the whole project was last read, so only a fetch of the
whole project moves it — not one of named issues, a query, a sprint, a board or
`--updated-since`, which read part of it; and issues named by key are read
whatever their `updated`, not only since `last_fetch` — each by `GET
/issue/{key}`, not through the search, whose index is eventually consistent and
on Cloud answers a key it lacks with an empty page. A named key the server does
not have is a warning, and all of them missing is exit 2 naming them under
`details.missing`. A sprint or board fetch
also no longer marks the issues outside it deleted.
The `last_fetch − 5min` literal is written as the wall time in the zone Jira
reads JQL dates in — the profile's, not UTC — taken from the offset the server
rendered the newest stored `updated` in (`…+0100`), since `/myself.timeZone`
has been seen to disagree with what JQL actually uses. A UTC literal was read
hours late west of Greenwich, and the updates in between never arrived. With
nothing stored to read an offset from, it is UTC.
`--updated-since` takes an ISO-8601 timestamp, a wall time or a date (read in
the reader's own zone, like every time jired is given), or a time ago — `2h`,
`30m`, `3d`, `1w` — and goes into the JQL the same way as the watermark.
Anything else is exit 2 before a request is made: pasted in as typed, Cloud
answered `updated >= "2h"` with an empty page rather than an error.
A parent's sub-task list — what `## Children` is rendered from — is then brought
in line with the sub-tasks stored on their own: Jira does not move a parent's
`updated` when a sub-task is created under it, moved, renamed or resolved, so an
incremental fetch never brings the parent back. Of a parent and a sub-task, the
snapshot fetched later is believed; a sub-task the store has no copy of stays as
the parent listed it. A parent whose list changed is *behind* in `status` and is
written by the next `pull`, merged like any server-side edit.
JSON: `{"schema":"jired/fetch/1","fetched":123,"changed":17,"deleted":2}`.
A fetch of the whole project — no issues, no query, sprint, board or
`--updated-since` — also reads the project's permission scheme, unless
`permissions.sync` is `false`, and reports it as `permission_scheme`:
`{"status":"refreshed"}`, `"unchanged"`, or `"unavailable"` with the server's
`reason`. Reading a scheme takes project or Jira administration, which most
accounts pulling a project do not have, so a refusal is reported and fails
nothing, as versions and boards are best-effort. The field is absent from any
other fetch. When `admin.sync` names `roles`, the same fetch reads every role of
the project with its members — `GET …/project/{key}/role`, then one `GET
…/project/{key}/role/{id}` per role, a few at a time — and reports it as
`project_roles`, in the same shape.

### `jired pull`
`jired pull [ISSUES…] [--no-fetch] [--strategy abort|merge|ours|theirs] [--force] [-n/--dry-run] [fetch scopes…] [--all-workspaces]`
`--all-workspaces` pulls in every workspace under the holding directory, with
the same conflicts as `fetch`'s (Global contract).
Fetch (unless `--no-fetch`) + three-way merge ([sync-algorithm.md](../sync-algorithm.md)).
Default: abort-on-conflict — exit 5, list conflicting files/fields, write nothing.
`merge` writes git-style markers, records conflicts, **and still exits 5**: a
non-zero status does not mean the working copy is unchanged. `ours` and `theirs`
settle each conflict by taking that side: it is written, reported under
`decided` rather than `conflicts`, and the pull exits 0. `links:` is the
exception to field-level merging: it merges as a set and never conflicts (see
`push`). A recorded conflict carries the base, local and remote values of a
frontmatter field, a comment, the description, or — as the file spells them —
the checklist, the children and the extra sections, so `resolve --list` shows
what there is to decide between. A conflict recorded against an issue whose
file holds no local edits has nothing left to decide, and the next pull clears
it. Issues named positionally (or with `--issues`) bound the whole pull: only
those are fetched, and only those are written. `--force` ≡ theirs
everywhere, and both it and `--strategy theirs` list the issues whose local edits
would be lost and ask before discarding them (`-y`/non-interactive proceeds).
`--dry-run` renders the plan without writing.
Prints a change summary: one line per issue, its key and what it is called,
then one line per field with its before and after — body text, comments,
worklogs and attachments as counts
rather than quoted content, a checklist or children list as its done tally or,
when the tally did not move, its lines, custom fields named individually (by
the instance's own field name where it has one). An issue the server moved
without changing anything the file shows lists `updated` with its two stamps. `jired diff` remains the way to see the full text.

```
  new       PROJ-150  Rotate IdP certificate
  updated   PROJ-142  Fix login flow
              status             In Progress → In Review
              labels             auth, backend → auth, backend, sso
              custom.Team        Platform → Engineering
              description        +3 -1
              comments           +1
```

JSON: `{"schema":"jired/pull/1","updated":[{"key":"PROJ-1",
"summary":"Fix login flow","fields":["status"],
"changes":[{"field":"status","from":"In Progress","to":"In Review"}]}],…}`.
`fields` stays at merge granularity (`custom` covers every custom field);
`changes` is the per-field detail.
Every issue a pull lists goes by its summary beside its key — under `created`,
`updated`, `deleted`, `conflicts`, `decided` and `failed`, and on each of their
lines, the keys padded so the summaries start in one column. It is the
server's summary as of this pull: an issue renamed there goes by its new name,
and one whose file calls it something else — an unpushed edit, or a conflict
`ours` settled — still goes by the server's. `null`, and left off the line,
for a snapshot that holds none. `renamed` lines carry the two file names
instead.
A pull that wrote without conflicts ends on the workspace's state, the same
sections and closing line as `status` (`nothing to push, no conflicts` when there
is nothing), and its JSON carries them as `state`. Not after `--dry-run`, which
wrote nothing, and not after a pull that reported conflicts of its own: under
`abort` those are not recorded, and a closing all-clear would contradict them.
An issue whose snapshot cannot be converted fails on its own: it is listed
under `failed` with the error — on the line beneath it, in the terminal — its file is left as it was and its base is not
advanced, so the next pull tries it again. Every other issue is pulled, and the
exit code is 1 (5 when there are conflicts too).
Agent example: `jired pull --no-input --json || test $? -eq 5`

Custom fields are written into the file in their editable form — a select list
as `Platform`, a multi-select as a YAML list, a user as `@[Name](id)` — and the
Jira wrapper (`{"value": …}`, `{"name": …}`, `{"accountId": …}`) is rebuilt on
push from the shape the server last sent, falling back to the field's schema.
Values that do not collapse unambiguously (cascading selects, rich text, plugin
structures) stay in their raw shape and are sent back verbatim. Deleting an entry
under `custom:` clears that field.

A field listed in `ignored_custom_fields` — by id or by the name the instance
gives it — is left out of the file altogether rather than written empty, which
would read as a clearing edit. Nothing is discarded: the value stays in the
payload and in `state.db`, so the setting is reversible. `push` skips (and reports)
an ignored field a file still carries, and `jired doctor` is what brings the files
into line in either direction — `config add`/`remove` run that repair themselves,
so it is only needed after the list changed some other way. Fields of a computed type (`schema.custom` of
`devsummary`/`devsummarycf`, `gh-lexo-rank`, `gh-global-rank`, `timeinstatus`,
`firstresponsedate`, `sd-sla-field`) are ignored the same way without being
listed: their value changes on its own and would show as a change on every pull.

A pull that names no issue also writes the project's permission scheme to
`permission-scheme.toml` (see `push` for the file's rules), after the
abort-on-conflict check, so an exit-5 pull still wrote nothing. Grants merge as
sets of `(permission, holder)` pairs and cannot conflict
([sync-algorithm.md](../sync-algorithm.md)): an edit to the file and a change on
the server are both kept, and the file is rewritten only when the server
changed. Under `theirs` the server's copy replaces local edits, and the
pre-check names the file among what it is about to discard. A file that does
not parse, or one that differs from the server with no synced copy to tell
whose the difference is, is left alone and reported as `unsynced` with a
warning — `theirs` overwrites it, and `ours`/`merge` keep it as local edits.
That is never a failed pull and never changes the exit code; `push` refuses the
file until it is settled. JSON: `permission_scheme` —
`{"file","scheme":{"id","name"},"outcome":"created|updated|unchanged|unsynced",
"added":[…],"removed":[…],"local_edits":N}`, `added`/`removed` being what the
server changed since the last sync, as `{"permission","holder"}`; absent when
nothing was read. The terminal lists the file under the issues when it was
created or updated, with the server's grants and revokes beneath it.
`admin/roles.toml` is written the same way, after the scheme, when `admin.sync`
names `roles`: JSON `project_roles` —
`{"file","outcome","added":[{"role","member"}],"removed":[…],"local_edits":N}`.

### `jired push`
`jired push [ISSUE…] [-n/--dry-run|--preview] [--show-body] [--force] [--allow-lossy] [--allow-comment-delete] [--allow-worklog-delete] [--resume] [--refresh-stale] [--verify] [--no-notify]`
Plans ops (ADR-0023 order), `--dry-run` prints exact API calls + diffs (human and JSON).
`--show-body` prints each planned description, comment and worklog note as it
goes over the wire — wiki markup on Data Center, ADF on Cloud — under the plan,
in place of the one-line request; the `--json` document is the same either way.
Interactively it always plans first: the plan lines are printed and the run asks
`send N operation(s) across M issue(s)?` before anything is sent. `-y` and
`--no-input` skip the question; a dry run never asks.
Per-issue concurrency check (ADR-0008): stale → that issue fails (exit-5 contribution,
"pull first"), others proceed. Every per-issue failure — including an edited lossy
region — is an `IssueResult` rather than an abort, so one bad issue never discards
the results of the ones already pushed; base advances only for confirmed issues
(durable `pending_op` journal). The exit code is the failing kind's own code when
every failure shares one kind (all-lossy → 6, all-auth → 3) and 1 when the causes
are mixed.
A retry re-plans the same work from the same working copy — base never advanced
for a failure — so its journal *replaces* the failed attempt's rows for that
issue rather than piling a second identical set beside them. What the failed
attempt did get done is not planned again where repeating it would add to it: a
comment or worklog the server made is given its id in the file the moment it
exists, `### [new]` becoming `### [c-ID]`, so neither the retry nor a pull in
between takes it for one still to post. And work an earlier
push left unfinished is named in `warnings` when this push did not touch its
issue: `summary.failed: 0` is true of what was attempted now and silent about
the queue, and a caller reading only the push report used to have no way to know
`--resume` still had something to retry. An issue in `results` is not warned
about — its row already tells the story.
A sub-task this push created, moved, renamed or resolved rewrites its parents'
files before the push returns — old parent and new — through the same offline
merge `pull --no-fetch` makes, so a parent with edits of its own keeps them, and
one whose edits would conflict is left alone and named in `warnings`.
`sprint:` is a list — an issue that rolls over stays in the sprint it came from
— written as a plain string when there is only one. Its last entry is where the
issue is now, and the only part a push can act on: a change to it is a board call
(`POST /rest/agile/1.0/sprint/{id}/issue`, or `…/backlog/issue`), not a field
update, because the Sprint field is read-only on most instances. The name is
resolved against the cached sprints, preferring an open one; a name no board
knows is reported and not guessed at, and an edit to the earlier entries is
reported as history that cannot be rewritten.
A sub-task is not a board item — it takes its sprint from its parent — so a
`sprint:` on one is refused at plan time (exit 2, the hint naming the parent to
move instead) rather than sent to a board call that answers 204 and does
nothing. The refusal is made in `plan`, so `--dry-run` shows it before anything
is sent, and it leaves the edit in the file: the issue fails, base does not
advance, and nothing is overwritten.
On Data Center, the fields a `PUT` would carry are checked against the issue's
edit screen (`GET /issue/{key}/editmeta`) before anything is sent, and a
`create` against the create screen for its project and issue type
(`GET /issue/createmeta/{project}/issuetypes/{type}`). Jira's field
configuration is per project, per issue type and per screen, so an issue can
have a priority while the screen it is edited through offers no way to set one;
that write is a 400 naming a screen, arriving after everything else in the push
has gone. Asked first, it is exit 2 at plan time, visible in `--dry-run`, naming
the field as the workspace knows it, with the other issues in the push
unaffected and the edit still in the file. A server that describes no screen —
an older version, a credential that may not read it — refuses nothing: unknown
is not "no fields", and the server's own answer remains the backstop. Cloud is
not checked, deliberately: both endpoints exist there and both clients implement
them, but no Cloud screen has been recorded to verify the reading against, and a
false refusal is worse than the 400 it pre-empts.

`assignee:` is an operation of its own on both deployments, an `assign` op
against `PUT /issue/{key}/assignee`, never a key inside a `fields` payload.
Assigning is not editing: Jira gives it a route because it is its own
permission, and an instance whose edit screen does not carry `assignee` — a
normal configuration — refuses the field update while accepting the route.
Clearing it puts the null on the id (`{"accountId": null}`, `{"name": null}`)
rather than on the field, which is the spelling this route takes. Like every
write that can be accepted and not performed, it is verified on the re-read: an
assignee that did not change fails the operation at exit 10 with the edit left
in the file.

A `links:` line is an operation of its own on both deployments: an added line
is a `create_link` op (`POST /issueLink`), a removed one a `delete_link`
(`DELETE /issueLink/{id}`, the id read out of the base snapshot's `issuelinks`
entry — the file spells a link as a direction and a key, and only the snapshot
still knows the id). The direction the file spells — `is blocked by` — is
resolved against the instance's link types (`GET /issueLinkType`), fetched once
per push and only when a link actually changed. Jira's convention reads
backwards and is absorbed in `plan`: the *inward* issue of the create call is
the one that bears the type's *outward* description, so `TSK-303 is blocked by
TSK-266` posts `{inwardIssue: TSK-266, outwardIssue: TSK-303}`. A direction
this Jira does not define is refused at plan time (exit 2, visible in
`--dry-run`), the hint naming the directions it does offer. A removed link is
deleted without the opt-in a comment or worklog deletion takes: those are
unrecoverable content someone else may have written, while a link is exactly
the pair on the deleted line, and an ordinary revert puts it back. On a `NEW-*`
issue the links are follow-ups after the create — the create call has no field
for them — planned before it so the dry run lists them and an unknown
direction refuses the issue while nothing has been sent.

Jira records a link on both issues and moves both `updated` stamps, so the
other end goes stale the moment a link to it is made or removed. After every
`create_link`/`delete_link` that went through, push re-reads the other end and
merges it into its file through a scoped `pull` (under `abort`, so a file whose
own edits conflict is left alone and named in `warnings`). Within one push that
is what lets a chain go out together: in `push A B` with `A blocks B` and
`B blocks C`, B takes in `is blocked by: A` before its own turn, is no longer
stale, and sends only `blocks C`. Links merge as a set in every pull — the
server's links, less the ones the file removed since base, plus the ones it
added — so they never conflict, and a link the server gained after the last sync
is never in a position to be read as a deletion. The same-second case is covered
too: an issue counts as behind the server when its links differ from base, not
only when its stamp moved, because a stamp is kept to the second and a create
followed by a link to it can land inside one.

A web (remote) link is a `links:` line under the key `web`, its value the URL
and, when it says more than the URL does, the title in quotes:
`- web: https://wiki.example/display/TSK/Release "Release 1.0.0"`. Jira keeps
them apart from issue links, in a resource of their own
(`GET /issue/{key}/remotelink`), so `fetch` asks for them separately — only for
an issue whose stamp moved, and not under `--slim` — and keeps them in the
snapshot under `remotelinks`, beside `fields`. Otherwise, and when that read
fails (a warning, not a failed fetch), the last snapshot's are carried forward:
dropping them would read as every web link deleted on the server. Push sends an
added line as `create_remote_link` (`POST /issue/{key}/remotelink`
`{"object": {"url", "title"}}`, the title defaulting to the URL, which the
server requires) and a removed one as `delete_remote_link`
(`DELETE /issue/{key}/remotelink/{id}`, the id out of base). A changed title is
both. On a `NEW-*` issue they are follow-ups, like issue links. After a push
the web links are read back with the issue, so the rewritten file keeps them.
They merge as a set, like issue links.

`--no-notify` sends every `PUT /issue` the push makes — the `update_fields` and
`update_description` ops, a created issue's follow-up edit among them — with
`notifyUsers=false`, so Jira mails nobody about the edit; the planned request's
`path` reads `/issue/{key}?notifyUsers=false`. `push.notify = false`
(`JIRED_PUSH_NOTIFY`) makes it the default. No other route a push uses takes the
parameter: `create_issue`, `assign`, `transition` (and the fields it carries),
comments, worklogs, links, attachments, `move_sprint` and `move_parent` notify
as before. Jira honours it only for an account with *Administer Projects* in the
issue's project or *Administer Jira*, and its documentation does not promise a
refusal otherwise, so before an issue's first call the account's permissions in
its project are asked (`GET /mypermissions?projectKey=P`, once per project per
push; on Cloud with `permissions=ADMINISTER,ADMINISTER_PROJECTS`). An issue whose
project the account does not administer fails with nothing of it sent — exit 3,
`error_kind: "auth"`, the message naming the permission — in `--dry-run` too;
the other issues proceed. For a `NEW-*` issue the question is asked before the
create. Every command that pushes what it staged (`set`, `label`, `assign`,
`parent`, `transition`, `comment`, `logwork`, `attach`, `link`/`unlink`, `edit`,
`create`, `sprint add|remove|create|close`, `release create|ship`) takes the
same `--no-notify`.

`--verify` reads every issue the push changed back from the server and compares
what its file asked for, as it was sent, with what the server now holds: every
editable frontmatter field, `custom:` by id, the description and the checklist.
Each field is compared the way it means — the list fields as sets, links by the
change (each link the file has is there, each it removed is gone, and one
another issue made is not a difference: a chain pushed together gives every
issue but the last the inverse of the next one's link), `sprint` as the one the
issue is in now, a user by account id, names without
regard to case — and a created issue only on what its file set, so a blank
status is not held against the workflow's first one. Every difference is listed
under `verify` as `{key, field, expected, actual}` and printed, and any one makes
the exit code 10, the code for a write the server accepted and did not apply. An
issue refused as stale, or whose every op failed, is not read back: it already
says it failed. Without the flag `verify` is absent; with it and nothing amiss,
it is `[]`.

`sprint:` is resolved against the sprints the workspace has fetched, for an
update and for a create's follow-up alike, and a name no board knows refuses the
issue at plan time (exit 2, the hint listing the open sprints). On Data Center
`epic` remains the one editable field with no call behind it, the Epic Link; a
change to it is warned about rather than sent. On Cloud an epic is the issue's
parent, so an edit to `epic:` alone goes out as `parent: {key}`, and so does
`create --epic`; `epic:` and `parent:` edited to different issues send the
parent and say so, and a sub-task, whose epic is its story's, is warned about
rather than moved. Verify on Cloud does not hold `epic` to the file when it is
just following the parent that was sent.

`fix_versions:` and `affects_versions:` go out by name in the field update, and
Jira answers a name the project does not have with a 400 — after the issues
ahead of it in the push have already gone. So a name an edit *adds* is checked at
plan time against the project's versions (exit 2, visible in `--dry-run`, the
hint listing the versions there are and the `jired release create` that would
make the missing one). Only added names: the ones already on the issue came from
the server. The list is the one `fetch`, `jired releases` and every `jired
release` write leave in the cache, so a version created a moment ago passes with
no fetch in between. A workspace that has never listed the project's versions
checks nothing — it has no grounds to call a name unknown. Matching ignores case,
as the server's does.

An `ISSUE` that is not in the workspace is a failed result of its own (exit 2),
not an empty push: `jired push TSK-578` answering "nothing to push" read as the
issue being clean. And one argument holding several keys — `"TSK-487 TSK-556"`,
which is what zsh hands over for an unsplit `$keys` — is refused on every command
that takes an issue, naming the keys: it used to read as a file name, a key and
then a summary, and push the first issue alone.

`## Checklist` goes out by a different route on each deployment. On Cloud it is
a field update like any other — the checklist plugin's text field, carried in
the same `PUT /issue` as the rest. On Data Center it is an `update_checklist`
op of its own, `PUT /issue/{key}/properties/com.railsware.SmartChecklist.checklist`
with the text as the property's whole JSON document. The text field is an
ordinary custom field, which `PUT /issue` takes only where the issue type's
edit screen carries it, and Smart Checklist does not need it there: an instance
with the field on no screen at all refused every checklist with a 400, and the
screen check refused it at plan time. The property is not a field, so no screen
governs it. It is the route the vendor documents for Data Center automation,
and since 5.0, when the plugin moved its primary storage into the database, one
of the storages it keeps in sync; Cloud's Forge app no longer reads it, which is
why Cloud stays on the field. A property takes any document whether or not
anything reads it — another checklist app behind the same field name, the
plugin switched off for the project — so the re-read is the proof. The plugin
takes the property up on its own schedule, a minute later on the instance this
was reported against, so push re-reads until the checklist shows: quickly at
first, backing off to every ten seconds, for up to `checklist.apply_wait`
seconds (default 90; 0 reads once). A checklist that still does not read back as
what was sent fails the op at exit 10, with the edit left in the file. If the
plugin applies it after that, the next `pull` finds the same checklist in the
file and on the server — an agreed change, not a conflict — and a pull that
leaves an issue level with the server clears whatever the push journal still
held for it. On a `NEW-*` issue either route is a follow-up after the
create, because a plugin's field is rarely on the create screen. What goes out is
the plugin's own syntax rebuilt from the section: `# ` for a `### ` group, `-`
`~` `+` `x` for the four statuses the checkbox and its backticked name spell,
`- [NAME]` or `+ [NAME]` for any other status — the plugin's spelling of one
the instance configured — and a note on the line below its item. A bare `[…]`
at the start of an item's text would be read as a status name, and dropped
when the instance has no such status, so it is sent escaped, `\[03.11\] text`,
the vendor's documented spelling for text in brackets; `\[` and `\]` read back
as plain brackets. The derived fields are never written: the
progress string is the plugin's, and the object dump is not a document anything
could write back.
The dialect is learned from the field rather than assumed. jired writes the
edit only once rendering the *unedited* checklist reproduces the text the server
holds, compared line for line with the plugin's own trailing spaces and blank
lines discarded; the note marker is whichever of `>>` and `>` that text uses,
and `>` — the plugin's own, in every current vendor guide — where it has no note
to learn from. `>>` is a nested quote to the plugin: `>> note` is stored as
`> > note`, a note whose text begins with `> `.
Where the two do not match there is something in the field this jired does not
model — a mandatory item, a syntax this plugin version spells differently — and sending the field would drop it, so the
section is refused in `warnings` and left alone while the rest of the issue goes.
The plugin's fields are found by display name, the schema deciding which of the
pair is the writable text one (`string`) and which the object (`any`);
`checklist.field` names it outright where an instance calls them something else.
An instance that exposes no text field keeps the section read-only, and says so
when it is edited.

What a `NEW-*` issue's create call cannot carry — the checklist, the sprint, a
status the workflow does not start in, its links — is a follow-up op, planned
before the create so `--dry-run` lists it, and sent once there is a key to aim
it at. A follow-up that fails, or that the re-read shows was not applied, does
not undo the create; it makes the result `"ok": false` with `new_key` set and
the failure's `error_kind`, counted in `summary.failed`. The file is renamed to
the real key and rebuilt from the server, except for the part the failed
follow-up owns, which stays as the file said it. Base is the server's rendering,
so `status` reports that part as an edit to an issue that exists, `pending_ops`
carries the op under the real key, and `push --resume` (or a plain `push`)
re-plans it as an ordinary update. The issue is not sent again in the push that
created it.
A create that went out and was never answered — the process stopped, or the
answer was lost to a timeout or a proxy — leaves its `create_issue` row
`pending`, and the next push searches the project for an issue this user made
since then with the file's summary before it creates anything: one found is
finished as if the create had answered, two or more stop that issue with a
conflict naming them. A create that was answered but whose re-read failed
leaves the row with the real key and no base beside the `NEW-` file; the next
push rebuilds that file from the server under its key, keeping the follow-ups'
parts as the file had them, and says so in a warning. Until then the `NEW-`
file is that issue's and no one else's: `status` warns about it rather than
listing a new issue, `pull` leaves it and the issue alone with the same
warning, and `push --resume` counts it as unfinished work. A file being renamed
gets its new text before its new name, so a process stopped between the two
leaves the right text under the old name and never a real key's file name over
a `NEW-` frontmatter. No follow-up is checked against an edit screen: the edit screen is
described per issue, and before the create there is none to ask about. None
needs to be — Data Center's only follow-up write is the checklist property, and
Cloud's screens are not checked.

A sub-task's `parent:` is an operation of its own on Data Center, not a field
update: `PUT /issue` accepts the payload, answers success and ignores it, and
the REST API offers no route at all (JRASERVER-68763). The change is taken out
of the field payload in `plan` and becomes a `move_parent` op, which drives the
web action behind Jira's Move dialog — `GET
/secure/MoveSubTaskParent!default.jspa?id=…`, then the form that page serves,
posted back with `parentIssue` filled in and every field it declared (the
`atl_token` its XSRF check wants included), following its redirects to the
confirm step. Reading the form rather than assuming it is what survives a
version change; the answer is verified by re-reading the issue, because a page
that renders is not a move that happened. Cloud sends the field update, which
is the route Atlassian added there and never on Data Center.
Three things are refused at plan time (exit 2), where `--dry-run` shows them
rather than a green plan that fails on the way out. A sub-task with no parent at
all, which is a conversion rather than a move, and a parent in another project,
which would have to change the sub-task's key — neither has a wizard page. And a
credential that cannot open a web session: Seraph authenticates `/secure/*.jspa`
from basic auth or a session cookie, never from a bearer token, so a personal
access token — `init`'s own recommendation on Data Center — is redirected to
`SessionTimeoutMessage.jspa`, which Jira serves as HTTP 200. `AuthKind::
opens_web_session` is the one place that judgement is made. Where the wizard is
still not what answers, the error names the URL the request landed on: a status
line that says 200 explains nothing, and the landing URL explains all of it.
A 2xx is not evidence, so the re-read that rebuilds the file is asked first
whether the change is in it. `parent` and the sprint are checked — the two whose
payload and whose rendering can be compared without guessing, and the two Jira
is known to swallow; a field whose value comes back as an object with an id and
a self link is not, because a comparison that had to guess would invent
failures. An op the server did not act on is `failed`, carrying the request that
was sent, the issue is `ok: false` with kind `unsupported_server`, and the file
is left exactly as the user wrote it.
A push that moved an issue — created, transitioned, re-parented or re-sprinted
it — rebuilds the grouping folders on the way out and reports them as `groups`,
because `sprints/`, `boards/` and `by-parent/` are views over base and the push
has just moved base. The sprint someone just created gets its folder from the
push that fills it, rather than waiting for a pull that writes a file. A push
that only adds a comment, a worklog or an attachment leaves the tree alone, so a
card dragged between board columns and not yet pushed survives it.
JSON: `{"schema":"jired/push/1","results":[{"key":"PROJ-1","ok":true,"ops":[…]},{"key":"NEW-x7f3a2","ok":true,"new_key":"PROJ-201"}]}`.

`--refresh-stale` is the recovery path for exit 5. Every issue the concurrency
check refused is re-fetched and merged (abort strategy, scoped to just those),
and the ones that merge cleanly are pushed again. "Merges cleanly" is the right
test for "the staleness does not touch what I am sending", and it is a test that
already exists: a three-way merge conflicts exactly when the incoming change and
the local one touch the same field. A worklog logged while you worked has nothing
to do with the labels you are sending; a priority changed under a priority you
changed is a real conflict and stays refused, named in the warnings. The retry
runs with the flag off, so an issue that goes stale twice in one push reports
rather than looping. It conflicts with `--force`, which answers the same question
by not asking it.

The permission scheme is pushed by `jired push` with no issue named (after the
issues) and by `jired push permission-scheme.toml` (alone) — never with
`--resume`, and never by another command's `--push`, which builds its options
from a default that skips it. The file lists every project permission the
catalog names with its holders, each a string of Jira's own holder type and,
where it takes one, a parameter after the first `:` — `projectRole:Developers`,
`group:dc-ops`, `user:jane` (an account id on Cloud; the `@[Name](id)` form is
accepted), `reporter`. `[scheme]` is read-only. A grant is the pair
`(permission, holder)` and everything compares pairs as sets, so reformatting
the file or adding a comment is not an edit. Offline, before any request:
invalid TOML, an unknown top-level key, a permission jired's cached catalog
does not define, a holder missing its parameter or given one it cannot take,
an unknown holder type, a `[scheme].id` of another scheme, and a permission
that held grants and is missing from the file (a deleted line is not "revoke
everything"; `KEY = []` is) are usage errors, exit 2. Online: a different
scheme now assigned to the project is a conflict; live grants that differ from
the synced copy are stale, exit 5, unless `--force` or `--refresh-stale` — for
a set, applying the delta on top is always a correct merge. Each added grant's
permission must be in the live catalog and its holder must resolve — a role
name to its id, a group, a user (on Data Center sent by user key), a custom
field — or nothing is sent, exit 2. Ops: `grant_permission` for each added
pair not already live, then `revoke_permission` for each removed pair that is,
grants first so replacing an administrator never leaves none; the first
failure skips the rest. The scheme is then read back: a grant that is not
there or a revoke that still is fails as `unsupported_server`, exit 10. The
file is rewritten as the merge of the synced copy, the server's answer and the
working file, so after a partial push the unsent edits are still there and the
next push plans only those. JSON: `permission_scheme` beside `results`, the
same shape as an item of it with `key` `"permission-scheme.toml"`; never inside
`results`, which stays issues only. `summary.ok`/`failed` count it as one.
The confirmation names it: `… across N issue(s) and the permission scheme?`.

`admin/roles.toml` is pushed on the same terms, after the scheme: by `jired
push` with nothing named and by naming the file, which then goes alone (or with
the scheme, if that is named too); a file not named is left alone. It lists
every role of the project, each with its members as `user:NAME` (username on
Data Center, account id on Cloud) or `group:NAME`. Offline: a role the base does
not have (the file does not create roles; the error names `jired role create`),
a role with members missing from the file, a member that is not a user or a
group or names nobody — exit 2. Online: live members that differ from the
synced copy are stale, exit 5, unless `--force` or `--refresh-stale`; each added
user and group must exist, or nothing is sent, exit 2. Ops: `add_role_member`
(`POST …/project/{key}/role/{id}` with `{"user":[…]}` or `{"group":[…]}`, on
Cloud `{"groupId":[…]}` for a group whose id is known) for each added pair, then
`remove_role_member` (`DELETE …?user=…`, `?group=…`, Cloud `?groupId=…`) for
each removed one. Read back: a member not there, or still there, is exit 10.
JSON: `project_roles`, beside `permission_scheme`, in the same shape.

### `admin/screens/` — screens as files
With `admin.sync` naming `screens`, a fetch of the whole project reads which
screens it uses — on Data Center from the project settings page,
`/plugins/servlet/project-config/{KEY}/screens`, which no REST route replaces;
on Cloud from `issuetypescreenscheme/project`, `…/mapping`, `screenscheme` and
`screens` — and each screen's `screens/{id}/tabs` and `…/tabs/{tab}/fields`.
JSON `project_screens` in `fetch`, as for the scheme. A pull writes
`admin/screens/scheme.toml` (read-only: rewritten whenever it differs, with a
warning when it was edited) and one `<id> <name>.toml` per screen, each
`{"file","outcome"}` in `project_screens.screens` (`created`, `updated`,
`renamed`, `deleted`, `unsynced`). A screen is not merged: one both sides
changed is `unsynced` under `abort`, the server's under `theirs`, the file's
under `ours` and `merge`. One the project stopped using loses its file unless
the file has edits.
`status` reports `project_screens`: per file, `state`, `changes` (one line per
call a push would make) and `problems`. Offline refusals, exit 2: a table or key
the format does not have, `[screen] id` not the file's, a renamed screen, a tab
id the screen does not have, two tabs of one name, a field listed twice, no tab.
A push — whole project, or naming screen files; naming `scheme.toml` is exit 2 —
reads each screen live (stale is exit 5 unless `--force`/`--refresh-stale`,
which plan against the live screen), checks every field put on the screen
against `screens/{id}/availableFields` (exit 2), then sends `POST …/tabs`,
`PUT …/tabs/{tab}`, `DELETE …/tabs/{tab}/fields/{field}`, `POST …/tabs/{tab}/fields`,
`POST …/fields/{field}/move` (`{"position":"First"}` or `{"after":F}`), `DELETE
…/tabs/{tab}` and `POST …/tabs/{tab}/move/{pos}`, in that order of kinds; the
first failure skips the rest. Read back: a screen not as the file asks is exit
10. JSON: `project_screens`, an array of results shaped as `results`' items.

### `jired permission-schemes` · `jired permission-scheme show [SCHEME]`
`permission-schemes` is `GET …/permissionscheme` without `expand` — with it a
live instance answered megabytes for fifty schemes — and marks the one the
project uses (`GET …/project/{key}/permissionscheme`; a refusal leaves no mark).
SCHEME is a name, matched whole and ignoring case, or an id; digits are tried as
an id first. No match is exit 2, hinting at names that contain the text. `show`
is `GET …/permissionscheme/{id}?expand=all`, or the project's scheme without an
argument; grants are listed as `permission-scheme.toml` spells them.
JSON: `{"schema":"jired/permission-schemes/1","schemes":[SCHEME],"project":KEY|null,"current":ID|null}`;
`{"schema":"jired/permission-scheme/1","scheme":SCHEME,"grants":[{"permission","holder"}]}`;
a SCHEME being `{"id","name","description"|null}`.

### `jired permission-scheme create NAME [--description T] [--copy-of SCHEME] [-n]` · `jired permission-scheme edit SCHEME [--name N] [--description T] [-n]`
`create` is `POST …/permissionscheme`; a name the instance has is exit 2. With
`--copy-of`, the body carries the source's grants, each holder stripped to
`type`, `parameter` and `value` and without the grant's id; afterwards the copy
is read and must grant the same `(permission, holder)` pairs, or exit 10.
`edit` is `PUT …/permissionscheme/{id}` with `name` and `description` — always
both, the current value for the one not given, `""` clearing a description — and
**never** `permissions`, which would replace every grant; afterwards the grants
are compared with what they were, and any difference is exit 10. A value equal
to the current one is dropped, and nothing left is exit 0, `done: false`; a name
another scheme has is exit 2; no flag at all is clap's usage error.
JSON: `{"schema":"jired/permission-scheme-create/1","dry_run","done","scheme":SCHEME|null,"copied_grants":N,"requests":[CALL]}`;
`{"schema":"jired/permission-scheme-update/1","dry_run","done","scheme":SCHEME,"changes":[{"field","from","to"}],"requests":[CALL]}`.

### `jired permission-scheme assign SCHEME [-n]` · `jired permission-scheme delete SCHEME [-n]`
`assign` is `PUT …/project/{key}/permissionscheme` with `{"id": N}`, the id a
JSON number, for the resolved project — the global `--project` names another
one; no project at all is exit 7. A project that already uses the scheme is
exit 0, nothing sent. It asks first (exit 7 off a terminal without `--yes`).
Read back: the project's scheme must now be the new one, or exit 10. In the
workspace's own project with `permissions.sync` on, `permission-scheme.toml`
must have no edits (exit 5 otherwise, nothing sent), and afterwards it is
rewritten for the new scheme and both snapshots set, as a pull would.
`delete` is `DELETE …/permissionscheme/{id}` after a question; the scheme this
workspace's project uses is exit 2, and the server's refusal of one another
project uses is passed on. Read back: still listed is exit 10.
JSON: `{"schema":"jired/permission-scheme-assign/1","dry_run","done","project","from":SCHEME|null,"to":SCHEME,"file":"written"|"left"|"none","requests":[CALL]}`;
`{"schema":"jired/permission-scheme-delete/1","dry_run","done","scheme":SCHEME,"requests":[CALL]}`.

### `jired roles` · `jired role create NAME [--description T] [-n]` · `jired role edit ROLE [--name N] [--description T] [-n]` · `jired role delete ROLE [--swap ROLE] [-n]`
The instance's project roles. `roles` is `GET …/role`: id, name, description.
ROLE is a name, ignoring case, or an id. `create` is `POST …/role`, and a name
the instance has is exit 2. `edit` is `POST …/role/{id}` with only the members
that change — a value equal to the current one is dropped, nothing left is
`nothing to change`, exit 0 — and a name another role has is exit 2; no flag at
all is clap's usage error. `delete` is `DELETE …/role/{id}[?swap={id}]` after a
question (exit 7 off a terminal without `--yes`); `--swap` hands the role's
place in permission schemes to another, and naming the same role is exit 2.
Each reads the roles back: a role missing after a create, unchanged after an
edit, or there after a delete is exit 10.
JSON: `{"schema":"jired/roles/1","roles":[ROLE]}`;
`{"schema":"jired/role-create/1","dry_run","done","role":ROLE|null,"requests":[CALL]}`;
`role-update` adds `"changes":[{"field","from","to"}]`; `role-delete` carries the
role as it was. A ROLE is `{"id","name","description"|null}`.

### `jired diff`
`jired diff [ISSUE…] [--against base|remote] [--remote] [--stat] [--exit-code]`
Modes: working↔base (`--against base`, the default: what `push` would send),
working↔remote (`--against remote`: what `pull` would bring in), base↔remote
(`--remote`). `--all` was the old spelling of `--against remote` and is hidden and
deprecated — on every other command `--all` widens the scope, and here it selected
a comparison.
Unified diff for bodies (`similar`), field-level table for metadata; `--stat`
prints one line per issue naming the fields and sections that changed
(`summary, Description, +50 -7`) and a total that counts both; `stat.sections`
carries the section count.
Exit 0 even with differences unless `--exit-code` (git-style). Fully offline.
Against the working copy, `diff` shows what a push could send and nothing else:
a `sprint:` difference confined to the earlier entries is history the board API
cannot rewrite (see `push` above), so an issue that differs only there is not
listed, and on an issue with real changes the row rides along marked
`"sendable": false` — shown, not counted in `--stat`, never on its own. Between
two server snapshots (`--remote`) every difference is sendable: nothing is being
pushed, and the history is exactly what a pull would bring in.
A card dragged between `boards/<board>/<column>/` folders is listed too, in the
default mode only: a `status` row with `"origin": "board-move"`, the same change
`status` lists under `staged_transitions` and `push` sends. An explicit `status:`
edit on the same issue wins, as it does in `push`.
In the default mode a file whose bytes are exactly what the last pull wrote is
skipped outright, whatever base re-rendered under today's rules would say: the
rendering changes between versions (a field the renderer has since learned) and
between configurations (`ignored_custom_fields`), and that drift is not an edit
anyone made. `status` and `push` skip on the same hash, and the three have to
agree about one working copy — `diff` reporting a `"sendable": true` change
that `status` calls clean and `push` will never send left callers dry-running a
push to learn which answer was true. A pull rewrites the file in today's
rendering once the server changes the issue, and every command that stages an
edit in the file — `set`, `label`, `assign`, `parent`, `link`, `transition`,
`comment`, `logwork`, `edit` and the rest — rewrites a clean one in today's
rendering before it makes its edit, so the drift never becomes part of one. A file edited by hand while
still in an older rendering keeps the drift; `jired reset` before the edit
avoids it.

### `jired status [--all] [--all-workspaces]`
One-screen overview: dirty files, new local issues, staged transitions (incl. board
moves), conflicts, last fetch age, pending push journal, and a git-style trailer
saying what to run next. Staged transitions say how to send them and how to drop
one: set `status:` back, or move the link back (`doctor --regroup` puts every card
back). A board move is never staged to the status the issue already has, and two
boards sharing a name get a folder each, `<name> (<id>)`, so neither judges the
other's cards. `--all` additionally lists the unchanged issues. JSON
mirrors it. Offline. Visible alias `st`. `--all-workspaces` runs it in every
workspace under the holding directory (Global contract).

`stale_agent_docs` names any `CLAUDE.md`/`AGENTS.md` whose generated block was
written by a different jired than the one running, with the version stamped in
the file (`null` for a block predating the stamp) and the version expected. Only
a file that already carries the block is reported: a workspace that never asked
for one is not nagged about it. It does not make the workspace unclean — nothing
is at risk — but a stale doc is what an agent plans against, so it is said out
loud rather than left to be discovered.

`permission_scheme` reports the scheme file when it holds something to push or
something in the way of pushing: `{"file","state","added","removed",
"problems"}`, `state` being `dirty` (grants added or removed against the synced
copy), `unsynced` (no synced copy to compare against) or `invalid` (the file
does not parse, or `problems` lists what `push` would refuse offline). Absent
when the file is clean, missing or the sync is off. Any of the three makes the
workspace unclean. `project_roles` reports `admin/roles.toml` the same way, its
`added` and `removed` being `{"role","member"}`. It is a field of its own, not an entry in `dirty`, which is
a list of issue keys that `reset`, `diff` and a discarding `pull` walk.

### `jired log [ISSUE] [--limit N|SPAN] [--field NAME… [--reverse]] [--links] [--refresh]`
Everything that happened, newest first, each entry tagged with its issue. With
no `ISSUE` it covers the whole workspace, the way `git log` does; naming one
narrows to it.

Wider than Jira's changelog, which records field changes and nothing else: a
comment posted and time booked are as much of an issue's history, so they are
merged into the same timeline out of the snapshot `fetch` already stores — no
second round of requests, and nothing a `--json` consumer has to stitch together
itself. A worklog is dated by when it was booked (`created`, falling back to
`started`) rather than by when the work started: a log answers "what happened
today", and time booked this morning for last Tuesday happened this morning.
`report time` is the command that reads a worklog the other way round.

Neighbouring events that share an issue and an author print under one heading.
Jira records a transition, the comment explaining it and the time booked against
it as three separate things, and three identical headings make one person's
afternoon look like three. Only neighbours: the timeline is already in the order
it will be printed, so a block is a run of rows whose headings would have been
identical — never a gathering that moves an event away from where its timestamp
put it. Somebody else's edit in the middle of a run therefore ends the block, and
the same hand returning afterwards starts a new one. An author nobody recorded
joins another, since the heading it would have printed is the same heading; that
is a claim about the row and not about the person.

Each block heads with when, the key, the issue's summary and the author, in
columns measured from the data, and one blank line separates it from the next —
a block is as many rows as it changed things, and without the gap a three-field
edit and three one-field edits read the same. A blank line therefore means only
one thing, which is why quoted text (a prose diff, a comment, a worklog note)
prints under a `│` gutter: a description with a blank paragraph in it would
otherwise split its own block in two. The key is bold as well as cyan, being
what the eye lands on to find where a block starts. The timestamp prints only the part the reader
does not already know — `14:03` inside a day, `08-16 14:03` beyond one,
`2025-11-02 16:20` in another year — in local time, like everything jired puts
on a screen. A block whose events did not all happen at once is headed with the
span from its oldest to its newest rather than with the newest alone, which
would be the heading claiming an issue was touched once when it was touched
three times: `08-16 11:05–14:03` within a day, where the date is already on the
left of the dash, and `08-14 11:00–08-15 13:30` across one. The summary is the
snapshot's current one, not the summary as it read at the time; a rename is its
own row anyway.

Under the heading, one row per thing that changed, in the order the block's
events happened:

* `field: old → new` when both sides have a value;
* `+field: value` when there was none before, `-field: value` when there is none
  now — the sign says in one character what `(none) →` said in seven;
* `field: +3 -1` and a unified diff under it when the values are prose. Jira's
  changelog carries the *whole* old and new text of a description, and a page of
  it does not fit through a column layout. Which fields those are is decided by
  the values and not by a list of names, since an instance's own "Acceptance
  Criteria" is as much prose as `description` is: a value with a newline in it,
  or one too long for the row, is diffed. The text is the server's own, not
  jired's markdown rendering of it, and one field's diff stops at 30 lines so a
  rewritten description cannot bury the rest of the week;
* `+comment:` and `+worklog:` with the text quoted under the same gutter, capped
  at six lines — a comment is worth recognising in a log and worth reading in
  the issue file.

`--links` turns each key into a link to `/browse/KEY`. On a terminal it is an
OSC 8 hyperlink on the key itself, so the rows stay the width they were; into a
pipe or a file, where the escape sequence is no use to anyone, the URL is
printed at the end of the heading row instead.

`--json` is the record rather than the rendering: one document per event, in the
same order, with the blocks left out — a block is how a screen reads a run of
events, and a consumer that wants one can group `key` and `author` itself.
Every entry carries `kind` —
`change`, `comment` or `worklog` — plus `key`, `summary`, `author` and `created`;
a change carries `items` with both texts of every field it touched, whole and
undiffed, and a comment or worklog carries `text` (and `time_spent`). Comments
and worklogs are read from the stored snapshot, which is completed page by page
when an issue is fetched; an issue whose snapshot is nonetheless short of what
the server said it had is named in a trailer rather than quietly under-reported.

`--limit` says how much of the log to show, as either a count of entries (`20`,
the default) or a span back from now — `1d`, `2w`, `36h`, `90m`, `1d12h`. Which
was meant is unambiguous from the spelling: a bare number is a count, a unit
makes a span. A span is calendar time, where a day is twenty-four hours and a
week is seven days; this is deliberately *not* the working time `logwork "1d"`
books, where the instance's day may be eight hours. An entry the server dated
nothing cannot be shown to fall inside a window, so a span leaves it out where a
count keeps it. History that exists but is older than the window says so — and
offers twice the span — rather than printing the nothing-recorded answer.

Changelogs are fetched per issue (`expand=changelog`) and cached, so the first
log over a workspace fetches what it is missing and every run after it is
offline. Freshness is the issue's own `updated` at the time its changelog was
cached, not "is the cache empty": an issue with no history is a real answer and
must not be asked about twice, and one the server has moved on from is asked
about exactly once. `--refresh` overrides both. In workspace mode a single
unreadable issue warns and stops the fetch rather than losing the rest of the
log.

`--field NAME` (repeatable, or comma-separated) is the history of named fields
instead of the timeline: one flat row per change, matched against the
changelog's own field name ignoring case — `Sprint`, `status`, `Fix Version`.
Each row carries its issue, its time and its author beside `from` and `to`, so
"which sprints did this go through, and when" is one command rather than a
recursive `jq` over the timeline's nested items — the one an agent wrote kept the
values and dropped the dates. No comments or worklogs, no grouping, and no
default cap: `--limit` still cuts from the newest end when given. Newest first,
oldest first with `--reverse`. The text form is one line per change,
`KEY  2026-10-20 14:03  Author  Sprint: Sprint 16 → Sprint 17`, with a full date
because a field's history spans months; a long or multi-line value is flattened
and cut there and travels whole in the JSON. Fetching and caching are the
timeline's, `--refresh` included.
JSON: `{"schema":"jired/log-field/1","key":"PROJ-142"|null,"scope":"issue"|"workspace","fields":["Sprint"],"total":3,"changes":[{"key","created","author","field","from","to"}]}`.

### `jired comment [ISSUE] [-m "text"] [--push] [--dry-run]`
Appends a `### [new]` section to the file; `--push` sends immediately. Without
`-m` it opens `$VISUAL`/`$EDITOR` on a scratch file (an empty buffer aborts), or
reads the body from stdin when one is piped.

With no issue named, the shared picker (see `jired edit`), scoped to the issues
with a file — the comment is staged into one. Which issue is asked first and the
body second, because the editor the body may open wants the terminal the picker
is still holding, and because it is the order the questions come in anyway.

### `jired logwork [ISSUE] [TIME] [-m "text"] [--started TS] [-i] [--push] [--dry-run]`
Books time against the issue by appending a `### [new] 2h 30m — <when>` section
under `## Worklogs`; `--push` sends immediately. `--started` defaults to now, so
the entry is dated when the work happened rather than when the push does.

`--started` reads a timestamp that names its zone as exactly that and keeps it in
the words it was written in; one that does not — `2026-08-21 09:00`, which is
what someone shown a local time types back — is read in the machine's timezone
and written down with the offset spelled out, so the file still names one
instant. The form's presets and its prefilled "now" are local for the same
reason. Scripts should name the zone.

The duration is Jira's own notation — `2h 30m`, `1d`, `45m` — validated here for
syntax only and sent as the text it was written as: how long a day is is an
instance setting, and converting to seconds would answer that question wrongly.
A bare number is refused rather than read as minutes.

With both the issue and the time given nothing is asked, so a scripted
`logwork` behaves the same with or without a terminal; `-i` opens the form
anyway. Without them there are three rungs, as `create` has: the full-screen
form, line prompts, then exit 7 naming what is missing.

The form asks for four things — issue, time, start, note — and checks the first
three while they are being typed rather than after it closes, since every
complaint it can make is one the command would otherwise make with the
half-filled form already gone. The issue field completes as you type: type any
part of a key or summary, tab takes the suggestion shown beside it, and only the
issues that have a file in the working copy are offered, because the file is
where the entry is staged. Time and Start each open a list of the values people
actually type — a quarter of an hour through a day, and start times counted back
from when the screen opened — and the start time reads back in words (`4 hours
ago`) so an ISO string is never the only thing on screen.

`## Worklogs` holds what the server has, oldest first, one heading each:
`### [w-10500] 2h 30m — Jane Doe — 2026-08-15T09:00:00Z`, with the note below
it. An issue payload carries only the first page of them, so `fetch` asks the
worklog endpoint for the rest whenever the server says there are more — a file
that showed 20 of 45 would be a file that lies. Editing a heading or its note is
an update on push; removing a section is reported and ignored unless
`--allow-worklog-delete` is passed, since deleting somebody's booked time cannot
be undone from the working copy.

### `jired report issues --by FIELD[,FIELD] [--jql Q] [--format text|md]`
How many issues, broken down by one field, or by two as a matrix: rows are the
first field's values, columns the second's, with a total column down the right
and a total row along the bottom. The chart that asked for this — issues,
stories and bugs per sprint — was answered with a JQL count per cell, 75
searches and `jq` to read each total; every figure in it is already on the
issues, so one pass answers the lot:
`jired report issues --by sprint,type --jql "project = TSK" --format md`.

Fields: `sprint`, `type`, `status`, `category` (Jira's `new` / `indeterminate`
/ `done`), `assignee`, `label`, `fix_version`, `priority`, `parent`, `epic`,
`component`. An issue with several values for a field counts once under each —
the sprints it has been in, its labels, its fix versions — which is how JQL's
`sprint = X` matches: an issue carried from sprint 41 into 42 is one of each
sprint's issues. Every total counts each issue once, so a row's total can be less
than the sum of its cells. An issue with no value counts under `(none)`, last.
Values are in natural order, `Sprint 9` before `Sprint 10`.

The working copy by default, offline, from the files' frontmatter as `list`
reads it (`category` from the snapshots, like `list --category`); with `--jql`,
the issues the server finds, fetched as a listing a page at a time — the way to
count sprints nobody in this workspace pulled. `--format md` prints a Markdown
pipe table, names left and counts right, ready to paste into a page.
JSON: `{"schema":"jired/report-issues/1","by":["sprint","type"],"source":"workspace"|"server","jql","total","columns":["Bug","Story"],"rows":[{"value":"Sprint 41","counts":{"Bug":2,"Story":5},"total":7}],"totals":{"Bug":2,"Story":5}}`.

### `jired report time [--days N | --since DATE [--until DATE]] [--rollup parent] [--columns days|people] [--format text|md] [--names full|short] [--hours hm|decimal] [--sort hours|key] [--links] [--total-label T] [--show-issues]`
Who booked how much time, totalled off the `## Worklogs` sections of the files
already on disk. A read, so it works offline and costs one pass over the working
copy; what it cannot see is time booked since the last `pull`, which is why
every rendering carries the age of the snapshot.

The shape is a grid: a row per person, a column per day, a total down the right
and along the bottom. `--days N` (default 7) is how many columns, whole days in
the reader's zone ending with today — not a rolling `N × 24h`, because the question is asked in
days and an entry booked at 09:00 seven days ago should not drop out of a
seven-day report because it is now 10:00. Every entry therefore falls in exactly
one column, and `dates`/`by_day` in the JSON are that grid in the order it is
drawn. Days are the reader's because work is: counted in UTC, a Friday
evening's hours west of UTC showed under Saturday. The zone is the offset at
the moment of the report, so a window across a clock change is an hour out at
its far end. A worklog Jira has is counted in the seconds Jira counts, not by
reading its `1d 2h`, whose day is the instance's own length; only time not
pushed yet, or edited since, is read from its text, `1.5h` included.

Totals are shown in hours and minutes and never in days, for the same reason
`logwork` sends the duration as written: how long a working day is is an
instance setting. A cell says the same thing in the two or three characters a
column has — `2h30`, `45m`, `·` for a day nothing was booked on. Entries staged
locally count towards whoever will push them — a `### [new]` heading names no
author because the author is decided by the push — and are reported separately
(`staged_seconds`) so "on the server" and "on my disk" never look like the same
claim. A worklog whose start or duration cannot be read is counted under
`skipped` rather than dropped silently.

In a terminal it opens as a screen, and the keys are the reason it is one rather
than a printed table: the window can be re-asked without re-running the command.

| Key | What it does |
|---|---|
| `↑` `↓` | move between rows |
| `→` `⏎` | open a person into the issues their time went to, biggest first |
| `←` | close them again, from the person or from inside them |
| `i` | open or shut that level for everybody — the same state `--show-issues` starts in |
| `+` `-` | one day more or less in the window |
| `<` `>` | the window before this one, or after it — a whole width at a time, so a week steps to the week before |
| `t` | back to a window ending today |
| `?` | the key card |
| `q` `esc` | leave |

Each of those re-aggregates from the files already in memory, which is cheap
enough that no pre-computed grid has to be kept in step with a moving window.
A window too wide for a figure per column falls back to a heat map — the shape
of a month is readable when the figures in it are not — and one too wide even
for that keeps its most recent columns and says in the frame how many earlier
days are not drawn, because the totals still cover all of them.

Everywhere a screen cannot run — a pipe, `--json`, `--quiet`, `--no-input`, a
dumb terminal — the same grid prints as a table, with the day columns dropped
(not wrapped) once the line would pass 100 characters; `--show-issues` is then
the only way to the second level. The JSON document (`jired schema report-time`)
carries the whole grid either way.

`--since DATE --until DATE` names the window by its dates, both counted —
`--since 2026-10-19 --until 2026-10-23` is that Monday to Friday whatever day it
is asked on. `--until` defaults to today; `--since` with `--days N` counts N days
forward from it, and `--until` with `--days` is refused as saying the same thing
twice. Dates that run backwards, or a window over 3650 days, are exit 2. The
screen opens on that window when it ends today or earlier.

A person is their account, not their display name. A file names a worklog's
author as the server spelled it when the file was written, so somebody renamed
in Jira appeared under the old name in files pulled before the rename and the
new one after, and was counted twice. The snapshots in `state.db` carry the
account id behind each worklog id (`accountId` on Cloud, the user name on Data
Center), so time is grouped by that: a person is named by the display name on
their most recent entry, the others listed in `also_known_as`, and `account_id`
is in the JSON. Staged entries belong to the account running the report and
join its booked time. Only an entry no snapshot attributes falls back to the
name.

`--rollup parent` files each sub-task's time under the issue at the top of its
`parent:` chain, the row saying which issues it folded in (`rolled_up`). A
parent with no file in the workspace is still the row, named from the snapshot
when one has it. Every issue row carries its `type` and `parent` either way, and
the document's top-level `issues` is the same time the other way up — a row per
issue, each listing who booked it — so a table of issues against people is read
off it rather than pivoted by hand.

`--columns people` draws that table: issues down the side, a column per person,
a total column and a total row. `--format md` prints the table as a Markdown pipe
table, ready to paste into a page — empty cells where nothing was booked, `2h
30m` where something was, the total row last — for either shape (`--columns days`
is people against days). Neither opens the screen. The parent-level worklog
table for a week is one command:
`jired report time --since 2026-10-19 --until 2026-10-23 --rollup parent --columns people --format md`.

A page has its own spelling for that table, and one that has to be retyped into
it saves nobody anything. `--names short` labels a person `Ilya A` — first name,
last initial — except where two people would shorten alike, who keep their full
names. `--hours decimal` writes `40.5` for `40h 30m`. `--sort key` puts the rows
in key order (`TSK-9` before `TSK-10`) and the people in name order, where the
default is most time first. `--links` makes each key in a Markdown table a link
to the issue. `--total-label` names the totals row and column. Each has a
setting — `report.names`, `report.hours`, `report.sort`, `report.links`,
`report.total_label` — so a workspace states its house style once, and the flag
beats the setting for a one-off table.

### `jired create [--type T] [--template T] [--like ISSUE] [-s/--summary S] [--parent KEY] [-d/--description D] [field flags] [-i] [--push] [--dry-run] [--verify]`
Writes `NEW-<6hex>. Summary.md` (ADR-0014) from template; real key assigned on push
(file renamed; JSON reports the mapping). `--type` defaults to `Task`.
`--like ISSUE` copies an existing issue's type, priority, labels, assignee,
components and custom fields — never its identity, status, description,
comments or worklogs. `--parent` makes a sub-task; `-d` gives the body, which
otherwise opens `$EDITOR` at a terminal. `--push` creates it on the server at
once, and with it `--verify` reads it back (exit 10 on a field not held).

With `--summary` nothing is asked, so a scripted `create` behaves the same with or
without a terminal. Without one — or with `-i`, which asks anyway — it opens the
new-issue form: summary, type, priority, labels, parent, project and
description, with the
options taken from what the workspace has already pulled (ranked by use) rather
than from the server. It is offline like the rest of the command. The form draws
on the alternate screen over stderr, so `--json` stdout stays a single document.

`--sprint` is resolved before anything is written, the way `sprint add`
resolves it, and the file carries the sprint's own name: an unknown one is exit
2 while nothing exists. `--push --dry-run` plans from a draft and removes it
afterwards, so a dry run leaves no `NEW-*` issue for a later push to create;
`staged` in the JSON says whether the file is still a draft waiting for push.
`--push --verify` reads the new issue back and names any field the server does
not hold as the file asked, the way `push --verify` does.

Degradation: full-screen form → line prompts for summary, type and project (a
terminal that cannot do raw mode, `TERM=dumb`, or `JIRED_NO_TUI=1`) → exit 7
naming the missing summary (`--no-input`, or no terminal at all). Backing out of
the form writes nothing and exits 1.

### `jired edit [ISSUE] [--push]`
With no issue named, the issue picker: a table of everything in the working copy,
narrowed by typing a subsequence of the key or the summary (`pl142`, `sso ro`),
↑↓ to move, ⏎ to open. Columns are key, summary, status, priority, assignee,
reporter and the ages of updated/created/viewed; `^s` moves the sort to the next
column, `^r` reverses it, `^f` narrows to a status or a whole status category.
The filter box reads the key and the summary only — an age or an assignee that
happens to contain the letters typed must not pull a row in.

Columns that do not fit are dropped from the right, keeping the key, the summary
and whichever column is in force; sorting by a column that is not on screen would
leave the order looking arbitrary. Rows with nothing in the sorted column go last
in either direction. `viewed` is stamped locally — by `open`, and by every command
that stages a change through `edit_issue` — and lives in `state.db`, the one thing
in there a fetch cannot rebuild (ADR-0017); losing it costs a sort order.

Sort and filter are `ui.issues.sort` and `ui.issues.filter`, written back to the
workspace config by the screen itself, so the list opens the way it was left. An
unreadable value is exit 2 naming the key, raised before the screen is drawn.

The issue can also be named by key in any case, by
file name, or by a path — which is what shell completion produces, and the
likeliest thing to be typed for an issue whose summary is hard to spell. A
locally created `NEW-8bf7b6` keeps the case its hex suffix was generated with.

Opens the issue in a form: summary, status, type, priority, assignee, labels,
components, sprint, story points, parent, description — the fields a push can
actually send, and no others, so nothing offered is silently dropped. The
assignee field completes as you type: a name becomes the `@[Name](id)` mention
the file wants, tab takes the suggestion, and saving a name that matches nobody
is refused rather than sent. The sprint field is a ticked list — space toggles, or tab while
filtering — offering every sprint the workspace knows: the one running now, the
ones queued behind it, then the closed ones newest first, each row saying which
it is. Closed sprints are on the list because `sprint:` records where an issue
has been as well as where it is; only the last entry is a move a push can make.
A sprint the issue is in that the cache has never seen is offered too, rather
than dropped. Ticking none of them is the backlog. Options come from
the workspace's own snapshots (statuses and types it uses, people it has seen,
its issues as parents), never from the network. Saving writes the file, renaming
it when the summary changed; the change then behaves like any other local edit —
visible in `status` and `diff`, sent by `push`, or immediately with `--push`.
A status change is staged as a transition, as it is when edited by hand.

Everything the form does not show — comments, custom fields, links — is
left exactly as it was. Without a full-screen terminal the file is handed to
`$VISUAL`/`$EDITOR` instead, and is re-parsed afterwards so a stray edit is
reported here rather than in the next command. With no terminal at all: exit 7,
pointing at `comment`, `transition`, `assign` and the file itself.
JSON: `{"schema":"jired/edit/1","key":"PROJ-142","file":"…","changed":["status"]}`.

### `jired transition ISSUES… --to "In Review" [--list] [--field k=v…] [--push] [--dry-run]`
Takes several issues for the reason `label` and `set` do: closing out a sprint
is a dozen tickets moving to one status, and `list --keys` exists to be piped
into exactly this. Each issue is validated against cached/live transitions for
*its* workflow position — the same `--to` can be a different transition id, or
no transition at all, per issue — and one that cannot move is a warning beside
the ones that were staged, not a reason none of them were; only every issue
failing fails the command, with the first issue's error. Missing required
fields → exit 2 with a machine-readable list. The flag is `--field`, repeated
(`--field k=v --field j=w`). Without `--to` and without `--list` it is a usage
error and emits nothing on stdout. `--list` reads one issue at a time — the
listing is one issue's position in its workflow — and prints the transitions
available from its current status, falling back to the cached list (with its
age) when the network is down.
JSON: `{"schema":"jired/transition/1","to":"Done","issues":[{"key","file","changed","to","transition_id"}],"pushed":false,"push":null}` —
per-issue `to` as the workflow spells it, per-issue `transition_id` because one
`--to` matches a different transition on each issue.

### `jired assign ISSUES… --me|--user Q|--none [--push] [--dry-run]`
Exactly one of `--me`/`--user`/`--none` is required — clap enforces it, so the
error arrives before any work. `--user` resolves against the users who can be
assigned the *first* issue named (`user/assignable/search`, scoped by
`issueKey`), which is a smaller set than the instance's directory: assignment is
a permission held per project and per issue-security level, and searching
everyone offered names the server would then refuse — a failure that arrives one
push later. One person is resolved once and written everywhere; an issue that
person cannot hold gets the server's own refusal at push time. An ambiguous
query lists the candidates and exits 2 rather than picking one; `assign` has
no picker, though `edit`, `open` and `comment` share one (M4). Staged like
`label` across the lot, and the JSON is the same shape:
`{"schema":"jired/assign/1","assignee":"@[Jane D](jane)","issues":[{"key","file","changed"}],"pushed":false,"push":null}`.

### `jired attach ISSUE FILE… [--push] [--dry-run]` / `jired attachments pull|list|prune`
`attach` copies into the dot-folder and stages upload (cap 50 MiB default);
`--push` uploads at once.

What a *pull* leaves in the dot-folder is `attachments.mode` (ADR-0005, ADR-0028):
`lazy`, the default, downloads up to `attachments.auto_download_max` and writes
a `<name>.jiredstub` for the rest; `attachless` makes no attachment request and
writes neither folder nor stub. The issue file is rendered from the payload
alone, so it is the same bytes in both modes, and changing the mode cannot
dirty an issue. `init --attachless` sets the mode before `init`'s own pull.

When the server stops listing an attachment whose content jired wrote — by a
download, or by an upload it records with the hash of the bytes sent — the row
stays in `state.db` as a tombstone (`deleted_remote`): between a `fetch` and
the pull that follows, the copy is not offered for upload, and that pull
removes it if its bytes still hash to the tombstone's. A copy that differs is
the user's, and from then on the staged upload it looks like. The stub of an
attachment the server dropped goes too, and a folder this empties.

`attachments list [ISSUES…]` — offline; per attachment `key`, `id`, `filename`,
`size`, `mime`, `author`, `created`, `downloaded` and `file` (the content's
path relative to the workspace, `null` when it is not here). Human output says
`downloaded`, `stub` or `not downloaded`, and ends with the count and size of
what is not here.
JSON: `{"schema":"jired/attachments/1","attachments":[{"key","id","filename","size","mime","author","created","downloaded","file"}]}`.

`attachments pull [ISSUES…|--all] [--name FILE]… [--max-size N] [-n|--dry-run]`
— every missing file of the issues named; `--name` (a file name or an
attachment id, repeatable) picks files of exactly one issue, and a name the
issue does not have is exit 2 listing those it has. With no issue and no
`--all`, lazy mode means the whole workspace, as it always did; attachless mode
is exit 2 naming both forms, since the bare form would undo what the mode is
for. Downloads are sha256-recorded and size-checked, replace any stub, and make
the folder only once the bytes have arrived. `--dry-run` lists what would be
fetched and the total, offline and without the lock; `--max-size` skips
anything larger. With `--name`, a key the workspace does not have is exit 2.
JSON: `{"schema":"jired/attachments-pull/1","downloaded":[{"key","filename","size","file"}],"skipped":[…],"dry_run":false}`.

`attachments prune [ISSUES…|--all] [-n|--dry-run] [-y]` — frees downloaded
content. A file goes only when its row is live, has a recorded sha256, and the
file hashes to it; everything else is kept and listed with a reason: `staged`
(push would upload it), `changed locally`, `unverified` (no recorded hash: an
upload from before 0.41, say — remove it by hand and `attachments pull --name`
fetches the server's copy), `deleted in Jira` (the next pull removes it). Lazy
mode leaves a stub in place of each removed file — and one under
`auto_download_max` is downloaded again by the next pull that rewrites its
issue, as lazy mode does — while attachless mode removes the folder if it ends
up empty. Lists before it asks; non-interactive without
`--yes` is exit 7, and no issue and no `--all` is exit 2.
JSON: `{"schema":"jired/attachments-prune/1","removed":[{"key","filename","size"}],"kept":[{"key","filename","reason"}],"freed":2200000,"dry_run":false}`.

### `jired open [ISSUE] [--print]`
Browser via `open` crate; `--print` (and `--json`/non-TTY) prints the URL instead.
With no issue, the same picker `edit` uses, over every issue the state store
holds rather than only the ones with a file — `open` browses the server, so a
snapshot is enough. Locally created `NEW-*` issues are left out: they have no
server key to browse. No terminal for the picker → exit 7 naming what to type.
Going to an issue stamps `viewed_at`, this being the plainest thing viewing an
issue can mean.

### `jired watch [--all] [--limit N|SPAN]`
Who watches an issue is a per-issue toggle in Jira's UI, and the question worth
asking is about a list, so this is a list: the workspace's issues, newest first,
with a box ticked where this account is a watcher. `a` ticks or unticks them all
— the one key the screen exists for — `space` toggles the row, `⏎` sends, `esc`
throws the plan away. Nothing leaves the machine while the screen is open, which
is what makes a key that ticks everything safe to offer; the line under the title
says what `⏎` would send, before it is sent.

The ticks start from the *server*, asked as one `watcher = currentUser()` search
scoped to the workspace's project. Not from the snapshot: somebody else can add
you as a watcher, and a screen about watching that shows a week-old answer is
worse than no screen. `FieldSet::Summary` on that search, so it does not drag
every comment page behind it. When the search cannot be run, the snapshot's own
`watches.isWatching` stands in and a warning says which answer this is.

`--limit` is `jired log`'s, sharing its parser: a count (`50`, the default) or a
span back from now (`2w`), applied to the list the screen offers. `--all` skips
the screen and watches every issue in the workspace — the scope `fetch` brought
in, which for an `init` workspace is the project — and is what a script and a
terminal with no screen use. Issues already watched are not sent again, watching
being a set; `jired watch` with neither a terminal nor `--all` is exit 7 naming
the flag.

Adding a watcher is `POST issue/{key}/watchers` whose whole body is the user's
identifier as a bare JSON string; removing one names them in the query, and that
is where the deployments part — Data Center declares `username`, Cloud takes
`accountId`, which is exactly the difference `myself` already carries. One issue
the server refuses does not stop the rest: it is recorded against its own key,
the run finishes, and the exit code is 1 with the failures named.

### `jired search "project = PROJ AND status = Open" [--limit N] [--count] [--columns C,…] [--keys]`
JQL is positional; `--jql` is the same value spelled as a flag, and the two
conflict. Table / JSON rows, `showing N of TOTAL`, and an explicit line when
nothing matches. `--limit` (default 50) pages through the server's 100-issue
pages up to 1000, and says so when it stops there. `--pull` is hidden and
unimplemented: it parses and then exits 2 saying so.

Every row carries what the next question needs — `type`, `parent`, `epic`,
`sprint` (the whole history, oldest first, as `list --json` has it and as JQL's
`sprint = X` matches), `fix_versions`, `labels`, `priority`, `components`,
`created`, `updated`, and the assignee's id beside the name — asked for as a
listing (`FieldSet::Listing`: those fields and the instance's own sprint,
epic-link and story-point ids) rather than `*all`, so a page costs no
descriptions, comments or worklogs. A listing that named only key, summary and
status sent every check after it back to the server one issue at a time.

`--columns` prints any of those fields, in the order named, with the layout
rules `list --columns` has: padded on a terminal, tab-separated into a pipe, an
empty cell for an empty value, `sprint` the one it is in now. `--keys` prints
the keys alone. `--count` prints only how many issues match: one request with
no issues in it, whatever the size of the answer. On Cloud the search is
`POST /rest/api/3/search/jql`, paged by `nextPageToken`, which says nothing of a
total: `total` there counts the issues read so far and one more while a page
follows, and is exact once the last page is in; `--count` asks
`search/approximate-count`, which is Atlassian's estimate, not a tally.
JSON: `{"schema":"jired/search/1","jql","total","issues":[{"key","summary","status","status_category","type","assignee","assignee_id","parent","epic","sprint":[…],"fix_versions":[…],"labels":[…],"priority","components":[…],"created","updated"}]}`;
with `--count`, `{"schema":"jired/search-count/1","jql","total"}`.

### `jired resolve [ISSUES…] [--list] [--ours|--theirs|--done]`
Lists the recorded conflicts (issue key and field). A bare `resolve` prints that
list and then exits 7 rather than choosing for the user; `--list` prints it and
exits 0. `--ours`/`--theirs` re-run the merge under that strategy so they cannot
drift from `pull --strategy`; `--theirs` names what it would discard and asks
first. An issue a `pull --strategy merge` already wrote is level with the server
— base moved to the server's copy — so there is nothing left to re-merge
against. Its recorded fields are settled in the file instead: `--theirs` takes
each from base, which is the server's side, and collapses the description's
markers to the remote lines; `--ours` keeps the file's values and collapses the
markers to the local lines. Either way every resolved record is cleared. `--done` accepts files edited by hand and refuses (exit 5) any that still
contain conflict markers. `--field` is hidden and unimplemented — it narrows the
listing, and combining it with a resolution flag fails immediately with exit 2.
There is no TUI and no `$EDITOR` hunk picker; both are M4 work.

### `jired reset [ISSUES…] [-n/--dry-run] [--include-new]`
Drops local changes: every dirty file is re-rendered from its base snapshot,
through the renderer `pull` uses, so the result is byte-identical to what the
last pull wrote and the issue has nothing left for `push` to send. Offline —
base is already on disk, which is also why this is the recovery path for a file
that no longer parses: it never needs to read one. An edited summary renamed the
file, so the name is put back too.

The mirror of `pull --force`, pointing the other way: a forced pull moves a file
*forward* to what the server holds now, a reset moves it *back* to what jired
last wrote. Recorded conflicts and the pending-op journal go with the edits that
caused them, and a card dragged between board columns is put back by the regroup
that follows the writes.

Two kinds of local work are reported rather than dropped, because base cannot
bring either back: a staged attachment, whose only copy is the file sitting in
the folder, and a locally created `NEW-*` issue, which has no earlier state at
all — `--include-new` opts into deleting the second. Naming an issue narrows the
run; a key the workspace does not have is exit 2, not a licence to reset the
rest. The listing comes before the question, `-n` prints it and stops, and a
non-interactive run needs `-y` (otherwise exit 7).
JSON: `{"schema":"jired/reset/1","restored":[{"key":"PROJ-1","file":"…","dropped":["summary","description"]}],"removed":[],"kept":[],"conflicts_cleared":0,"pending_ops_cleared":0}`.

### `jired clean [--dry-run] [--force]`
Removes orphaned files/symlinks/stubs (never dirty files without `--force`) and
asks before deleting. Rebuilding the grouping folders is `jired doctor --regroup`:
`clean --regroup` existed, returned before ever looking for orphans, and has been
removed.

### `jired doctor [--dry-run] [--regroup] [--all-workspaces] [connection flags]`
`--all-workspaces` runs each workspace's doctor under the holding directory
(Global contract); the connection flags conflict with it, since each
workspace keeps its own server. Then it checks what only shows across them,
in an `==> across workspaces` section and under `checks` in the
`workspaces-run` document, each check shaped as a doctor check plus
`workspaces`, the ones it is about:
`agent-docs` (a workspace's `CLAUDE.md`/`AGENTS.md` written by another jired,
as found before the workspaces' doctors ran; their `agents` check is the
repair, so it reads `would_fix`, `fixed`, or `problem` if one is still stale),
`root-docs` (the holding directory's own block, when it has one, no longer
this build's or no longer listing the workspaces; rewritten unless
`--dry-run`), `last-fetch` (a workspace never fetched, or not for more than 7
days: a problem), `outstanding` (workspaces with something to push or
resolve: said, never a problem), `lending` (workspaces whose credential is in
their own `session.db` and cannot serve the instance commands, with the
`creds.storage` move that shares it; a problem only when no workspace can
lend), `servers` (more than one server is a problem, since the instance
commands refuse to choose; several accounts on one is said), and `coverage`
(the server's projects with no workspace, one `GET project`; not asked when
`servers` or `lending` is a problem, and a server that cannot be asked is
said). A problem across them makes the exit code at least 1.

Its `administration` check reports and repairs nothing and is always `ok`:
whether the account administers Jira (`mypermissions`), and on Data Center
what the credential reaches of the web pages — two requests for
`/secure/ViewProfile.jspa`, the second in the session the first was given (a
new `JSESSIONID` on it means the server keeps no session for this credential,
so the Move wizard and every admin form are out of reach), and for an
administrator `/secure/admin/ViewFieldScreens.jspa`: open, a secure
administrator (WebSudo) prompt, or a login page. A personal access token that
administers nothing is told it reaches the REST API and not the web pages; a
server that cannot be asked is said so.

Checks a workspace over and repairs what it can: `.jired/` layout and permissions,
missing config defaults, settings that changed name (`checklist.done_transition` →
`children.done_transition`), credentials that are unreadable or no longer where
`creds.storage` says they belong (it moves them), filenames that predate a naming
convention (this is the migration path for zero-padded issue numbers; a file
whose `key:` names another issue than the one the workspace holds it for is an
edited key and is reported, not renamed — nor is a `NEW-` file a create that did
not finish still owns), issue files
whose sections predate one — subtasks written under `## Checklist` move to
`## Children`, and the checklist and the worklogs come back from the last
snapshot — custom fields
that disagree with `ignored_custom_fields` (dropped from every file; restored from
the last snapshot for a file that is still in sync, since after un-ignoring one it
is the file that would read as having cleared the field), database rows pointing at
the wrong file, attachment folders that disagree with `attachments.mode` (in
an attachless workspace its stubs are removed, with any folder that leaves
empty, and the downloaded content left is counted with a pointer to
`attachments prune`; in a lazy one a stub is written for each attachment with
neither content nor stub — offline both ways, and content is never touched),
the `.gitignore` block, the generated agent docs and the agent permission
files.
Renaming files re-links the grouping folders automatically; `--regroup` rebuilds them
even when nothing was renamed and reports what it did under the `groups` check
(`checks[].regrouped`). Idempotent. Exit 1 when something needs a human.
It always surveys first: interactively the repair list is printed and
`apply N repair(s)?` asked before anything is renamed, rewritten or moved; `-y`
and non-interactive runs proceed, `--dry-run` reports and stops. Declining prints
`no changes made` and emits the survey with `dry_run: true`. It takes the
connection flags so a workspace whose stored URL is wrong can still be examined.
JSON: `{"schema":"jired/doctor/1","checks":[{"name":"filenames","status":"fixed","detail":"…","changes":[{"from":"PROJ-9. x.md","to":"PROJ-0009. x.md"}]}],"fixed":1,"pending":0,"problems":0}`.

### `jired config set|add|remove|unset|path|edit [--global]` · `config get KEY` · `config list [--all]`
TOML round-trip preserving comments (`toml_edit`); refuses to store secrets
(points at `init`). Every key declares a `Kind` (`Text`/`Bool`/`Bytes`/`Enum`/`Shaped`), so
`set` validates and canonicalises the value while the typo is still on screen
rather than at the next command that reads it; an unknown key gets a did-you-mean
over `keys::KEYS`. `add`/`remove` edit one value of a setting that holds a list
(`ignored_custom_fields` and `admin.sync`), written as a TOML array and read back — and
given in an environment variable — comma-separated; they build the new list from
the file being edited, never from the resolved value, so a workspace list never
silently absorbs the global one. A changed `ignored_custom_fields` in a workspace
also brings the issue files into line, the repair `doctor` does, and lists them
under `rewritten` in `jired/config/1`: a file that disagrees with the list is one
push misreads, so the step is not optional. With `--global`, or outside a
workspace, it says to run `doctor` instead. `unset` drops the key, and the table it leaves
empty with it. `list` names the file each value came from and `--all` includes
unset settings with their documentation. `path` prints the file a write would go
to and `edit` opens it in `$VISUAL`/`$EDITOR`. None of them requires an
initialized workspace, so `jired config set creds.storage user_config --global`
works in an empty directory before `init`. Setting `attachments.mode` in a
workspace changes what the next pull does, not what is on disk, so it counts the
stubs and attachment files already there and names `doctor` and
`attachments prune` as the way to deal with them.

### `jired whoami [--refresh]` · `jired projects` · `jired boards [--for-project KEY]` · `jired sprints [--board B] [--all]`
Flat commands, not a `list` group. Table / JSON. `whoami --refresh` asks the
server instead of reporting the cached identity, and `GET …/mypermissions`
(Cloud: `?permissions=ADMINISTER,SYSTEM_ADMIN`) for whether the account
administers Jira: JSON `administers` is `"system"`, `"jira"` or `"none"`, and
`null` without `--refresh`; `boards --for-project` is spelled
that way because a `--project` here would shadow the global flag. The listings had
a `--refresh` that did nothing and it is gone; they always ask the server.

`sprints --board` takes a name as well as an id. An id goes straight to the
sprint endpoint — it is what the API wants, and it may name a board outside this
project — so only a name, or no board at all, costs the extra `boards` request
that resolves it. With nothing named, a project with one board uses it, because
there is no choice to make. With several, they are asked in turn: boards over one
project's backlog commonly share a sprint pool and answer identically, and then
there is still no choice to make, so the shared answer is printed. The first
board that disagrees ends the walk and the error lists them all — so genuinely
different boards cost two requests and then say `one of: sprints (12), TSK (13),
TSK board (11)`.

`boards` fills in `project_key` for any board the listing left unlabelled, which
on Data Center is all of them — a board nobody can place cannot be selected by a
script. Two endpoints answer this and neither answers on both deployments:
`location.projectKey` in `/board/{id}/configuration` is a Cloud field that Data
Center omits from that payload entirely, and `/board/{id}/project` lists the
projects the board's filter covers. Each deployment asks the one that answers it
first and falls back to the other, since which of them a given Jira version
populates is not something to bet a `null` on.

One request per unlabelled board, in this command only, and best-effort: a board
that will not answer stays `null` rather than failing a listing that is otherwise
right. So does a board whose filter spans several projects — one project is an
answer, several is genuinely not one, and naming the first would be a guess a
script would then act on.

### `jired fetch-spec [-o/--output DIR]`
Writes the server's own description of the REST API it serves into `DIR`
(default `.`), one file per described module, named for the server and the
version that answered — `jira.corp.example-datacenter-10.7.4-api-2.wadl`. The
name is the point: a bare `application.wadl` in a directory is a file nobody can
place six months later, and two Jiras — or two versions of one — do not answer
the same. The version and the host keep their dots; everything else in a name is
flattened to a dash, so a server that reports something odd as its version still
cannot produce a path.

There is no single document to fetch. Jira mounts its REST modules on Jersey,
which serves a WADL beside each one, so the platform API (`/rest/api/2`), the
Agile API (`/rest/agile/1.0`) and the session endpoints (`/rest/auth/1`) are
three separate requests, and a module a given Jira does not mount is reported
under `skipped` rather than failing the run. Asking takes an XML `Accept`: the
`application/json` every other jired request sends comes back a 406, so the
module carries the header it needs and the transport stays deployment-agnostic.

The Agile half is why this is a command and not a link in the docs. Atlassian
publishes the platform WADL per release on `docs.atlassian.com` and has never
published anything for the Agile API — which is where `boards`, `sprints` and
every sprint move live. The instance itself serves both.

Cloud is refused with exit 10. An Atlassian-hosted site serves no WADL at all,
and the OpenAPI document that covers it is published by Atlassian rather than by
the site, so the hint names that URL instead of jired fetching it: the credential
this client carries belongs to the Jira site and has no business travelling to
`developer.atlassian.com`.

A 200 that is not a description is skipped with a warning rather than written.
An instance behind an SSO proxy answers its login page for every path including
this one, and an HTML login page saved as a `.wadl` is a file that lies for as
long as it sits there. Likewise one module refusing does not fail the run — a
token without permission for the Agile plugin still gets the platform API — and
the run fails only when nothing was written, and then with what the server
actually said rather than a summary that hides it.

Not in the read-only set `init-agents` grants: it writes files to a path the
caller names, which is exactly what that list exists to keep out. Note the name
shares a prefix with the granted `jired fetch`, and the two permission systems
draw that line differently — Codex matches argv tokens, so `["jired", "fetch"]`
does not cover `fetch-spec`, while a Claude Code `Bash(jired fetch:*)` entry
matches on text and may. What it could do with that is write a WADL under a name
it does not choose into a directory it does; worth knowing rather than worth a
different spelling.
JSON: `{"schema":"jired/fetch-spec/1","base_url":…,"deployment":"datacenter","version":"10.7.4","title":…,"output_dir":…,"specs":[{"module","path","file","media_type","bytes"}],"skipped":[{"module","path","reason"}]}`.

### `jired sprint create [NAME] [--board B] [--start TS] [--end TS] [--goal TEXT] [--issues K…] [--push] [-i] [-n]`
The one write that does not go through `push`: a sprint has no file to stage it
in, so this posts `/rest/agile/1.0/sprint` there and then, and `-n/--dry-run`
prints the exact call instead — the same escape hatch `push` offers, for the same
reason. The new sprint is written into the local sprint cache on the way out, so
a `sprint:` naming it resolves before the next fetch has run.

Three rungs, as everywhere: the full-screen form, line prompts, then exit 7
naming what is missing. A name and a board are all it needs, and the board is
only missing when the project has more than one. `--start`/`--end` are read in
the reader's own timezone unless they name one, and go out in UTC; Jira takes
both or neither, so an end on its own is refused rather than sent and silently
dropped, and an end before its start is refused too. State is not settable: a
sprint nobody has started is `future`.

The form prefills the name the board is due — the highest number the board's
sprints have used, plus one, in the same words and the same width, so `Sprint 09`
is followed by `Sprint 10`. Changing the board renumbers it until someone types
over it. A board whose sprints are not numbered gets an empty field rather than a
guess at a naming scheme. A name the board already uses is pointed out beside the
field and not refused: Jira allows it, though it does make an issue's `sprint:`
ambiguous to resolve.

`--issues K1,K2` moves those issues into the sprint the moment it exists, exactly
as `sprint add` would — creating one is almost always followed by filling it. The
moves are ordinary file edits and stage like any other; `--push` sends them in the
same command. `-n` names the issues it would move and creates nothing.

### `jired sprint start SPRINT [--goal T] [--start TS] [--end TS] [-n]` · `jired sprint edit SPRINT [--goal T] [--name T] [--start TS] [--end TS] [-n]`
The other two writes onto a sprint. `create` set a goal only at creation and
nothing moved a sprint out of `future`, so both were the one step in starting a
sprint that had to go through the web UI: `set` writes issue frontmatter, and a
sprint has no file to stage an edit in. These have none either, so like `create`
they send there and then and `-n` prints the call.

One endpoint under both, `POST /rest/agile/1.0/sprint/{id}`, which *merges* —
what is not sent is what the sprint keeps. So only the flags that were given go
into the body, and `--goal ''` is how a goal is taken back off, an empty string
being a different request from an absent key. `--name` renames; issue files spell
a sprint by name, so a rename ends with a hint to `jired pull` and bring `sprint:`
in line. `edit` with no flags at all is exit 7 before anything is fetched.

`SPRINT` is a name or an id, matched the way `sprint add` matches it — against the
cached sprints, preferring an open one where a name repeats. A bare number the
cache finds two different sprints for is exit 2, as there; one that the cache has
never seen is still taken as an id, because the sprint is fetched
from the server either way and it is the server that says whether the id is real.

Two things Jira refuses with a 400 that names nothing, refused here at plan time
as exit 2 instead. A sprint with no dates cannot be started — the message names
which half is missing, and passing `--start`/`--end` sets them and starts it in
the one call. And a board runs one sprint at a time, so a second is refused with
the name of the one in the way. A sprint already `active`, or `closed`, says so
rather than sending. The dates are read in the reader's own timezone unless they
name one, and are checked against what the sprint *would* have rather than only
against each other, so a `--start` after an end that is already set is caught.
JSON: `{"schema":"jired/sprint-update/1","dry_run":false,"sprint":{…}|null,"request":{"method","path","body"}}`.

### `jired sprint close SPRINT [--move-incomplete-to SPRINT] [-n]`
The other half of a sprint's life, and the half that strands issues. Closing one
in the UI leaves everything unfinished pointing at a closed sprint with no
carry-over, and jired had no view of that beyond reading `jired list --sprint` and
comparing it against the board by eye. So this always names them — `9 issue(s) are
not done and stay in the closed sprint: TSK-181, TSK-198, …` — and
`--move-incomplete-to` carries them into the next sprint first.

"Not done" is the status *category* the last fetch recorded, not a status name: a
workflow's `Done` is `Готово` on the next instance, and the category is Jira's own
three-way reading of any of them. A status jired has never seen counts as
unfinished, because carrying an issue that was already done is a move somebody can
undo and stranding one is what this exists to prevent. The set is read off the
working copy, like `list` reads it, so the issues that move are the issues listed.

The carry-over goes first and the close is abandoned if it fails: an issue cannot
be rescued out of a sprint that is already closed, so the order that leaves a
recoverable state is moves, then close. The moves themselves are ordinary
`sprint add` edits, pushed in the same command rather than staged — a close that
left them staged would be the stranding again, one step removed. A target that is
itself closed, or is the sprint being closed, is exit 2; so is closing a `future`
sprint, or one already closed.
JSON: `{"schema":"jired/sprint-close/1","dry_run":false,"closed":true,"sprint":{…}|null,"request":{…},"incomplete":[{"key","file","status"}],"carried_to":{"id","name"}|null,"issues":[{"key","file","changed"}],"push":{…}|null}`.

### `jired releases [--all]`
The project's versions — what `fix_versions:` and `affects_versions:` name — as
the server holds them now (`GET …/project/{key}/versions`): id, state, name, and
the start and release dates. Released and archived versions are hidden without
`--all`, the way `sprints` hides closed sprints; `--json` always carries all of
them. The listing replaces the cached one, which is what `push` checks version
names against. The project is `--project`, else `workspace.project`.
JSON: `{"schema":"jired/releases/1","project":"TSK","versions":[{"id","name","project_id","description","released","archived","start_date","release_date"}]}`.

### `jired release create NAME [--start D] [--release-date D] [--description T] [--issues K1,K2] [--push] [-n]`
Versions had no command at all, so a sprint whose tasks were scripted still
needed the web UI for the version the release task points at. The group is
`release` because `jired version` already says which binary this is.

Like `sprint create`, it posts there and then (`POST …/version`) — a version has
no file to stage it in — and `-n/--dry-run` prints the call. The body names the
project by `projectId`, the spelling both deployments take; Cloud documents the
key as deprecated. The id comes from any version the project already has, or
from `GET …/project/{key}` for its first. A name the project already has is exit
2 naming it, rather than Jira's 400. Dates are days (`2026-10-29`), because that
is all Jira keeps of a version's; a release date before the start is exit 2.

The new version goes into the cache on the way out, so `fix_versions:` can name
it straight away. `--issues` adds it to those issues' `fix_versions:` — appended,
the rest of the list kept — as staged edits, and `--push` sends them.
JSON: `{"schema":"jired/release-create/1","dry_run":false,"project":"TSK","version":{…}|null,"request":{"method","path","body"},"issues":[{"key","file","changed"}],"push":{…}|null}`.

### `jired release edit VERSION [--name T] [--description T] [--start D] [--release-date D] [-n]` · `jired release archive VERSION [-n]`
One endpoint under both, `PUT …/version/{id}`, which merges: only what was
given is in the body, and `--description ''` is how a description comes off.
`VERSION` is a name or an id, matched against the project's listing as the server
returns it — the id first, then the name without regard to case. A miss is exit
2 listing the unreleased versions. `edit` with no flags is exit 7 before anything
is asked; renaming onto a name that exists is exit 2. Issue files spell a version
by name, and renaming one does not touch the issues, so an ordinary fetch does
not see it: a rename ends with a hint to `jired fetch --full` and then `pull`.
`archive` sets `archived`, which takes the version out of Jira's pickers; one
already archived says so.
JSON: `{"schema":"jired/release-update/1","dry_run":false,"project":"TSK","version":{…}|null,"request":{…}}`.

### `jired release ship VERSION [--date D] [--move-unfixed-to VERSION] [-n]`
Marks the version released, and does for it what `sprint close` does for a
sprint: names the issues in the working copy whose `fix_versions:` hold it and
whose status *category* is not `done` — `2 issue(s) are not done and stay in the
released version: TSK-181, TSK-198` — and with `--move-unfixed-to` moves them on
first. The move swaps the one version for the other in each list, keeping any
other version the issue is in, and is pushed in the same command; if it fails,
the version is left unreleased. Releasing goes after the move because a version
that shipped with work still pointing at it is the state the flag exists to
prevent.

This is jired's own move, not Jira's `moveUnfixedIssuesTo`: that one moves what
is *unresolved* — a different question from "not done" on a workflow that never
sets a resolution — and moves it out of sight of the working copy. Here the set
that moves is the set that was listed.

The release date is `--date`, else the date the version was planned for, else
today, and is only sent when it differs from what the version holds. A version
already released, or archived, is exit 2; so is moving to itself, or to one that
has shipped.
JSON: `{"schema":"jired/release-ship/1","dry_run":false,"released":true,"project":"TSK","version":{…}|null,"request":{…},"unfinished":[{"key","file","status"}],"moved_to":{"id","name"}|null,"issues":[{"key","file","changed"}],"push":{…}|null}`.

### `jired filters [--mine | --favourite]`
Saved filters, one per line: id, a star when this account has it as a
favourite, the name, the owner (`you` for this account) and who it is shared
with, in `--share` spelling. Without a flag Cloud lists what the account owns
(`GET …/filter/search?accountId=…`) together with its favourites (`GET
…/filter/favourite`). Data Center's description has no `filter/my` and no
`filter/search` — `filter/favourite` is the only listing it serves — so there
every listing, `--mine` included, is read out of the favourites, and a hint says
so. JSON: `{"schema":"jired/filters/1","listing":"all"|"mine"|"favourite","filters":[{…}]}`,
each filter `{"id","name","description","owner":{"id","display_name"}|null,"jql","favourite","share_permissions":[{"id","type","spec","project","role","group","user"}],"url"}`.

### `jired filter show FILTER` · `jired filter run FILTER [--limit N] [--count] [--columns C] [--keys]`
`show` prints one filter: owner, star, each share with its id, the description,
the link — `…/issues/?filter=ID`, the same path on both deployments — and the
JQL. JSON: `{"schema":"jired/filter/1","filter":{…}}`. `run` runs the filter's
JQL through `jired search`, flags and output alike: its document is
`jired/search/1`.

`FILTER` is an id or a name, matched the way `--sprint` is. `id:10400` is the id
and nothing else. A bare number is looked up both as an id (`GET
…/filter/{id}`) and as a name, and taken only when the two readings agree; a
name more than one filter carries — two people saving the same query under the
same name — is exit 2 with `details.ids` and a hint naming each `id:`. Names are
matched whole and without regard to case. Cloud finds a name among every filter
the account can see (`filter/search?filterName=…`, which matches a part of the
name, narrowed here to the whole); Data Center only among its favourites, and a
miss there says to pass the id. Jira answers a filter that does not exist and
one the account cannot see with the same 400, and both are a miss.

### `jired filter create NAME --jql JQL [--description T] [--favourite|--no-favourite] [--share SPEC]… [-n]`
Saving a JQL needed the browser, or a hand-made call with a token taken out of
the session store. Like `release create`, it goes straight to the server and
`-n/--dry-run` prints the calls; a dry run's follow-up calls write `{id}` for the
id the filter has not been given.

The JQL is run first, as a search with room for no issues: Jira saves a filter
whose query it cannot run without a word. A 400 from that search is exit 2 with
the server's message, before anything is written, in a dry run too; the count is
`matches`, and is said either way. A name this account already has a filter of
is exit 2 naming it, rather than Jira's 400.

The filter is a favourite unless `--no-favourite` says otherwise: Jira's own
"Save as" stars a filter, and on Data Center a favourite is the only kind a name
can find. Data Center takes `favourite` in the `POST …/filter` body; Cloud stars
it with `PUT …/filter/{id}/favourite` after. Each `--share` is a `POST
…/filter/{id}/permission` once the filter exists. A SPEC is `project:KEY`
(sent as the project's id), `group:NAME`, `user:NAME` (looked up, and sent as
the account id on Cloud and the username on Data Center; a name that matches
several people is exit 2), `authenticated` or `global`; a project role is
refused. If a share fails the filter is kept, and the hint is the `filter share`
that finishes the job. Data Center applies the account's default share scope to
a filter made over REST, so a share nobody asked for is warned about with the
command that removes it.
JSON: `{"schema":"jired/filter-create/1","dry_run":false,"filter":{…}|null,"matches":12,"requests":[{"method","path","body"}]}`.

### `jired filter edit FILTER [--name N] [--jql JQL] [--description T] [--favourite | --no-favourite] [-n]`
`PUT …/filter/{id}` with the name and only the fields given: Cloud refuses an
edit without a name, and the server merges the rest. `--description ''` clears
it. A new `--jql` is checked as `create` checks it. On Cloud the star is its own
call (`PUT` or `DELETE …/filter/{id}/favourite`), so `--favourite` alone sends
no `PUT` of the filter; on Data Center it is `favourite` in the body. A star the
filter already has is said and not sent. No flags is exit 7; sharing is `filter
share`.
JSON: `{"schema":"jired/filter-update/1","dry_run":false,"filter":{…}|null,"matches":12|null,"requests":[…]}`.

### `jired filter share FILTER (--add SPEC | --remove SPEC)… [-n]`
`--remove` takes a spec as `filter show` prints it (`project:TSK/Developers`
for a role share) or the share's id, and is `DELETE
…/filter/{id}/permission/{permission-id}`; a spec the filter is not shared with
is exit 2 listing the ones it is. `--add` is the `POST` `create --share` sends;
a share the filter already has is said and skipped. Removals go first. Adding
`global` warns that Jira drops every other share of a public filter.
JSON: `jired/filter-update/1`, `matches` null.

### `jired filter delete FILTER [-n]`
`DELETE …/filter/{id}`, after a confirmation: at a terminal it asks, and
anywhere else it needs `--yes` and is exit 7 without it. A filter another
account owns is exit 3 before anything is sent — the filter a name matched may
be the one somebody's board runs on.
JSON: `{"schema":"jired/filter-delete/1","dry_run":false,"deleted":true,"filter":{…},"request":{…}}`;
`deleted` is false on a dry run and when the question was answered no.

### `jired user show USER` · `jired user find TEXT [--limit N]`
The server's directory, as an administrator sees it — where `jired users` is the
offline list of people the workspace mentions. USER is what the deployment names
a person by — the username on Data Center, the account id on Cloud — or the
mention `@[Name](id)`; never an e-mail address or a display name, which is what
`find` is for. `show` is `GET …/user?username=…` (Cloud `accountId=…`) with
`expand=groups,applicationRoles`, which a 10.7.4 honours though its description
does not declare it; a user the server does not have is exit 2 with the hint
`jired user find`. `find` is `GET …/user/search` — `username=` with
`includeInactive=true` on Data Center, `query=` on Cloud — at most `--limit`
(20). An account that may not browse users is the server's refusal, exit 3.
JSON: `{"schema":"jired/user/1","user":USER}` and
`{"schema":"jired/user-search/1","query","users":[USER]}`, a USER being
`{"id","key"|null,"display_name","email"|null,"active","mention","groups","application_roles"}`;
`groups` and `application_roles` are filled by `show` only.

### `jired user create --email E [--name N] [--username U] [--group G]… [--notify] [-n]`
Data Center: `POST …/user` with `name`, `displayName`, `emailAddress` and
`notification` — no password, ever; `--notify` has Jira mail a link to set one.
`--username` and `--name` are required there, and a username the server has is
exit 2. Cloud: an invitation, `POST …/user` with `emailAddress` and
`products: ["jira-software"]`; `--username` and `--name` are exit 2, the person
naming themselves, and the new account's id is found afterwards by its address.
Each `--group` must exist (exit 2 before anything is sent) and is a `POST
…/group/user` after the create; a dry run writes `{accountId}` for the id Cloud
has not given yet. Afterwards the user is read back: a name, an address or a
group the server answered and did not keep is exit 10.
JSON: `{"schema":"jired/user-create/1","dry_run","done","user":USER|null,"requests":[CALL]}`.

### `jired user edit USER [--name N] [--email E] [--username U] [-n]` · `jired user deactivate|activate USER [-n]`
Data Center only: `PUT …/user?username=…` with only the members that change —
`name`, `displayName`, `emailAddress`, `active`. A value equal to the one held is
dropped, and nothing left is `nothing to change`, exit 0, `done: false`. No flag
at all is clap's usage error. `deactivate` asks first (exit 7 off a terminal
without `--yes`) and refuses the signed-in account, exit 2. A 400 or 403 adds the
hint that the account may live in an external directory Jira cannot change. Read
back; a field not as sent is exit 10. On Cloud all three are exit 10 before any
request: accounts there are changed through Atlassian's organization API.
JSON: `{"schema":"jired/user-update/1","dry_run","done","action":"edit"|"activate"|"deactivate","user":USER,"changes":[{"field","from","to"}],"requests":[CALL]}`.

### `jired user remove USER [-n]`
`DELETE …/user?username=…` (Cloud `accountId=…`, which takes the user off the
site and leaves their Atlassian account). Asks first, as `filter delete` does;
the signed-in account is exit 2. Read back: a user still there is exit 10.
JSON: `{"schema":"jired/user-delete/1","dry_run","done","user":USER,"requests":[CALL]}`.

### `jired groups [TEXT]` · `jired group show GROUP [--limit N]`
`groups` is `GET …/groups/picker?query=TEXT&maxResults=1000`, names sorted
ignoring case. GROUP is a group's name, matched whole and ignoring case; on
Cloud its id is taken from the same listing and every call names the group by
it. `show` is `GET …/group/member` with `includeInactiveUsers=true`, the first
`--limit` (50) members, and says how many more there are.
JSON: `{"schema":"jired/groups/1","query":TEXT|null,"groups":[GROUP]}` and
`{"schema":"jired/group/1","group":GROUP,"members":[USER],"total":N}`, a GROUP
being `{"name","id"|null}`.

### `jired group create NAME [-n]` · `jired group delete GROUP [--swap GROUP] [-n]`
`create` is `POST …/group {"name"}`; a name the server has is exit 2. `delete`
is `DELETE …/group?groupname=…[&swapGroup=…]` (Cloud `groupId`, `swapGroupId`),
after a question naming how many members the group has — exit 7 off a terminal
without `--yes`. `--swap` hands the group's place in schemes and visibility to
another, and its members with it; naming the same group is exit 2. A group the
signed-in account is in is refused without `--swap`, exit 2. Both read back:
a group missing after a create, or there after a delete, is exit 10.
JSON: `{"schema":"jired/group-create/1","dry_run","done","group":GROUP|null,"requests":[CALL]}`,
`{"schema":"jired/group-delete/1","dry_run","done","group":GROUP,"members":N,"swap":GROUP|null,"requests":[CALL]}`.

### `jired group add|remove GROUP USERS… [-n]`
Every USER is found first: one the server does not have is exit 2 with nothing
sent. The group's members are read, every page, and a user already in it (for
`add`) or not in it (for `remove`) is skipped with the reason rather than sent a
call the server would refuse; nothing left is exit 0, `done: false`. One `POST
…/group/user?groupname=… {"name"}` (Cloud `groupId=…`, `{"accountId"}`) or
`DELETE …/group/user?groupname=…&username=…` per user, in order; the first
failure stops, with `sent` in the details and a hint saying how many went out.
`remove` refuses the signed-in account, exit 2. The members are read again
afterwards; one not where the call put them is exit 10.
JSON: `{"schema":"jired/group-update/1","dry_run","done","action":"add"|"remove","group":GROUP,"users":[USER],"skipped":[{"user":USER,"reason"}],"requests":[CALL]}`.

### `jired create` — the field flags
`--assignee`, `--sprint`, `--labels`, `--priority`, `--component` (repeatable),
`--epic`, and `--set field=value` (repeatable) for everything else, including an
instance's custom fields by id. They go through `Frontmatter::set_field`, the
same setter `jired set` uses, so the two cannot disagree about what a field is
called or how a value is spelled. Precedence is template, then flag, then
`--set`, which is what lets one skeleton stamp out variations.

`--template` takes a name under `.jired/templates` or a path, preferring the
named one when both exist. A template is a partial file: the identity fields
(`key`, `id`, `jired`) are supplied if it does not carry them, so a skeleton with
frontmatter no longer needs a placeholder key to get past the parser.

### `jired show ISSUE… [--raw|--path|--section S,…]`
Everything the workspace knows about an issue, from the file when there is one
and from the snapshot when there is not — the preference `create --like` uses
too, and the reason both live on `cmd::lookup`. The default is the issue as jired
models it; `--raw` is the server's own payload.

`--path` prints the issue's file and nothing else, relative to the workspace, so
`$EDITOR "$(jired show TSK-710 --path)"` works. File names carry a zero-padded
number — `TSK-0710. Summary.md` — so `ls TSK-710*` finds nothing, and guessing
the padding is not something a caller should have to do. `ISSUE` is a key in any
case and with or without the padding. An issue the workspace knows but has no
file for is exit 2, as is one it does not know at all. Every form of the JSON
carries `file`, null when there is none.

Several issues are shown one after another. The JSON for one is the document
it always was; for several it is `issues`, one such document each, in the order
asked. `--section` takes a comma-separated list of `fields` and the file's own
sections — `description`, `checklist`, `children`, `comments`, `worklogs`,
`attachments` — and prints only those, each under its `## ` heading and exactly
as the file has it, in the file's order; the JSON adds their text under
`sections`. Reading the description and comments of four issues was a loop over
`--path` and an `awk` per file. An unknown section is exit 2 naming the others.

`--raw` is the point of the command. An unset field is not written into a `.md`
file, so the file cannot answer "is this empty, or does this instance not have
that field?" — and the answer was `sqlite3 .jired/state.db` with `json_extract`
over `remote_raw`, an agent reverse-engineering a private schema to ask
something the tool already knows.
JSON: `{"schema":"jired/show/1","key":"PROJ-142","file":"PROJ-0142. Fix login flow.md","source":"file","frontmatter":{…},"description":"…"}`.

### `jired fields [TEXT] [--custom]`
What this instance's fields are called, out of the definitions the last fetch
cached — or, run outside a workspace, as `GET field` answers. `custom:` keys a value by its Jira id, which is the only name stable
across instances and the only one nobody can read; finding out what
`customfield_10015` is meant opening `state.db` in `sqlite3`. `TEXT` filters on
the name or the id, `--custom` narrows to the instance's own.
JSON: `{"schema":"jired/fields/1","count":42,"fields":[{"id","name","custom","schema_type","items"}]}`.

### `jired issue-types [TEXT] [--subtask | --standard] [--for-project KEY]` · `jired statuses [TEXT] [--for-project KEY]` · `jired priorities` · `jired resolutions` · `jired link-types [TEXT]`
What the instance lets the built-in fields hold: the values of `type:`,
`priority:` and `resolution:`, what `transition --to` and `list --status` name,
and the directions a `links:` line and `jired link` take. Always asked of the
server, as `roles` and `projects` are; nothing is cached. The way to find them
before was the distinct values in `state.db`, which shows only what synced
issues already use. `TEXT` keeps what contains it in the name or the id
(`link-types` also either direction), ignoring case.

| Command | Data Center | Cloud |
|---|---|---|
| `issue-types` | `GET issuetype` | `GET issuetype` |
| `issue-types --for-project KEY` | `GET issue/createmeta/KEY/issuetypes`, every page | `GET project/KEY` for its id, then `GET issuetype/project?projectId=ID` |
| `statuses` | `GET status` | `GET statuses/search`, every page |
| `statuses --for-project KEY` | `GET project/KEY/statuses` | the same |
| `priorities` | `GET priority` | `GET priority/search`, every page |
| `resolutions` | `GET resolution` | `GET resolution/search`, every page |
| `link-types` | `GET issueLinkType` | the same |

`--for-project` is spelled as on `boards`, since `--project` is the global flag,
and has no default: these are questions about the instance, and the project is
asked about only when named. With it, `issue-types` is what the project can
create — the question `create --type` raises — and `statuses` lists each
status its workflows use once, with `by_issue_type` naming which type's
workflow has which; a `TEXT` narrows the map to what is listed and drops a type
left with nothing. A project the server does not have is exit 2.
`--subtask` and `--standard` keep one kind of issue type; both is exit 2.
Issue types, statuses and link types are sorted by name; priorities and
resolutions keep the server's order, which for priorities is the ranking.
A status's `category` is `new`, `indeterminate` or `done` — the keys
`list --category` takes, Cloud's `TODO`/`IN_PROGRESS`/`DONE` read as them —
or `undefined`.
JSON:
`{"schema":"jired/issue-types/1","query":TEXT|null,"project":KEY|null,"issue_types":[{"id","name","subtask","hierarchy_level"|null,"scope_project"|null,"description"|null}]}`
(`hierarchy_level` and `scope_project`, a team-managed project's id, are Cloud's),
`{"schema":"jired/statuses/1","query":TEXT|null,"project":KEY|null,"statuses":[{"id","name","category"}],"by_issue_type":{TYPE:[STATUS_ID]}|null}`,
`{"schema":"jired/priorities/1","priorities":[{"id","name","description"|null}]}`,
`{"schema":"jired/resolutions/1","resolutions":[{"id","name","description"|null,"default"|null}]}`
(`default` is Cloud's), and
`{"schema":"jired/link-types/1","query":TEXT|null,"link_types":[{"id","name","outward","inward"}]}`.

### `jired users [TEXT]`
The people this workspace knows and the mention that names each, offline: the
assignees, reporters, comment and worklog authors in the snapshots, and every
`@[Name](id)` in the files. The id is the half of a mention nobody can type — an
account id on Cloud, a username on Data Center — and finding one was a `grep`
over the working copy that also listed a renamed person once per name. One entry
per id: named by the name seen most recently (the issue's last update, the
comment, the worklog — a mention in a file carries no date and never outranks
one that does), the others under `also_known_as`. Most mentioned first. `TEXT`
filters on any of the names or the id, ignoring case.
JSON: `{"schema":"jired/users/1","count":1,"users":[{"display_name","account_id","mention":"@[Name](id)","also_known_as":[],"seen":12}]}`.

### `jired list [--summary-contains T] [--label L] [--status S…] [--not-status S…] [--category new|indeterminate|done] [--sprint S] [--assignee U] [--issue-type T] [--columns COLS] [--keys]`
`search` is JQL on the server; this is its offline half, and the other half of
any bulk edit — choosing what to edit. Without it the choice was a `grep` over
the `.md` files, which means the caller writing regexes against jired's own
format, and is wrong the moment a filename and a summary disagree (the filename
is cosmetic).

It reads the **files**, not the snapshot: the files are what a following
`label add` or `set` will edit, so what this lists and what those change are the
same set even when the working copy is ahead of the last fetch. A file that will
not parse is skipped rather than failing the listing — `doctor` and `diff` are
where a broken file is reported.

Every filter is a conjunction, and every comparison ignores case: these are
values read off a screen and typed back. `--summary-contains` is a substring,
because that is what looking for `[ALL]` means; the rest match a whole value,
because a status half-named is a different status. `--issue-type` is one of
those: an instance whose nine type names differ by a prefix — `Task`, `Sub-task`,
`Analytics sub-task`, `Sub-task bug` — would answer a different question under a
substring, so `--issue-type sub-task` is `Sub-task` and nothing else.
`--assignee` is the exception it looks like it is not: a substring of the file's
`@[Name](id)`, so either half finds the person. `--sprint` asks where the issue
*is*, which is the last entry of its sprint history.

A repeated `--status` is the one disjunction — an issue is in one status, so
several can only mean "any of" — and `--not-status` (also repeatable) excludes
by exact name. `--category` selects by Jira's own three buckets
(`new`/`indeterminate`/`done`), which is what "everything not finished yet"
means across differently-named workflows and is the same vocabulary the picker's
`ui.issues.filter` takes; naming the negation status by status breaks the day a
workflow gains one. The bucket behind a status name is the server's
classification, read off the snapshots — every status a workflow uses is on some
pulled issue — so a status jired has never seen (typed into a file by hand) has
no category and `--category` does not claim it.

Bare, it prints a line per matching issue: key, status, summary. `--keys` prints
the keys alone, one per line, with no heading, count or colour, so the output is
an argument list:
`jired list --keys --label regular | xargs jired sprint add --sprint "Sprint 44"`.

`--columns` names the fields instead, in the order it names them, out of `key`,
`type`, `status`, `assignee`, `summary`, `sprint`, `labels`, `parent`, `epic`,
`priority`, `fix_versions` and `file` — the
fields of the JSON document and nothing besides, so the two cannot disagree
about what an issue is. It answers the question the default line cannot: which of
these are `Task`s and who has them, on an instance where the type names differ by
a prefix. The layout follows the stream rather than a flag, because the caller
should not have to say which of the two it is: columns are padded to line up when
stdout is a terminal and separated by a single tab when it is not, so
`jired list --columns key,type,assignee | cut -f2` works without a JSON parser.
An issue with nothing in a column gets an empty cell, never a placeholder, and a
tab or newline inside a value is flattened to a space rather than being allowed
to forge a column boundary. `assignee` is the name out of `@[Name](id)` and
`sprint` is where the issue is *now*, the last of the ones it has been in; the
id and the whole history are in `--json`, which is also where anything no column
offers lives.

`sprint` in the JSON is that whole history, oldest first, exactly as the file's
`sprint:` has it — and not the last of it, the way the filter and the column read
it. The difference between the two is what splits carry-over from new work, and
answering that used to mean parsing the `.md` files instead of using `--json`.
JSON: `{"schema":"jired/list/1","count":2,"issues":[{"key","file","summary","status","type","labels","assignee","sprint":["Sprint 42","Sprint 43"]}]}`.

### `jired label add|remove|set LABEL ISSUES… [--push] [--dry-run]`
Labels are a list, so there are three verbs: `add` and `remove` touch one label
and leave the rest, `set` replaces the lot and takes several comma-separated.
Staged like `assign` — the file is written, `status` and `diff` show it, `push`
sends it, `--push` sends it now. An issue that already has the label (or already
lacks it, for `remove`) is reported and not staged: staging a change that does
nothing only gives `push` something to explain.

A label containing whitespace is exit 2 — Jira labels have no spaces, so it is a
list somebody separated the wrong way — and so is passing several to `add` or
`remove`, which act on one at a time.
JSON: `{"schema":"jired/label/1","operation":"add","labels":["regular"],"issues":[…],"pushed":false}`.

### `jired link ISSUES DIRECTION OTHERS [--push] [--dry-run]` · `jired link ISSUES --web URL [--title T]` · `jired unlink ISSUES [DIRECTION] OTHERS` · `jired unlink ISSUES --web URL`
Writes the `links:` line push turns into a link, without touching the YAML:
`jired link TSK-740 is blocked by TSK-739`. The direction is the words between
the two keys, so it needs no quotes, and either end may be several keys
comma-separated. It is checked against the link types the last `fetch` listed
and written in the instance's own spelling, so `Blocks` becomes `blocks`; a
direction the instance does not have is exit 2 naming the ones it does. With no
list cached nothing is checked here, and push refuses an unknown one at plan
time as it always has. Linking an issue to itself is exit 2. `--web URL
[--title T]` writes a `- web:` line instead; the same URL with a new title
replaces the line rather than adding a second link to the page.

`unlink` takes the lines out: with a direction, that link; without one, every
link between the two issues; with `--web URL`, the web link to that page.
Staged like `label` — `status` and `diff` show it, `push` sends it, `--push`
sends it now — with `staged` and `next` in the JSON. An issue line goes before
the first web line, where a pull puts it. A line already there (for `unlink`,
already absent) is reported and not staged.
JSON: `{"schema":"jired/link/1","operation":"link","links":[{"direction":"blocks","key":"TSK-741"}],"issues":[…],"staged":true,"next":"jired push TSK-740","pushed":false}`.

### `jired parent ISSUES… --to ISSUE [--push] [--dry-run]`
Writes `parent:` across several sub-tasks at once, staged like `label` and
`sprint add`: the same edit a text editor makes, without opening four files to
correct one misfiling. `--to` takes a key or a path, and something that is not
an issue key is exit 2 rather than a value pushed at the server. An issue
already under that parent is reported and not staged, and an issue named as its
own parent is exit 2 — the shape a mistyped `--to` usually takes.

What `push` does with the staged line differs by deployment and neither this
command nor the file carries that difference; see `push` above for the Move
wizard Data Center needs and the verification that follows it. Where the
workspace's credential cannot open a web session, staging a *sub-task's* parent
warns that `push` will refuse it — a warning and not a refusal, because the line
is what the file should say once the move is made in Jira, and an ordinary
issue's `parent` is a field update the same credential sends without trouble.
JSON: `{"schema":"jired/parent/1","parent":"PROJ-150","issues":[…],"pushed":false}`.

### `jired set --field F --value V ISSUES… [--push] [--dry-run]`
The general form of the three above, for the fields that do not earn their own
spelling: `components`, `story_points`, `priority`, and an instance's own custom
fields by id. Without it, setting one of those across six issues meant a script
rewriting the YAML — the caller parsing jired's file format, which breaks the
first time the format moves.

`--field` takes any name in `frontmatter::EDITABLE` or a `customfield_*` id;
`--value` takes the text a person would type, with commas separating a list and
an empty string clearing the field (what a push sends as `null`). A custom value
that parses as JSON is stored as JSON, which is how a multi-select is written in
the file; otherwise a custom field whose schema is a list — multi-select,
checkboxes, labels — takes commas like the built-in ones, `red,blue` being two
values. On Cloud a paragraph field's text is sent as a document, converted the
way a description is, since Cloud refuses a bare string there. `links` is refused — it is a list of maps, not a value — and so are
`key` and `id`, which identify the issue.

Both checks happen before a file is opened: a field nobody can write is a
mistake about the command, not about one of the issues, and finding out on the
fourth would leave three already edited.
JSON: `{"schema":"jired/set/1","field":"priority","value":"Low","issues":[…],"pushed":false}`.

### `jired sprint add ISSUES… --sprint S [--push] [--dry-run]` · `jired sprint remove ISSUES… [--push] [--dry-run]`
The scriptable single-field commands for an issue's sprint, alongside
`transition`, `assign` and `comment`, and behaving like them: the frontmatter is
written, the change shows up in `status` and `diff`, and `push` sends it — or
`--push` does, straight away. What they save is knowing where `sprint:` sits in
the key order and that its last entry is the one a move can act on.

`--sprint` takes a name or an id, matched against the sprints the workspace has
fetched, preferring an open one where a name repeats; the board's own spelling is
what gets written, whatever case was typed. A bare number is read both ways — as
a sprint's id and as the number that ends a name, `17` for `TSK Sprint 17` — and
is taken only when every reading finds the same sprint. Where the id is one
sprint and the name another, which is every sprint on an instance whose ids run
ahead of its names, it is exit 2 naming both: the full name or `id:17` says
which. A name no board knows is exit 2 here,
listing the open ones — the same condition `push` could only report afterwards as
a warning, having already skipped the issue.

The list is a history, so a move appends and drops any earlier entry for the same
sprint rather than leaving the name in twice. An issue already in the sprint is
reported and not staged: staging a change that does nothing would only give `push`
something to explain. `remove` empties the list, which is what the backlog looks
like in a file. Issues are named as keys or file paths, positionally or
comma-separated; one that the workspace does not have is a warning and the others
still move, and exit 2 only when none of them are here.
Without `--push` nothing reaches the server, and the JSON says so where an agent
reads it rather than only in a stderr hint: `staged: true` and `next`, the push
that sends it. `label`, `parent`, `assign`, `set` and `link` carry the same two
fields. An issue whose file the edit put back to the server's copy — `unlink`
of a link that was only staged — has `differs: false` and is not counted as
staged: there is nothing for push to send.

`--dry-run` on any staging command — these, `link`, `comment`, `logwork`,
`transition`, `attach` and `create` — is the dry run of the push it would
make, with or without `--push`. The change is staged so the plan has something
to plan from, and afterwards every file is put back as it was: what it held
before, not base, so an edit already waiting there survives, and a rename the
change made is undone with its attachment folder. A dry run that left the change
behind gave the next plain `push` something nobody had asked to send.
JSON: `{"schema":"jired/sprint-move/1","sprint":{…}|null,"issues":[{"key","file","changed","differs"}],"staged":true,"next":"jired push PROJ-142","pushed":false}`.

### `jired version [--changelog [--since VERSION] | --full-changelog]`
The same lines `--version` prints, as a command — and, with `--changelog`, the
running version's section of the `CHANGELOG.md` the binary was compiled from, or
with `--full-changelog` the whole file. `jired --changelog` and `jired
--full-changelog` are the same two. Compiled in rather than read from
disk on purpose: the copy that describes the binary in your hand is the one it
was built with, a checkout beside it has moved on, and an installed binary has no
checkout at all. `--since 0.40.0` widens `--changelog` to every version after that one. It
costs ~150 KB of `.rodata` today, which is the whole price of being
able to answer "what changed" without the source.
JSON: `{"schema":"jired/version/1","version":"0.3.0","commit":"9212430","built":…,"rustc":…,"target":…,"changelog":null}`.
`target` is in the document only. `changelog` is null unless a changelog was asked for: every agent that never reads
it would otherwise pay for it in every document.

### `jired --version` / `-V`
`-V` is one line — `jired 0.3.0 (9212430 2026-08-21T10:49:39Z)`; `--version` adds
the compiler, with a line for each part. The commit carries a `-dirty` suffix when the tree had
uncommitted changes, and reads `unknown` when built from a tarball with no git.
`SOURCE_DATE_EPOCH` fixes the timestamp for reproducible builds.

### `jired --agents-help`
The specification for agents, as one Markdown document: the instructions
`init-agents` writes into a workspace, then the long help of every command, with
the global flags listed once. Both are rendered from the CLI's own definitions.
It is some 150 KB; `jired <command> --help` is the cheaper question about one
command. Agents may run it without asking.
JSON: `{"schema":"jired/agents-help/1","version":"0.3.0","text":…}`.

### `jired completion <shell>`
Via `clap_complete`, for bash/zsh/fish/powershell/elvish; `--help` says where each
shell wants the script. Config keys, schema names and enum values complete; issue
keys do not, because completion must not open the database.

### `jired init-agents`
`jired init-agents [--print] [--no-docs] [--no-permissions] [--all-workspaces]`
`--all-workspaces` rewrites each workspace's files under the holding directory
(Global contract), and not the directory's own.
Rewrites `CLAUDE.md`/`AGENTS.md` and the two permission files that let an agent run
the read-only commands without asking: `.claude/settings.json` (`permissions.allow`
entries, merged into whatever else the file holds) and `.codex/rules/default.rules`
(execpolicy `prefix_rule`s). The Markdown and the rules file are overwritten only
between jired sentinel markers; the JSON is merged, never pruned, because an entry
someone added by hand is a decision.

The granted set is one table in `cli/cmd/init_agents.rs`, so the docs, the allow-list
and the rules cannot disagree; the line it draws is "sends nothing to Jira and writes
nothing into the working copy", which lets `fetch` and `--dry-run` in and keeps every
writing command out. Both systems match a command-line prefix, so global flags have to
follow the subcommand.

The Markdown block opens `<!-- BEGIN jired v0.7.0 -->`: the version that wrote it.
The marker is *found* by its `<!-- BEGIN jired` prefix, so a block an older jired
stamped is replaced in place rather than left with a second one appended under it,
and the closing marker is looked for after the opening one so prose above the block
cannot truncate it. A block whose stamp or body is not this build's is what
`jired status` reports as `stale_agent_docs` and what `doctor`'s `agents` check
repairs, naming the version that wrote it.
JSON: `{"schema":"jired/init-agents/1","files":[…],"permissions":[…]}`.

**In the directory that holds the workspaces** — no enclosing workspace, and
at least one directly under it — it writes that directory's own four files.
`CLAUDE.md`/`AGENTS.md` are short: a table of the workspaces (directory,
project, server), how to address one from there (`--dir KEY`, after the
subcommand so the permission patterns match), how to add a project (`jired
init --dir KEY --project KEY --no-input`), which instance reads run there
without `--dir` (`cmd::session::INSTANCE_READS`), the fan-out commands, and
the rules that carry over; the file format is left to each workspace's own
docs. The block has its own markers, `<!-- BEGIN jired-workspaces v0.48.0 -->`
… `<!-- END jired-workspaces -->`, so `status` and `doctor` never read it as a
stale workspace block. The permission files are the same as a workspace's.
`--print`, `--no-docs` and `--no-permissions` behave as they do in a
workspace. The JSON adds `"workspaces":[{"dir","project","server"}]`.

### `jired schema [name]`
Prints JSON Schemas: frontmatter, every `jired/*/1` output, the error shape.
