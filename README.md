<h1 align="center">jired</h1>

<p align="center">
  <strong>Jira issues as Markdown files.</strong><br>
  Offline-first, with a sync you already know: <code>fetch</code>, <code>pull</code>, <code>diff</code>, <code>push</code>.
</p>

<p align="center">
  <a href="#license"><img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg"></a>
  <a href="#install"><img alt="Rust 1.100.1 or newer" src="https://img.shields.io/badge/rust-1.100.1%2B-orange.svg"></a>
  <a href="#cloud-or-data-center"><img alt="Jira Cloud and Data Center" src="https://img.shields.io/badge/Jira-Cloud%20%C2%B7%20Data%20Center-0052CC.svg"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#quickstart">Quickstart</a> ·
  <a href="#what-a-file-looks-like">The file</a> ·
  <a href="#commands">Commands</a> ·
  <a href="#for-agents">For agents</a> ·
  <a href="#when-something-goes-wrong">Troubleshooting</a>
</p>

<p align="center">
  <img src="docs/assets/cycle.svg" width="860" alt="A terminal session: jired pull writes three issues as Markdown files, one is edited offline, jired diff shows the changed summary and a new comment, and jired push sends both to Jira.">
</p>

`jired` fetches issues into the current directory as `.md` files and gives you a
git-like cycle — `fetch`, `pull`, `diff`, `push` — to sync them back. All reads
and edits work without a network; only `fetch`, `pull`, and `push` need one.

Supports **Jira Cloud** (REST v3, ADF) and **Jira Data Center** (REST v2, wiki
markup) behind one interface.

```mermaid
flowchart LR
    jira[("Jira<br>Cloud · Data Center")]
    snap[".jired/<br>snapshot of the server"]
    files["PROJ-0142. Fix login flow.md<br>one file per issue, edited offline"]
    jira -- "fetch" --> snap
    snap -- "pull: merge into the files" --> files
    files -- "push: only what you changed" --> jira
```

## Why

<table>
<tr>
<td width="50%" valign="top">

**An issue is a file.** YAML frontmatter for the fields, Markdown for the
description, checklist, comments and worklogs. Edit it in anything, `grep` it,
script it — see [what a file looks like](#what-a-file-looks-like).

</td>
<td width="50%" valign="top">

**Offline is the default.** Reading, listing, editing, diffing and reporting
all run off the working copy, and nothing reaches Jira until you `push`.

</td>
</tr>
<tr>
<td valign="top">

**You see what will be sent.** `jired diff` is the change; `jired push
--dry-run` is the exact API calls. A push that the server moved under is
refused, not merged over — [exit code 5](#exit-codes).

</td>
<td valign="top">

**A 2xx is not taken on trust.** `push` reads each issue back and checks the
change is in it. What Jira accepted and quietly ignored is reported as failed,
and your edit stays in the file.

</td>
</tr>
<tr>
<td valign="top">

**Nothing is lost in translation.** Panels, macros and media that Markdown
cannot hold are kept as [read-only raw blocks](#lossy-regions-and-conflicts)
and go back byte-identical.

</td>
<td valign="top">

**Built for agents as much as people.** `--json` with a published schema on
every command, `--no-input`, stable exit codes, and a generated `CLAUDE.md` /
`AGENTS.md` — see [For agents](#for-agents).

</td>
</tr>
<tr>
<td valign="top">

**Cloud and Data Center, one interface.** ADF or wiki markup, account ids or
usernames, two REST APIs: the files and the commands are the same.

</td>
<td valign="top">

**More than issues.** [Sprints](#sprints), [versions](#versions),
[saved filters](#saved-filters), [sub-tasks](#sub-tasks), the project's
[permission scheme](#permission-scheme), attachments, time booking and
[reports](#commands), and forms and pickers in the terminal.

</td>
</tr>
</table>

<details>
<summary><strong>Contents</strong></summary>

- [Install](#install)
- [Quickstart](#quickstart)
- [For agents](#for-agents) — [Permissions](#permissions)
- [What a file looks like](#what-a-file-looks-like)
- [The file format](#the-file-format) — [Frontmatter](#frontmatter) ·
  [Sections](#sections) · [Lossy regions and conflicts](#lossy-regions-and-conflicts) ·
  [Colour](#colour) · [Times](#times)
- [Commands](#commands) — [History](#history) · [Watching](#watching) ·
  [The issue picker](#the-issue-picker) · [Sprints](#sprints) ·
  [Versions](#versions) · [Saved filters](#saved-filters) ·
  [Permission scheme](#permission-scheme) · [Roles](#roles) · [Screens](#screens) ·
  [Users and groups](#users-and-groups) ·
  [Sub-tasks](#sub-tasks) · [Grouping folders](#grouping-folders) ·
  [Templates](#templates) ·
  [The server's own API reference](#the-servers-own-api-reference) ·
  [Shell completions](#shell-completions)
- [Exit codes](#exit-codes)
- [When something goes wrong](#when-something-goes-wrong) — [TLS](#tls) ·
  [Proxies](#proxies) · [Headless machines and CI](#headless-machines-and-ci) ·
  [Cloud or Data Center](#cloud-or-data-center) · [The databases](#the-databases)
- [Configuration](#configuration)
- [Reporting a problem](#reporting-a-problem)
- [Repairing a workspace](#repairing-a-workspace)
- [Documentation](#documentation)
- [Development](#development)
- [License](#license)

</details>

## Install

With [Homebrew](https://brew.sh), on macOS or Linux, which also installs the
bash, zsh and fish completions:

```sh
brew install hxmn/tap/jired
```

Every [release](https://github.com/hxmn/jired/releases) carries a prebuilt
binary for Linux (x86_64 and arm64, glibc or a static musl build that runs on
any distribution), macOS (Intel and Apple silicon) and Windows: unpack it and put
`jired` on your `PATH`. Each archive has a `.sha256` beside it.

Or build it from source; there is no published crate:

```sh
cargo install --git https://github.com/hxmn/jired --locked --bin jired
```

Rust 1.100.1 or newer, the version `rust-toolchain.toml` pins. `--locked`
builds against the versions the tree was tested with; drop it and you are on your
own with a fresh resolver.

From a clone, `make install` does the same thing and then rewrites the bash and
zsh completions, so a new command or flag starts completing with the upgrade
rather than a step later. See [Shell completions](#shell-completions).

On Linux the default credential store is the OS keychain, which means a running
Secret Service provider — GNOME Keyring, KWallet, `keepassxc` with Secret Service
enabled. Headless machines and containers usually have none; set `JIRED_SECRET_KEY`
and jired encrypts the token into a file instead. See
[When something goes wrong](#when-something-goes-wrong) for the CI recipe.

## Quickstart

```sh
mkdir my-sprint && cd my-sprint

jired init               # asks for the URL, who you are, and which project

jired status            # what's dirty, behind, or conflicted
jired pull              # write issue files, say what changed and what is left
$EDITOR "PROJ-0142. Fix login flow.md"
jired create            # fill in a new issue on a form, or pass --summary
jired edit              # or search for it and change it in a form
jired diff              # confirm only the intended changes
jired push --dry-run    # exact API calls, nothing sent
jired push              # apply
```

Another project on the same Jira is one call from beside the first workspace:
`jired init --dir ../DELTA --project DELTA --no-input` makes the directory and
takes the server, the account and the stored token from the workspaces next to
it. With workspaces for more than one server there, it lists them and asks for
`--url`.

The commands that only ask about the instance — `projects`, `fields`, `roles`,
`groups`, `group show`, `user show|find`, `filters`, `filter show|run`,
`permission-schemes`, `permission-scheme show`, `issue-types`, `statuses`,
`priorities`, `resolutions`, `link-types` — run from that same directory, the
one holding a workspace per project, as well as from inside one. They take the
server and account of the workspaces there; with workspaces for two servers
they list both and exit 7, and a credential kept in a workspace's own
`session.db` (`creds.storage = local_db`) is not lent to another directory.
Writes still need a workspace.

From that directory, `jired status --all-workspaces` runs `status` in every
workspace under it, one after another, and so do `fetch`, `pull`, `doctor`
and `init-agents` with the same flag: one that fails does not stop the rest,
and `--json` gives one document holding each workspace's own. `push` takes
no such flag; push one workspace at a time, `jired push --dir DELTA`. Any
other workspace command run there without `--dir` is an error naming the
workspaces it could mean.

## For agents

`jired init` writes `CLAUDE.md` and `AGENTS.md` into the workspace documenting
the file format, the frontmatter schema, editability rules, and the exit-code
table. Every command takes `--json` and `--no-input`. In JSON mode both streams
are machine-readable: stdout carries one versioned result document, stderr
carries the structured error and nothing else. `--no-input` never prompts and
exits 7 naming any missing value.

`jired --agents-help` prints the same instructions and the help of every command
as one document, in any directory: what to give an agent that has no workspace
yet, or that needs every flag at once.

The directory that holds a workspace per project gets its own, much shorter
pair from `jired init-agents` run there: the workspaces in a table, how to
reach one with `--dir`, what runs there without one, and `--all-workspaces`,
with the same read-only permissions, so an agent started there neither asks
before every `jired status` nor goes looking in `state.db`.

```sh
jired pull --json --no-input || test $? -eq 5   # 5 means conflicts; the default strategy wrote nothing
jired schema pull                               # JSON Schema for that output
```

A full document is a complete record, which is the wrong size when you wanted
three values. Two flags cut it down, both opt-in so the default keeps the shape
its schema promises:

```sh
jired status --json --fields dirty,new_issues       # only these paths
jired push --json --fields summary,results.key,results.ok
jired push --json --json-compact                    # drop nulls and empty lists
```

`--fields` takes dotted paths, repeatable or comma-separated. A path walks
objects and *maps over* arrays, so `results.ok` keeps the `ok` of every result
rather than needing an index. `schema` always survives; a projected or compacted
document does not validate against its schema, which is the point of asking.

`jired push --json` leads with `summary` — `{"ok": 5, "failed": 0, "stale":
["PROJ-194"]}` — so the outcome is one read rather than a walk over every
operation of every issue.

### Permissions

`jired init` also writes an allow-list for the commands that only read: they send
nothing to Jira and write nothing into the working copy, so an agent running one
has nothing to ask about. Some of them refresh the read-only snapshot under
`.jired/`, which no file you edit depends on.

| Agent | File |
|---|---|
| Claude Code | `.claude/settings.json` — `permissions.allow` entries, merged in; anything else in the file is left alone |
| Codex | `.codex/rules/default.rules` — execpolicy `prefix_rule`s between `# BEGIN jired` and `# END jired`; Codex applies them once the project's `.codex/` layer is trusted |

Granted: `status` (and `st`), `diff`, `log`, `report`, `search`, `fetch`,
`whoami`, `projects`, `boards`, `sprints`, `releases`, `filters`, `filter show|run`,
`permission-schemes`, `permission-scheme show`, `roles`, `user show|find`, `groups`, `group show`, `list`, `show`, `fields`, `schema`,
`completion`, `version`,
`attachments list`, `config get|list|path`, `resolve --list`, `init-agents --print`, and
`pull`, `push`, `reset`, `clean` and `doctor` under `--dry-run`. Everything that
writes is left out on purpose.

Both systems match the start of the command line, so the flags go after the
subcommand — `jired status --json` is covered, `jired --json status` is not.
`jired init-agents` rewrites both files (`--no-docs` or `--no-permissions` for
one half only), and `jired doctor` refreshes them when they fall behind the
binary.

The generated block in `CLAUDE.md` and `AGENTS.md` opens with the version that
wrote it — `<!-- BEGIN jired v0.7.0 -->` — because a stale agent doc is worse
than none: it reads as authoritative, and it is what an agent plans against
before it runs anything. `jired status` names any file another version wrote in
`stale_agent_docs` and says so on the way past; `jired init-agents` or `jired
doctor` puts it right. Whatever you write outside the markers is kept.

Timestamps in JSON documents, in issue files and on the wire are UTC, so they
mean the same thing on every machine. Only the text jired prints to a terminal
follows the reader's timezone — see [Times](#times).

## What a file looks like

````markdown
---
key: PROJ-142
id: '10023'
type: Story
status: In Progress
summary: Fix login flow
labels:
- auth
- backend
assignee: '@[Ilya A](5b10a2ilya)'
story_points: 5
jired:
  base_updated: 2026-08-16T12:03:00Z
  content_hash: sha256:3eed44…
  lossy: true
---

# Fix login flow

## Description

Login fails when SSO is enabled. See [PROJ-99](…) for background.

<!--jired:raw:r0084fc-->
> ⚠️ **[jired: Jira panel (warning) — read-only]**
> Do not deploy before the cert rotation.
<!--/jired:raw:r0084fc-->

## Checklist

- [ ] `IN PROGRESS` Reproduce on staging
- [x] Confirm the SSO settings

## Children

- [ ] PROJ-143 Add integration test
- [x] PROJ-144 Update runbook

## Comments

### [c-10812] Jane D — 2026-08-15T10:32:00Z

Repro confirmed on staging.

## Attachments

- [login-trace.har](.PROJ-0142. Fix login flow/login-trace.har) (2.1 MiB)
````

The `PROJ-0142.` prefix is the issue's identity; the rest of the filename is
cosmetic and follows the summary. Issue numbers are zero-padded in filenames only,
so a listing sorts `PROJ-0009` before `PROJ-0010`; the key everywhere else — the
frontmatter, the CLI, the API — stays `PROJ-142`. `jired doctor` renames files that
were written before this convention. Blocks between `<!--jired:raw:…-->` markers are
Jira content Markdown cannot represent (panels, macros, media): leave them alone
and they push back byte-identical; edit one and `push` stops with exit code 6.

## The file format

`jired init` also writes these rules into `CLAUDE.md` and `AGENTS.md` for agents.
This is the same contract, for people.

### Frontmatter

Three classes of field, and jired treats them differently:

| Class | Fields | On edit |
|---|---|---|
| Editable | `type`, `status`, `priority`, `summary`, `labels`, `components`, `assignee`, `sprint`, `parent`, `epic`, `fix_versions`, `affects_versions`, `due_date`, `links`, `story_points`, `custom` | becomes an API call on the next `push` |
| Read-only | `reporter`, `created`, `updated`, `url`, `jired` | dropped with a warning on the next write |
| Identity | `key`, `id` | an error — jired would otherwise write one issue over another |

Anything else you add to the header is kept verbatim and never sent, so notes of
your own survive a pull. `summary` in the frontmatter wins over the `# ` heading
when the two disagree; the heading is written from it.

One exception to the first row: `epic` has no call behind it yet, so a change to
it is warned about rather than sent.

Links are single-entry maps, one per line, using the link type's own wording:

```yaml
links:
- blocks: PROJ-150
- relates to: PROJ-99
- web: https://wiki.example/display/PROJ/Release "Release notes"
```

The direction is the line: `- is blocked by: TSK-266` and `- blocks: TSK-266`
are the two ends of the same link type. Push turns an added line into
`POST /issueLink`, a removed one into `DELETE /issueLink/{id}`, and resolves
the wording against the instance's own link types — a direction this Jira does
not define is refused at plan time (exit 2, visible in `--dry-run`), naming the
ones it does. A `web:` line is a web link — a Confluence page, a CI run — with
its title in quotes when it has one; push creates and deletes it through the
issue's remote links.

`jired link` and `jired unlink` write and remove these lines for you:

```sh
jired link TSK-740 is blocked by TSK-739        # the words between the keys are the direction
jired link TSK-740 --web https://wiki.example/x --title "Release 1.0.0"
jired unlink TSK-740 TSK-739                    # every link between the two
jired link TSK-741 blocks TSK-742 --push        # and send it now
```

`jired push --verify` reads every pushed issue back and names each field the
server does not hold as the file asked — exit 10 if there is one — so a write
Jira accepted and quietly dropped is caught by the push that made it.

`due_date:` is Jira's own `duedate` — a date with no time, `2026-09-14`. It is a
system field, so it is named in the header rather than living under `custom:`.

`custom:` holds fields with no well-known name, keyed by their Jira id and written
in their simple form — a select list as `Platform`, a multi-select as a YAML list,
a user as `@[Name](id)`. Edit the value; push rebuilds the shape Jira wants
(`{"value": …}`, `{"name": …}`, `{"accountId": …}`) from what the server last sent
for that field. A value that could not be simplified is shown as raw JSON and sent
back unchanged — leave it alone unless you know the field. Deleting an entry clears
that field.

The values `type:`, `priority:` and `resolution:` take, the statuses a
`transition --to` names and the link directions are the instance's own, and
`jired issue-types`, `jired priorities`, `jired resolutions`, `jired statuses`
and `jired link-types` list them — `--for-project KEY` for what one project can
use:

```sh
jired issue-types --for-project PROJ          # what `create --type` accepts there
jired statuses --for-project PROJ             # and which type's workflow has each
jired priorities                              # highest first
```

`jired fields` says what those ids are called on this instance, and
`jired fields --custom` narrows it to the ones this Jira added. A key under
`custom:` is any field id the server knows, including a system one jired does not
model by name — but a field jired *does* model has its own header key, and putting
it under `custom:` as well is two names for one value.

### Sections

The order is fixed — `# <summary>`, `## Description`, `## Checklist`,
`## Children`, `## Comments`, `## Worklogs`, `## Attachments` — because both the
parser and the next reader locate content by heading. Sections you invent are kept
and re-rendered after the known ones.

A description, a comment or a worklog note can carry headings of its own — Jira's
`h2.` is a `## ` here — and they belong to that text, not to the file: under
`## Description`, and inside a comment or a worklog, only one of the section names
above ends it. So a `## Notes` you add there is part of the description and goes
to Jira with it; one you add after `## Attachments` stays yours. A heading in the
text that has one of those names is written with a closing `##`, as
`## Attachments ##`, which Markdown reads as the same heading; take the `##` off
and the text ends there.

**Comments.** An existing one is `### [c-10812] Jane D — 2026-08-15T10:32:00Z`;
edit the body under it to update it. To add one, append a section headed
`### [new]` — push creates it and rewrites the heading with the real id. A comment
heading anywhere but under `## Comments` is warned about and not pushed. Deleting
a section does nothing unless you pass `push --allow-comment-delete`; without it
the comment stays on the server.

**The two checkbox sections are different things.** `## Children` lists the
subtasks, which are issues of their own, as `- [ ] PROJ-143 Add integration test`;
ticking one transitions that subtask only when `children.done_transition` is set to
a status name, and otherwise push says so and moves on. Adding a line does **not**
create a subtask — use `jired create --parent PROJ-142`. The list follows the
subtasks themselves: pushing one you created, moved or renamed rewrites its
parent's file there and then, and one created or moved in Jira's UI reaches its
parent with the next `pull` — though Jira does not mark the parent as changed
for either.

`## Checklist` is the checklist plugin's list inside this issue: a status the
checkbox does not already say is written in backticks ahead of the title, `### `
lines group items, and an indented line under an item is its note. Tick a box,
add an item or write a note and `push` sends the list back in the plugin's own
syntax — a whole issue can be created and finished from the CLI. Only what the
section can show is writable: the four built-in statuses (`TO DO`,
`IN PROGRESS`, `DONE`, `SKIPPED`), a status the instance configured itself —
sent in the plugin's spelling, `- [IN QA] Title`, so it has to exist there —
groups, and notes. Item text that starts in brackets, `- [ ] [03.11 18:00] Check
the release`, is escaped as `\[03.11 18:00\]` on the way out, because the plugin
reads a bare leading `[…]` as a status name and drops one it does not have. If
jired's rendering of a checklist does not reproduce the text the server holds —
a mandatory item, a syntax this plugin version spells differently — the edit is
refused out loud rather than sent with the rest of the field dropped. The plugin's fields are found by name; `checklist.field` names
the writable one where they are called something jired does not recognise.
On Data Center the list goes to Smart Checklist's own issue property rather than
the field, so it does not matter whether an administrator put the field on the
issue type's edit screen. The plugin applies it on its own schedule — it can
take a minute — so `push` waits for the checklist to show, up to
`checklist.apply_wait` seconds (90 by default, a day at most; 0 does not wait). A write the
plugin has not taken up by then is reported as a failure with the edit left in
the file; if it lands later, the next `pull` takes it in without a conflict and
clears the failed operation. On Cloud it is the field.

### Lossy regions and conflicts

`lossy: true` in the `jired:` block means the file contains at least one
`<!--jired:raw:…-->` region: Jira content that Markdown cannot represent. Push
rebuilds those regions from the stored original, so leaving them alone is free.
Edit one and that issue fails with exit 6 and a list of the regions; `push
--allow-lossy` sends what the file says instead, as plain Markdown, replacing the
original markup. Other issues in the same push are unaffected.

A region can sit in a comment or a worklog note as well as in the description,
and the same rule covers it wherever it is. Indentation is not an edit: a region
written inside a list or a quote carries that container's indent on every line,
and push compares what is between the markers without it.

Text that is literal in the file reaches Jira as literal text. On Data Center a
`+`, `-`, `^`, `~`, `*`, `_`, `??` or `!` that wiki markup would pair into
underline, strikethrough, an image and the like is sent with a backslash, so
`a +b+ c` stays three words rather than becoming an underline; a hyphen in a word
and `--` are sent as written. A mark inside a word goes in Jira's braced form,
`a{*}b{*}c`, which is also how Jira's editor writes one and how it is read. Jira's own underline, superscript, subscript and
citation have no Markdown form and arrive as read-only regions. An embedded image
or an attachment link points into the issue's attachment folder, and goes back
as `!name!` or `[^name]`. `jired push -n --show-body` prints each description,
comment and worklog note as it will be sent.

`pull --strategy merge` writes git-style `<<<<<<< LOCAL` / `=======` /
`>>>>>>> REMOTE` markers into the file and exits 5. Fix them with `jired resolve`:

```sh
jired resolve --list             # which issues and which fields
jired resolve --ours             # keep the local value everywhere both changed
jired resolve --theirs           # take the server's (asks first)
$EDITOR "PROJ-0142. Fix login flow.md" && jired resolve --done
```

`--done` refuses any file that still contains markers, so `<<<<<<<` cannot reach
Jira. After a merging pull, `--ours` and `--theirs` settle the markers and the
recorded fields in the file itself, since the server's side is already base.

`links:` never conflicts: links merge as a set, so a link the server gained and a
different one you added both end up in the file. A push that links two issues
re-reads the other end straight away, which is what lets `A blocks B` and
`B blocks C` go out in one `jired push A B`.

### Colour

Output is coloured when it goes to a terminal and plain when it goes to a pipe or
a file, decided for stdout and stderr separately — so `jired status > out.txt`
gets clean text while the warnings on stderr stay readable.

Issue keys are cyan, headings bold, meta and hints dim; what was there is red and
what replaced it is green, the same reading in `log`, `diff`, `pull` and `doctor`.
Statuses follow Jira's own categories rather than their names — `To Do` dim,
`In Progress` yellow, `Done` green — so an instance that renamed its workflow to
`Ready for QA` still reads correctly, and a category jired does not recognise is
left uncoloured rather than guessed at.

```sh
jired log --no-color        # plain, the spelling every other tool uses
jired log --color never     # the same thing
jired log --color always    # colour even into a pipe, e.g. for `less -R`
NO_COLOR=1 jired log        # off for good, from a shell profile
```

`--no-color` and `--color` conflict: naming both is a usage error rather than a
precedence rule to remember. An explicit `--color always` outranks `NO_COLOR`.

### Times

What jired prints is your own clock:

```
$ jired log
PROJ-142  2026-08-16 14:03:00  Ilya A
    priority         Medium → High
```

That is the reader's timezone, taken from the machine (`TZ` and the system zone),
with no zone marker — the offset is one you already know, and UTC on a screen is
only a subtraction to do. `log`, `status`, `report time` and every message jired writes to the
terminal follow it, and so do the times the `logwork` form shows and prefills.
`report time` counts whole days in that zone too, so an evening's work is on
the day it was done.

What jired *keeps* stays UTC, because a record has to mean the same thing on
every machine that reads it: `--json` documents, the timestamps in issue files
and frontmatter, `.jired/state.db`, and everything sent to Jira.

Where the two meet — a worklog's start time, which the form shows you and then
writes into the file — the offset is spelled out, so it reads as the clock you
were looking at and still names one instant:

```sh
jired logwork PROJ-142 "2h" --started "2026-08-21 09:00"    # your timezone
jired logwork PROJ-142 "2h" --started "2026-08-21T09:00:00Z" # exactly that
```

A time that names its zone is kept in the words you wrote it in. One that does
not is read in yours — which is what you will type, having just been shown a time
without one. Scripts should name the zone.

## Commands

The loop is `fetch`, `pull`, `diff`, `push`; `status` says where you are. Every
command that names an issue takes either its key or the path to its file, so
`jired comment "PROJ-0142. Fix login flow.md" -m "on it"` works — you can tab-complete
the filename you were just editing instead of retyping the key.

| Command | What it does |
|---|---|
| `fetch [ISSUES…]` | update the local snapshot from the server without touching files; `--jql/--sprint/--board/--updated-since` widen the scope, `--full` ignores the incremental watermark, `--slim` skips changelogs to keep `state.db` small |
| `pull [ISSUES…]` | fetch and merge into the files, naming each issue it wrote by key and summary with what changed in it; a pull of the whole project also writes [`permission-scheme.toml`](#permission-scheme); `-n/--dry-run` shows what would be written |
| `push [ISSUES…]` | send staged changes, and the [permission scheme](#permission-scheme)'s grants when no issue is named or the file is; shows the plan and asks first when interactive (`-y` skips), `-n/--dry-run` (alias `--preview`) prints the exact API calls, `--show-body` the description, comment and worklog text as it will be sent, `--refresh-stale` re-fetches and retries the issues the server moved on from, `--verify` reads every pushed issue back and names any field the server does not hold as the file asked (exit 10), `--no-notify` sends field edits with `notifyUsers=false` so Jira mails nobody about them (needs Administer Projects or Administer Jira; `push.notify = false` makes it the default) |
| `diff [ISSUES…]` | `--against base` (default: what `push` would send) or `--against remote` (what `pull` would bring in); `--stat`, `--exit-code` |
| `status` | dirty, behind, staged, conflicted; `--all` also lists unchanged issues |
| `edit [ISSUE]` | change an issue on a form; without an issue, pick one from the list — see [The issue picker](#the-issue-picker) |
| `comment [ISSUE] [-m TEXT]` | stage a comment; without an issue, pick one from the list; without `-m` it opens `$VISUAL`/`$EDITOR`, or reads stdin when piped |
| `create --summary S` | write a `NEW-<hex>. Summary.md`; push creates the issue and renames the file to the real key. `--assignee`, `--sprint`, `--labels`, `--priority`, `--component`, `--epic` and `--set field=value` fill it in; `--template NAME\|PATH` starts from a skeleton, `--like ISSUE` copies another issue's type, priority, labels, assignee, components and custom fields, `--parent KEY` makes a sub-task, `-d` gives the description; `--push` creates it at once |
| `transition ISSUES… --to STATUS` | stage a workflow change across several issues, each validated against its own workflow; `--list` shows what one issue can do, `--field k=v` fills a transition screen |
| `assign ISSUES… --me\|--user Q\|--none` | stage an assignee change across several issues; `--user` searches only the people who can be assigned the first one, not the whole directory |
| `label add\|remove\|set LABEL ISSUES…` | stage a label change across issues; `add`/`remove` keep the other labels, `set` replaces them |
| `link ISSUES DIRECTION OTHERS` / `link ISSUES --web URL [--title T]` | stage a `links:` line — `jired link TSK-740 is blocked by TSK-739`; `unlink ISSUES [DIRECTION] OTHERS` and `unlink ISSUES --web URL` take one out |
| `parent ISSUES… --to ISSUE` | move sub-tasks under a different parent — see [Sub-tasks](#sub-tasks) |
| `set --field F --value V ISSUES…` | stage any editable field across issues, including `customfield_*` ids |
| `attach ISSUE FILE…` | stage an upload into the issue's attachment folder; `--push` uploads at once |
| `attachments pull [ISSUES…] [--name FILE] [--all]` / `list` / `prune` | download attachment content — every missing file of an issue, or one by name — show what each issue has and what is here, or free downloaded content; see [Attachments](#attachments) |
| `logwork [ISSUE] [TIME]` | book time — `jired logwork PROJ-142 "2h 30m"`; with either missing it opens a form, `--push` sends it straight away |
| `report time` | who booked how much time, a row per person and a column per day, off the files already on disk; `--days N` (default 7) or `--since DATE --until DATE`, and `--show-issues`, which the screen can change while it is open. People are grouped by account, so a renamed one is one row. `--rollup parent` folds sub-tasks into their parent, `--columns people` turns it into issues against people, and `--format md` prints a Markdown table with a total row: `jired report time --since 2026-10-19 --until 2026-10-23 --rollup parent --columns people --format md`. `--names short` (`Ilya A`), `--hours decimal` (`40.5`), `--sort key`, `--links` and `--total-label` match a page's own style, and the `report.*` settings make that the workspace's default |
| `log [ISSUE]` | what happened, newest first — every issue in the workspace, or just one; field changes, comments and worklogs on one timeline, a short change as `from → to` and an edited description as a diff; `--limit` takes a count (`20`, the default) or a span back from now (`1d`, `2w`, `36h`, `90m`), `--links` makes the keys clickable, `--refresh` asks the server; `--field Sprint` is one field's history instead, a flat row per change with its date and author |
| `report issues --by F[,F]` | how many issues by one field, or a matrix of two — `--by sprint,type` is issues per sprint and type, with totals; off the files by default, from the server with `--jql Q`; `--format md` prints a table to paste into a page |
| `search "project = PROJ AND …"` | run JQL and print the matches (`--jql` is the same thing spelled as a flag); every row carries type, parent, sprint, versions and labels, `--columns key,type,parent,sprint` prints them like `list --columns`, `--keys` prints keys alone, `--count` only how many match, `--limit` pages up to 1000 |
| `list [--summary-contains T] [--label L] [--status S…] [--not-status S…] [--category new\|indeterminate\|done] [--sprint S] [--assignee U] [--issue-type T]` | the same question asked of the working copy, offline; `--status` repeats to mean "any of", `--category` is Jira's own three-way reading of any workflow ("not finished yet" is `--not-status Done` on one instance and three flags on the next), `--issue-type` matches the whole name and not a substring; prints key, status and summary, or the fields `--columns key,type,assignee` names, or keys alone with `--keys`, for piping |
| `show ISSUE… [--raw\|--path\|--section S,…]` | everything the workspace knows about an issue, several at once; `--raw` is the server's own payload, unset fields included; `--path` prints just the file, whose number is zero-padded (`TSK-0710. …`); `--section description,comments` prints only those parts, as the file has them |
| `fields [TEXT] [--custom]` | what this instance calls its fields, so `customfield_10015` has a name |
| `issue-types` / `statuses` / `priorities` / `resolutions` / `link-types` | what this instance lets `type:`, `status:`, `priority:`, `resolution:` and `links:` hold, asked of the server; `--for-project KEY` narrows `issue-types` to what the project can create and `statuses` to what its workflows use, with which issue type uses each; `issue-types --subtask\|--standard`; a `TEXT` narrows `issue-types`, `statuses` and `link-types` by name or id |
| `users [TEXT]` | the people this workspace knows, one per account id under their newest name, with the `@[Name](id)` mention to paste |
| `resolve` | list and clear recorded conflicts — see above |
| `reset [ISSUES…]` | drop local changes and put the files back to the last sync; lists what would go and asks first, `-n/--dry-run` just lists, `--include-new` also deletes locally created issues |
| `clean` | remove files whose issues left the workspace scope; `--dry-run`, `--force` for ones with unpushed edits |
| `open [ISSUE]` | open it in a browser, or `--print` the URL; without an issue, pick one from the list |
| `watch [--all]` | which issues you are a watcher of, as a screen of tick boxes over the recently changed ones — `a` ticks the lot, `⏎` sends; `--all` watches every issue in the workspace without a screen, `--limit` takes a count or a span the way `log` does — see [Watching](#watching) |
| `whoami` | which account, which server, and where the credential is kept; `--refresh` asks the server, and says whether the account administers Jira |
| `fetch-spec [-o DIR]` | write the server's own description of its REST API into a directory, one file per module, named for the server and its version — see [The server's own API reference](#the-servers-own-api-reference) |
| `projects` / `boards [--for-project KEY]` / `sprints [--board B] [--all]` | what you can address; `--board` takes a name or an id, and is needed only when the project's boards would answer differently; `boards` says which project each board is filed under |
| `sprint create [NAME]` / `sprint start\|edit\|close SPRINT` / `sprint add ISSUES… --sprint S` / `sprint remove ISSUES…` | make a sprint, run it, and move issues in and out of one; `close --move-incomplete-to S` carries the unfinished ones over — see [Sprints](#sprints) |
| `releases [--all]` / `release create NAME` / `release edit\|ship\|archive VERSION` | the project's versions — what `fix_versions:` names: list, make, rename, release and archive them; `ship --move-unfixed-to V` moves the unfinished issues on first — see [Versions](#versions) |
| `filters` / `filter show\|run FILTER` / `filter create NAME --jql JQL` / `filter edit\|share\|delete FILTER` | saved filters: list, read and run them, and save, change, share and delete them, with the JQL checked on the server first — see [Saved filters](#saved-filters) |
| `permission-schemes` / `permission-scheme show [SCHEME]` / `permission-scheme create NAME [--copy-of SCHEME]` / `permission-scheme edit\|assign\|delete SCHEME` | the instance's permission schemes as objects: list them, read one, make one empty or as a copy, rename it, give it to a project, delete it — see [Permission scheme](#permission-scheme) |
| `roles` / `role create NAME` / `role edit\|delete ROLE` | the instance's project roles: list, make, rename and delete them; who holds each in this project is `admin/roles.toml` — see [Roles](#roles) |
| `user show\|find` / `user create` / `user edit\|deactivate\|activate\|remove USER` | people in the server's directory: look one up, search, and make, change, deactivate and remove accounts — see [Users and groups](#users-and-groups) |
| `groups [TEXT]` / `group show GROUP` / `group create NAME` / `group delete GROUP` / `group add\|remove GROUP USERS…` | the server's groups: list them, see who is in one, make and delete them, and add and take out members — see [Users and groups](#users-and-groups) |
| `doctor` | check the workspace over and repair it — see below |
| `config get\|set\|add\|remove\|unset\|list\|path\|edit` | read and write settings; `add`/`remove` edit one value of a list setting |
| `completion <shell>` | print a completion script |
| `init-agents` | rewrite `CLAUDE.md`, `AGENTS.md` and the read-only command permissions |
| `schema [NAME]` | the JSON Schema for a command's `--json` output |
| `version [--changelog [--since V]\|--full-changelog]` | which binary this is, and what changed in it, since version `V` with `--since`, or in every version |

A 2xx from Jira is not evidence that Jira did anything: some payloads it accepts
and quietly ignores. So `push` re-reads each issue and checks the change is in it
before rewriting the file from the server. An op the server did not act on is
`failed`, carrying the request that was sent; the issue is `ok: false`, the push
exits 10, and your edit is still in the file — nothing is overwritten on the
strength of a success that was not one.

### History

`jired log` is what happened and who did it, newest first, over one issue or the
whole workspace. `--limit` is either a count of entries or a span back from now,
so "since yesterday" is a question you can ask directly:

```
$ jired log --limit 1w
08-16 11:05–14:03        PROJ-142  Fix login flow  (Ilya A)
  priority: Medium → High
  +labels: auth backend
  description: +1 -1
    │ @@ -2,4 +2,4 @@
    │
    │  1. Log in
    │ -2. Log out
    │ +2. Wait five minutes
    │  3. Log in again
  +worklog: 1h

08-14 11:00–08-15 13:30  PROJ-142  Fix login flow  (Jane D)
  +worklog: 2h 30m — Chased the redirect loop.
  +comment: Repro confirmed on staging.
  status: To Do → In Progress
  -Sprint: Sprint 11
```

Each block heads with when, which issue, what that issue is, and who; the key is
bold, and a blank line separates one block from the next, so a block of six rows
is as easy to pick out as a block of one. Quoted text — a diff, a comment — sits
under a `│` gutter, which is what keeps a blank paragraph inside a description
from reading as the start of the next block. The time says only what you do not
already know: the clock alone for the last day, the date once it is older than
that, the year only when it is not this one.

Neighbouring events by the same person on the same issue share that heading. Jira
records a transition, the comment explaining it and the time booked against it as
three separate things, and three identical headings make one afternoon's work
look like three afternoons'. A block that did *not* all happen at once is headed
with the span it covered rather than with the newest of its times — `11:05–14:03`
inside a day, both dates spelled out beyond one. Only neighbours join: an event
never moves away from where its timestamp put it, so somebody else's edit in the
middle of a run ends the block and starts another.

Under it, one row per thing that changed. A field that gained a value it did not
have is `+`, one that lost the value it had is `-`, and one that swapped reads
`old → new`. A field carrying prose is diffed instead — Jira's changelog hands
back the whole old and new text of a description, and a page of it does not fit
on a row; jired decides by the values, not the field name, so an instance's own
"Acceptance Criteria" is diffed too. The diff is of the server's own text rather
than jired's markdown rendering of it, and one field is capped at 30 lines.

Jira's changelog records field changes and nothing else, but a comment posted and
time booked are as much of an issue's history, so they are merged into the same
timeline — read out of the snapshot `fetch` already stores, with no extra
requests. A worklog is dated by when it was *booked*, which is when it happened;
`report time` is the command that reads a worklog by when the work started.

`--links` makes each key a link to the issue in a browser: the key itself becomes
clickable and the rows stay the width they were, or — piped to a file, where an
escape sequence is no use — the URL is printed at the end of the row.

`--json` is the record rather than the rendering: every entry says its `kind`
(`change`, `comment` or `worklog`), a change carries both texts of every field it
touched, whole and undiffed, and a comment or a worklog carries its `text`.

### Watching

Jira lets you watch one issue at a time, from that issue's own page. The question
worth asking is about a list — am I watching the things that moved this week? —
so `jired watch` is a list:

```
Watching  1 of 12 ticked                                              PROJ
 +2 to watch  -0 to stop watching
 [x] PROJ-142  Fix login flow                                           2h
 [ ] PROJ-150  Rotate the signing key                                   1d
 [x] PROJ-151  Sweep the audit log                                      3d
        space tick  ·  a all  ·  ⏎ send  ·  esc cancel
```

The boxes start from what the *server* says, asked as one
`watcher = currentUser()` search when the screen opens: somebody else can add you
as a watcher, and a screen about watching that shows a week-old answer is worse
than no screen. When that search cannot be run, the last fetch stands in and
jired says so.

Nothing is sent while the screen is open. Ticking builds a plan — the line under
the title says what `⏎` would send — and `esc` throws it away, which is what
makes `a`, tick everything, safe to offer as one key.

`jired watch --all` is that plan with every box ticked, for a script or a
terminal with no screen to draw on. The scope is the workspace: the issues
`fetch` has brought in, which for a workspace made by `jired init` is the
project. An issue you already watch is not sent again, so running it twice costs
one search and no writes.

### The issue picker

`jired edit`, `jired comment` and `jired open` with no issue named ask which one,
on a table you narrow by typing:

```
 Comment on which issue?                                                       12 of 37
 / sso
 Key        Summary                     Status        Pri     Assignee       Updated↓
 PROJ-100   SSO rollout                 To Do         Highest —              2d
 PROJ-142   Fix login flow              In Progress   High    Ilya A         5d
```

Typing filters on the key and the summary as a subsequence, so `pl142` finds
`PLAT-142` and `sso ro` finds the SSO rollout epic. The other columns are data
rather than filter fodder — typing `aug` finds an issue that says "August", not
every issue touched last month.

| Key | What it does |
|---|---|
| `^s` | sort by the next column, pointing the way that column is usually read |
| `^r` | reverse the direction |
| `^f` | narrow to one status, or to a whole status category |
| `⏎` / `esc` | take the selected issue, or none |

The columns are key, summary, status, priority, assignee, reporter, and the ages
of `updated`, `created` and `viewed`; the ones that do not fit are dropped from
the right, keeping the key, the summary and whichever column is sorted. `viewed`
is when *this machine* last went to the issue — the server does not know it, so
it starts empty and is lost with `state.db`. Rows with nothing in the column
being sorted go last in either direction.

`edit` and `comment` list only issues with a file, because that is where they
stage the change; `open` lists everything the workspace has a snapshot of, since
a browser URL needs no file.

Sort and filter are settings, so they survive the screen closing:

```sh
jired config set ui.issues.sort priority:asc          # ^s and ^r write this
jired config set ui.issues.filter category:done       # ^f writes this
jired config set ui.issues.filter status:"In Review"
```

The picker writes them into the workspace config, not the global one — the list
was rearranged here. `category:` takes Jira's own three buckets (`new`,
`indeterminate`, `done`), which is what survives a workflow whose statuses are
named something local.

### Sprints

`jired sprints` lists what a board has, `jired sprint create` adds one,
`start`/`edit`/`close` run it, and `jired sprint add`/`remove` move issues in and
out.

```sh
jired sprints                                  # the board's sprints, open ones only
jired sprints --board "Platform Board" --all   # by name, closed ones too

jired sprint create                            # fill in a form
jired sprint create "Sprint 44" --start 2026-09-01 --end 2026-09-15
jired sprint create "Sprint 44" --dry-run      # the exact API call, nothing sent

jired sprint edit "Sprint 44" --goal "Ship SSO."          # a goal after the fact
jired sprint start "Sprint 44"                            # future → active
jired sprint start 44 --start 2026-09-01 --end 2026-09-15 # dates and go, in one
jired sprint close "Sprint 43" --move-incomplete-to "Sprint 44"   # carry the rest over

jired sprint add PROJ-142 PROJ-150 --sprint "Sprint 44"   # stage the move
jired sprint add PROJ-142 --sprint 44 --push              # and send it
jired sprint remove PROJ-142                              # back to the backlog

jired sprint create "Sprint 44" --issues PROJ-142,PROJ-150 --push   # both, in one
```

`sprints` and `sprint create` take `--board` as either a name or an id, and
neither needs it when the project has one board. Nor does `sprints` when the
project's boards share one sprint pool and every one of them answers the same —
a common arrangement, and one where the flag would have made no difference; it is
asked for only when the boards genuinely differ, and the error then lists them.
`jired boards` reports which project each board belongs to, asking the board
itself on Data Center, where the listing does not say. A sprint has no file to
stage it in, so `sprint create` is the one write that goes straight to the server
instead of waiting for `push` — which is why it has a `--dry-run` of its own.
Jira takes both dates or neither, and the new sprint is always `future` until
someone starts it.

The form fills in the name the board is due — a board whose last sprint is
`Sprint 42` is offered `Sprint 43`, renumbered if you change the board and left
alone once you type over it — and offers the dates a sprint usually runs
between: next Monday, and one to four weeks after whatever the start says.
Without a terminal, `--board` and a name are all it needs; without either, it
exits 7 naming what is missing.

`sprint start`, `sprint edit` and `sprint close` are the rest of a sprint's life,
and have no file to stage into either, so they send immediately and take the same
`-n`. They are one endpoint underneath, and it *merges*: only the flags you give
are sent, and what is not sent is what the sprint keeps. `edit` is how a goal gets
set after the sprint exists — `create --goal` only sets one at creation — and
`--goal ''` takes it back off. `--name` renames, and since issue files spell a
sprint by name, jired then reminds you to `pull`.

The two things Jira refuses with a 400 that names nothing are refused here first,
with the reason: a sprint has no dates to run between (pass `--start`/`--end` and
it sets them and starts it in one call), and the board already has a sprint
running (named, with the command to close it).

`sprint close` is the half that strands issues. Closing a sprint leaves everything
unfinished pointing at a closed sprint, so this always names them, and
`--move-incomplete-to` carries them into the next sprint first — moved and pushed
before the close, because an issue cannot be got out of a sprint that is already
closed. "Unfinished" is Jira's own status *category* rather than a status name, so
it means the same thing on a workflow that says `Done` and one that says `Готово`.

`sprint add` and `sprint remove` are the scriptable single-field commands for an
issue's sprint, alongside `transition`, `assign` and `comment`: they write the
frontmatter and stage it, so the change shows up in `status` and `diff` and goes
out with the next `push` — or immediately with `--push`. `--sprint` takes a name
or an id — or the number that ends a name, `17` for `TSK Sprint 17`, when that
cannot also be another sprint's id (then it is an error naming both, and
`id:17` or the full name says which) — matched against the sprints this
workspace has fetched, and a name no board knows is an
error rather than a push that quietly skips it. `create --sprint` resolves it the
same way. An issue already in the sprint is left alone and said so, rather than
staged as a change that does nothing. Without `--push` the `--json` document
says `"staged": true` and gives the push to run under `next`. `--dry-run`, on
this and every other staging command, shows the push and leaves the files as
they were.

A sub-task is the one issue none of this reaches: it is not a board item, and
takes its sprint from whatever its parent is in. `push` refuses a `sprint:` on
one — exit 2, naming the parent to move instead — rather than making a board
call Jira answers 204 to and ignores. It shows in `push --dry-run`, and it
leaves your edit where you wrote it. Moving the sub-task itself is
[below](#sub-tasks).

The frontmatter is still the interface, and `sprint:` is a history — an issue
that rolls over stays in the sprint it came from — so a move appends to the list
and only its last entry is where the issue is now. `sprint remove` empties it,
which is what the backlog looks like in a file. See
[Grouping folders](#grouping-folders) for the `sprints/` view of where
everything is.

### Versions

`fix_versions:` and `affects_versions:` name a project's versions, and `jired
release` makes and manages them — so the version a sprint ships as can be set up
in the same script as the sprint and its tasks. (`release`, because `jired
version` already says which binary you have.)

```sh
jired releases                                 # unreleased versions
jired releases --all                           # released and archived too

jired release create 0.5.0 --start 2026-10-15 --release-date 2026-10-29
jired release create 0.5.0 --issues TSK-487,TSK-556 --push   # and put issues in it
jired release create 0.5.0 --dry-run           # the exact API call, nothing sent

jired release edit 0.5.0 --release-date 2026-10-30
jired release ship 0.5.0 --move-unfixed-to 0.6.0   # move the rest on, then release
jired release archive 0.3.0
```

Like a sprint, a version has no file to stage it in, so these go straight to the
server and take `-n/--dry-run`. A version is named by its name or its id, and a
name the project does not have is exit 2 listing the ones it does. Dates are
plain days, which is all Jira keeps of a version's. `ship` names the issues in
the version that are not done, by status category as `sprint close` does, and
`--move-unfixed-to` moves them to the next version — pushed before the release,
and the release left undone if the move fails.

Every listing and every write lands in the local cache, and that is what `push`
checks version names against: a version you just created can go in
`fix_versions:` straight away, and one that does not exist is refused at plan
time — exit 2, in `--dry-run`, before anything is sent — rather than as a 400
halfway through a push.

Backfilling a version across a few hundred closed issues is a few hundred
e-mails to their watchers, assignees and reporters, unless the edits go out
quietly:

```sh
jired set --field fix_versions --value 0.4.0 TSK-101,TSK-102 --push --no-notify
jired push --no-notify --dry-run      # each PUT /issue ends in ?notifyUsers=false
```

`--no-notify` works on `push` and on every command that pushes, and
`push.notify = false` makes it the workspace's default. Jira only honours it from
an account with Administer Projects in the issue's project, or Administer Jira.
jired checks that before sending, and an issue it would not honour fails with
nothing sent (exit 3); the push does not send it with notifications instead. It
covers field and description edits only, because only `PUT /issue` takes the
parameter. Creating, assigning, transitioning, comments, worklogs, links,
attachments and sprint moves still notify.

### Saved filters

`jired search` runs a JQL; `jired filter` saves one, so the query behind a board
or a release report can be made and kept from a script.

```sh
jired filters                                  # yours and the ones you starred
jired filter show "TSK 1.0.0"                  # JQL, owner, sharing, link

jired filter create "TSK 1.0.0 без регулярных" \
  --jql 'project = TSK AND fixVersion = "1.0.0"
         AND (labels IS EMPTY OR labels != regular)
         AND summary !~ "RELEASE" ORDER BY status, key' \
  --share project:TSK -n                       # the exact calls, nothing sent

jired filter run "TSK 1.0.0 без регулярных"    # the same output as jired search
jired filter edit 10400 --jql '…'              # only what you pass is changed
jired filter share 10400 --add group:qa --remove project:TSK
jired filter delete 10400 --yes
```

The JQL is run on the server before it is saved, so a query Jira cannot parse
is exit 2 with Jira's own complaint and nothing written — Jira itself would
have saved it. A filter has no file, so like `release` these go straight to the
server and every write takes `-n/--dry-run`. `FILTER` is an id or a name; a
name two filters share is exit 2 listing their ids, and `id:10400` means the id
alone. Shares are `project:KEY`, `group:NAME`, `user:NAME`, `authenticated` or
`global`, spelled as `filter show` prints them.

A new filter is starred unless you pass `--no-favourite`, as Jira's own "Save
as" does. On Data Center that matters: the server has no filter search, so
`filters` and a name only see your favourites, and an unstarred filter is
reached by its id.

### Permission scheme

Who may do what in a project lives in its permission scheme. A pull of the
whole project writes it beside the issues as `permission-scheme.toml`, one
list of holders per permission:

```toml
[scheme]
id = "10000"
name = "Default software scheme"
description = "The scheme new software projects are given."

[permissions]
# Assignable User
ASSIGNABLE_USER = [
    "projectRole:Developers",
    "user:jane",  # Jane D
]

# Edit Issues
EDIT_ISSUES = [
    "group:dc-ops",
    "reporter",
]

# Manage Sprints
MANAGE_SPRINTS_PERMISSION = []
```

Add a holder to grant a permission, remove one to revoke it. `KEY = []` leaves
a permission to nobody. Deleting a permission's line is refused, not read as
revoking it from everyone. Every project permission the server defines is
listed, held or not, so the one you want is already there to add to.

| Holder | Means |
|---|---|
| `anyone`, `reporter`, `assignee`, `projectLead` | as Jira says; `anyone` includes people who are not logged in |
| `applicationRole`, `applicationRole:KEY` | anyone with any application, or with that one |
| `group:NAME` | a group |
| `projectRole:NAME` | a role in this project, by name |
| `user:USERNAME` | one person: the username on Data Center, the account id on Cloud; `user:@[Jane D](jane)` as `jired users` prints it works too |
| `userCustomField:ID`, `groupCustomField:ID` | whoever a user or group field of the issue names |

A holder type jired does not know is kept as the server wrote it, so it
survives a round trip. The comments are jired's and are written fresh each
time: yours are not kept.

```sh
jired status                                     # + EDIT_ISSUES  projectRole:Users
jired push permission-scheme.toml --dry-run      # the exact calls
jired push permission-scheme.toml                # the scheme alone
jired push                                       # the issues, then the scheme
```

Before anything is sent, every added grant is checked against the server: the
permission exists, the role, group or user does. A problem is exit 2 with
nothing sent. Grants go out before revokes, so swapping one administrator for
another never leaves a moment with none. Afterwards the scheme is read back,
and a grant the server answered but did not keep is exit 10. If one call
fails, the rest are skipped and stay in the file; the next push sends only
those.

If someone changed the scheme on the server since your last pull, the push is
refused as stale (exit 5). `jired pull` brings their change in beside yours.
Grants merge as a set, so the file never conflicts. `jired push --force` sends
your changes on top of theirs, which for a set comes to the same thing. To
throw your edits away, delete the file and pull.

Only the whole-project `jired push` and `jired push permission-scheme.toml`
send the scheme. `--push` on `create`, `edit`, `comment` and the rest never
does. Reading a scheme needs project or Jira administration, and changing one
needs Jira administration. An account without them pulls as before, without
the file. A scheme is often shared: every project that uses it changes with
it. `jired config set permissions.sync false` keeps the file out of a
workspace.

The schemes themselves — which one a project uses, what each is called — are
commands, which go straight to the server:

```sh
jired permission-schemes                          # * marks the one this project uses
jired permission-scheme show Support              # its grants, spelled as the file spells them
jired permission-scheme create QA --copy-of Support -n
jired permission-scheme edit QA --name Quality    # never touches the grants
jired permission-scheme assign Quality            # asks first
jired permission-scheme delete Support
```

A SCHEME is a name, in any case, or an id. `assign` changes who may do what in
the project the moment it is sent, so it asks first (`--yes` off a terminal);
in this workspace's project it then rewrites `permission-scheme.toml` for the
new scheme, and refuses while the file holds edits for the old one that would
be lost. `--project KEY` assigns another project's scheme and leaves the file
alone. `edit` sends only the name and description: a scheme update that
carries grants replaces all of them, so jired never sends any, and checks
afterwards that they are as they were. A copy is checked to hold the same
grants as its source. `delete` refuses the scheme this workspace's project
uses; one another project uses, the server refuses in its own words. Every
write takes `-n` and reads the scheme back, and a change the server answered
but did not keep is exit 10. All of these need Jira administration.

### Roles

A project role — *Administrators*, *Developers* — is defined once for the whole
instance, and each project says who holds it. jired keeps the two apart.

The roles themselves are commands, which go straight to the server:

```sh
jired roles                                  # id, name, what it is for
jired role create QA --description "Testers"
jired role edit QA --name "Quality"          # only what differs is sent
jired role delete Quality --swap Developers  # asks first; schemes now name Developers
```

A ROLE is a role's name, in any case, or its id. Every write takes
`-n/--dry-run` and reads the roles back afterwards; a change the server
answered but did not keep is exit 10.

Who holds each role *in this project* is a file, `admin/roles.toml`, pulled and
pushed like `permission-scheme.toml`. It is off until asked for, since reading
it takes a request per role:

```sh
jired config add admin.sync roles
jired pull                                   # writes admin/roles.toml
```

```toml
[roles]
Administrators = [
    "group:jira-administrators",
    "user:ilya",  # Ilya A
]

Developers = [
    "group:dc-ops",
    "user:jane",  # Jane D
]

Users = []
```

A member is `user:USERNAME` — the account id on Cloud, or `user:@[Jane D](jane)`
as `jired users` prints it — or `group:NAME`: the spellings the permission
scheme uses, so a line can be copied from one file to the other. Add a member
to give them the role, remove one to take it away, and `ROLE = []` leaves it to
nobody. Deleting a role's line is refused, not read as taking it from everyone;
and a role the file names that the project does not have is refused too — the
file does not create roles, `jired role create` does.

```sh
jired status                                 # + Users  group:qa
jired push admin/roles.toml --dry-run        # the exact calls
jired push admin/roles.toml                  # the roles alone
jired push                                   # the issues, the scheme, the roles
```

Everything else is as for the permission scheme: each new member is looked up
before anything is sent; members are added before any are taken away; the roles
are read back afterwards; members merge as a set, so the file never conflicts,
and a push over the server's own change is stale (exit 5) until a pull merges
it in or `--force` sends yours on top. Only the whole-project `jired push` and
`jired push admin/roles.toml` send it, never another command's `--push`.

Changing who holds a role needs *Administer Projects*; making, renaming and
deleting roles needs Jira administration. An account that may not read the
roles pulls as before, without the file.

### Screens

With `jired config add admin.sync screens`, a pull of the whole project writes
the project's screens under `admin/screens/`:

```
admin/screens/
├── scheme.toml                           which screen each issue type uses — read-only
├── 10100 DC Default Issue Screen.toml    one file per screen the project uses
└── 10101 DC Bug Create Screen.toml
```

```toml
[screen]
id = "10100"
name = "DC Default Issue Screen"

[[tab]]
id = "10200"
name = "Field Tab"
fields = [
    "summary",  # Summary
    "description",  # Description
    "customfield_10100",  # Story Points
]

[[tab]]
id = "10201"
name = "Details"
fields = []
```

Move a line to move a field, delete one to take it off the screen, add a field
id (`jired fields` lists them) to put it on. Move a `[[tab]]` block to move the
tab, change its `name` to rename it, delete it to delete the tab, and add one
with a name and no id to make a new tab.

```sh
jired status                                 # the calls each edited screen needs
jired push --dry-run                         # the exact calls
jired push "admin/screens/10100 DC Default Issue Screen.toml"   # that screen alone
```

A push sends the fewest calls that turn the screen on the server into the file
— a field moved down five places is one call — in an order every call is legal
in, and reads the screen back: an order the server did not keep is exit 10. A
field that is not one the screen can take, a field listed twice, or a renamed
screen is refused with nothing sent. A screen changed on the server since the
pull is stale (exit 5); a screen cannot be merged line by line, so `jired pull`
leaves one both sides changed alone until `--strategy theirs` or `ours` says
whose it is, and `jired push --force` makes the server match the file.

`scheme.toml` says which screen each issue type gets for create, edit and view.
It is written, never read: that wiring is changed in Jira, and an edit to the
file is overwritten with a warning. Creating, renaming and deleting screens is
not done here yet. A screen can serve other projects, and they see every
change. Changing a screen needs Jira administration; on Data Center the
credential must also open the project's settings page, which is where the
wiring is read.

### Users and groups

`jired users` lists the people a workspace's issues mention, offline. `jired
user` and `jired group` ask the server's directory, and change it.

```sh
jired user find jane                         # by name, username or e-mail
jired user show jane                         # status, groups, product access
jired user create --username nina --name "Nina P" --email nina@corp.example \
  --group qa --notify -n                     # the exact calls, nothing sent
jired user edit jane --name "Jane Doe"       # only what differs is sent
jired user deactivate omar                   # asks first; activate undoes it
jired user remove omar --yes

jired groups ops                             # the groups whose name says ops
jired group show dc-ops                      # who is in it
jired group create release-team
jired group add release-team jane nina       # one already in is skipped
jired group remove release-team nina
jired group delete release-team --swap qa    # its place and members go to qa
```

A user is named the way an issue file names one: the username on Data Center,
the account id on Cloud, or `@[Jane D](jane)` as `jired users` prints it —
never an e-mail address, which is what `user find` is for. A group is named by
its name; on Cloud jired looks up its id, which is what the calls there use.

Like `filter`, these have no file and go straight to the server, so every
write takes `-n/--dry-run`. Deactivating, removing and deleting ask first
(`--yes` off a terminal). Each write reads the account or the group back, and
a change the server answered but did not keep is exit 10. Every user a command
names is found before anything is sent, and a failure part way says how many
calls had gone out. jired will not deactivate or remove the account it is
signed in as, take it out of a group, or delete a group it is in without
`--swap`: each is something to do in Jira, as another administrator.

A password is never an argument. A Data Center account is made without one,
and `--notify` has Jira mail the person a link to set it.

On **Cloud**, `user create` sends an invitation with Jira access — the person
picks their own name, so `--name` and `--username` are refused — and `user
remove` takes them off the site while their Atlassian account stays. `user
edit`, `deactivate` and `activate` are exit 10 there before anything is sent:
Cloud accounts are changed through Atlassian's organization API, at
admin.atlassian.com, which jired does not use.

Looking people up needs *Browse users and groups*; changing them needs Jira
administration. On Cloud, groups need a site administrator, and an invitation
an organization administrator. A user in an external directory — LDAP, Crowd
— cannot be changed through Jira, which refuses in its own words; jired passes
them on and says why.

### Sub-tasks

```sh
jired parent PROJ-143,PROJ-144 --to PROJ-150    # stage the move
jired parent PROJ-143 --to PROJ-150 --push      # and send it
```

`parent:` in the frontmatter is where a sub-task hangs, and editing that line
does exactly what the command does — several issues at a time is the only reason
the command exists, that and not having to open four files to fix one
misfiling.

What `push` then does with it depends on the deployment, and neither the file
nor the command has to know. Cloud takes `parent` as an ordinary field update.
Data Center has no REST call for it at all: `PUT /issue` accepts the payload,
answers success and leaves the parent exactly where it was — the request behind
[JRASERVER-68763](https://jira.atlassian.com/browse/JRASERVER-68763), open since
2018 — so jired drives the same Move wizard the UI drives, posting the form
Jira itself serves rather than a payload guessed at from outside. `push
--dry-run` shows it as `move_parent` against `/secure/MoveSubTaskParent.jspa`,
which is the honest description: it is a web action, unversioned, and an
upgrade can move it.

Which is why the result is never taken on the wizard's word. `push` re-reads
the issue afterwards, and a parent that did not actually move is a failed
operation — exit 10, your edit still in the file, nothing overwritten — rather
than a green push and a line quietly rewritten back.

On Data Center, `push` asks the issue's edit screen what it carries before it
sends anything, and `create` asks the create screen for its project and type.
Jira configures fields per project, per issue type and per screen, so an issue
can have a priority while the screen you edit it through offers no way to set
one — and that write comes back a 400 about a screen, after the rest of the push
has already gone. Asked first, it is exit 2 at plan time: `--dry-run` shows it,
the field is named, the other issues carry on, and your edit stays in the file.
A server that will not describe a screen refuses nothing, because unknown is not
"no fields".

`assignee:` travels the same way, on both deployments: `push --dry-run` shows it
as `assign` against `/issue/{key}/assignee` rather than folded into the field
update. Assigning is not editing — Jira gives it a route because it is its own
permission — and on an instance whose edit screen does not carry `assignee`,
which is a perfectly ordinary configuration, the field update is refused while
the route works. It is verified on the re-read like the parent is.

**A page needs a credential Jira lets in the front door.** Data Center
authenticates its web pages through Seraph, which knows about basic auth and
about a session cookie — and not about a bearer token. A personal access token,
which is what `jired init` recommends on Data Center and what everything else
here uses happily, is redirected to `SessionTimeoutMessage.jspa` the moment it
asks for the Move wizard, and Jira serves that page with HTTP 200. So this one
operation, alone in jired, needs `auth.kind = basic`:

```sh
jired init --force --auth basic     # if the instance allows it
```

Under a token that cannot open a web session the move is refused in the plan —
exit 2, before anything is sent, and visible in `push --dry-run` — and `jired
parent` says so while staging. The staged line is still worth having: it is
what the file should say once you have moved the sub-task in Jira's own UI.

Two more moves have no wizard page at all and are refused the same way: a
sub-task cannot be left without a parent (that is a conversion, in Jira's UI),
and it cannot be moved to a parent in another project, because its key would
have to change with it.

### Grouping folders

`by-parent/`, `sprints/` and `boards/<board>/<column>/` are views onto the same
issue files, rebuilt from the database by `pull`, by `jired doctor --regroup`,
and by a `push` that moved an issue between sprints, columns or parents — so the
folder for a sprint you have just made appears with the first issue you move
into it. `sprints/` covers the sprint running now and the ones queued behind it;
closed sprints are left out until `sprints.include_closed`.
`links.mode` chooses how they point at the real file — `auto` (a symlink, or a hard
link where symlinks are not permitted, or a small Markdown stub if neither works),
or `symlink`/`hardlink`/`stub` to insist on one.

They are views with one exception: moving an issue's entry from one
`boards/<board>/<column>/` folder to another stages a transition to that column's
status, which is what dragging the card would have done. `status` lists it, `diff`
shows it as a `status` row marked `(board-move)`, and moving the link back — or
`jired doctor --regroup` — drops it. An explicit `status:` edit in the file wins if
the two disagree. A link left in the column named after the status the issue
already has stages nothing. Two boards with the same name — Jira calls a project's
Scrum and Kanban boards both `DELTA board` — get a folder each, `DELTA board (12)`
and `DELTA board (13)`. Everything else about a grouping folder is regenerated, so
edits there are lost.

### Attachments

Each issue's attachments go in a hidden folder beside its file,
`.PROJ-0142. Fix login flow/`, and `## Attachments` lists them with their
sizes. What a pull puts in the folder is `attachments.mode`:

- **`lazy`**, the default: files up to `attachments.auto_download_max`
  (256 KiB) are downloaded, and a larger one becomes `<name>.jiredstub`, a
  small JSON file saying what it is.
- **`attachless`**: nothing is downloaded, and no folder or stub is written.
  The names, sizes, types, authors and dates are still known —
  `## Attachments` in the file, `jired attachments list` offline — and content
  arrives only when you ask for it.

```sh
jired init --attachless                              # a new workspace, attachless from its first pull
jired config set attachments.mode attachless         # or an existing one
jired attachments list PROJ-142                      # what the issue has, and what is here
jired attachments pull PROJ-142 --name trace.har     # one file
jired attachments pull PROJ-142                      # every file of one issue
jired attachments pull --all --dry-run               # how much the whole workspace would be
```

In an attachless workspace a bare `jired attachments pull` is refused: the
whole workspace has to be asked for with `--all`. The issue file is the same
in both modes, so changing the mode leaves every issue clean, and an embedded
image whose content is not here is a link to a file not yet fetched rather than
a broken one.

A file you put in the folder — by hand, or with `jired attach` — is uploaded
by the next push in either mode. When Jira deletes an attachment, the next pull
removes jired's copy of it (a copy you changed stays, and is offered for
upload).

Switching an existing workspace leaves what is already on disk: `jired doctor`
removes the stubs (or, switching back to `lazy`, writes them), and
`jired attachments prune ISSUE…` or `--all` frees downloaded content. Prune
removes a file only when its bytes are what jired fetched or sent; a staged
upload, a copy you changed and anything it cannot check are kept and listed
with the reason. It lists before it asks, and `--dry-run` stops there. In a
lazy workspace a stub takes the file's place, and a file under the eager
threshold comes back the next time a pull rewrites its issue: attachless is the
mode that keeps content away.

### Templates

`jired create --template bug` starts from `.jired/templates/bug.md` — an issue file
without the identity fields, so a team's usual description skeleton, labels and
components come pre-filled. `--template` also takes a path, so a skeleton can
live in the repository being worked on rather than being copied into every
workspace. The file gets a placeholder `NEW-<hex>` key until `push` creates the
issue in Jira and renames it to the real one.

Flags beat the template, and `--set field=value` beats both, which is how one
skeleton stamps out variations:

```sh
jired create -s 'Ship SSO' --template bug --set priority=Highest \
             --assignee nilsson.m --sprint 'Sprint 44' --labels regular --push
```

`--set` takes any editable frontmatter name or a `customfield_*` id, the same
vocabulary [`jired set`](#commands) uses.

### The server's own API reference

```sh
jired fetch-spec --output ./specs
```

Data Center instances describe the REST API they serve, and `fetch-spec` writes
that description out:

```
Corp Jira 10.7.4 at https://jira.corp.example/jira
  jira.corp.example-datacenter-10.7.4-api-2.wadl      1.2 MiB
  jira.corp.example-datacenter-10.7.4-agile-1.0.wadl  86.4 KiB
  auth-1 — this server does not serve one
2 files into /home/you/specs
```

One file per REST module the server describes, each named for the server and the
version that answered — because a bare `application.wadl` in a directory is a
file nobody can place six months later, and no two Jiras answer the same. What
comes back is [WADL](https://en.wikipedia.org/wiki/Web_Application_Description_Language):
paths, methods and parameters, not response bodies.

This is worth having because Atlassian does not publish it. There is no official
OpenAPI document for Data Center; the platform WADL is published per release on
`docs.atlassian.com`, and for the Agile API — `boards`, `sprints`, every sprint
move — there is nothing at all. Your instance serves both, for the version you
actually run.

jired keeps a copy of its own, under `docs/specs/datacenter/10.7.4/` in the source
tree: that is the description every Data Center route it calls is checked
against by its tests, so a route, a method or a query parameter that a Jira
10.7.4 does not actually offer fails a test rather than your push. It is also
why the Data Center floor is 10.0. If your instance is a different version,
`fetch-spec` is how you get the description that matches it.

Jira Cloud is refused: an Atlassian-hosted site serves no description of itself,
and the [OpenAPI document](https://developer.atlassian.com/cloud/jira/platform/swagger-v3.v3.json)
that covers Cloud comes from Atlassian rather than from your site — jired names
that URL rather than fetching it under your site credential.

### Shell completions

```sh
jired completion zsh > "${fpath[1]}/_jired"
jired completion bash > ~/.local/share/bash-completion/completions/jired
jired completion fish > ~/.config/fish/completions/jired.fish
```

`jired completion --help` lists the rest. Config keys, schema names and enum
values complete; issue keys do not, because completion must not open the database.

Homebrew installs all three with the binary. From a clone, `make install`
writes the bash and zsh ones for you — as does `make install-completions` on its
own, when only they need refreshing. Both go to the XDG user directories,
`~/.local/share/bash-completion/completions/jired` and
`~/.local/share/zsh/site-functions/_jired`, so neither needs root; override
`BASH_COMPLETION_DIR` or `ZSH_COMPLETION_DIR` to put them elsewhere. zsh only
reads its directory if that is on `fpath`, which the target checks and tells you
how to fix. `make uninstall` takes both files back out.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | generic error |
| 2 | usage error |
| 3 | authentication failure |
| 4 | network failure |
| 5 | conflict (`pull` wrote nothing, or `--strategy merge` wrote conflict markers; `push` refused stale issues) |
| 6 | lossy conversion blocked |
| 7 | required value missing in non-interactive mode |
| 8 | workspace locked by another jired process |
| 9 | local state database corrupt |
| 10 | unsupported Jira server, or a change it accepted and did not apply |

## When something goes wrong

Every error names what failed and, where there is one, what to do about it. Add
`-v` to see the details (REST paths, pids, causes) that the default output keeps
out of the way.

| Exit | What happened | What to run |
|---|---|---|
| 2 | an edit left a file jired cannot parse | `jired diff` to see what changed, or `jired reset "PROJ-0142. Fix login flow.md"` to throw the edit away and start from the last sync |
| 3 | the credential was rejected — an expired or revoked token, or the wrong identity for this server | `jired whoami`, then `jired init --force` to authenticate again |
| 4 | DNS, connect, timeout or TLS | `jired doctor` verifies connectivity; see TLS and proxies below |
| 5 | `pull` found fields changed on both sides, or `push` refused an issue the server has moved on from | `jired pull --strategy merge` then `jired resolve`; for a stale push, `jired push --refresh-stale` re-fetches and retries the ones whose incoming change is unrelated |
| 6 | a read-only region was edited and its original markup cannot be rebuilt | `jired diff` to see it, restore the block, or `jired push --allow-lossy` |
| 8 | another jired process holds the workspace lock (the message names its pid and start time) | wait — the lock is released when that process exits, including if it is killed |
| 9 | a local database will not open or holds something unreadable | see "the databases" below |
| 10 | Jira Data Center older than 10.0 (Cloud is always supported) | nothing jired can do; jired's Data Center routes are checked against the API description a 10.x server publishes, and older releases are not tested against it |
| 10 | `push` sent a change the server answered success to and did not make | the op says which, with the request it sent; your edit is still in the file — make the change in Jira and `jired pull` |

### TLS

A self-signed or internally-issued certificate is a network failure with a TLS
cause. Point jired at the bundle instead of turning verification off:

```sh
jired --ca-cert /etc/ssl/corp-root.pem status   # or: jired config set tls.ca_cert …
```

`jired init` does this for you: when the certificate does not verify it fetches
and prints it — subject, issuer, validity, SHA-256 fingerprint — and pins it to
`.jired/trusted-ca.pem` if you confirm, after which every run uses it silently.
Check the fingerprint against what your Jira administrator publishes; `--yes` is
deliberately ignored for that question. `--insecure` (or `tls.insecure`) skips
verification entirely and prints a warning on every run — a last resort, not a
setting to leave on.

### Proxies

jired uses the system proxy configuration: `HTTPS_PROXY` (and `NO_PROXY` for the
hosts to reach directly). A TLS-intercepting corporate proxy needs its root
certificate through `--ca-cert`, same as above.

### Headless machines and CI

There is no keychain in a container, so name a passphrase and jired encrypts the
token into a file:

```sh
export JIRED_SECRET_KEY="$CI_JIRED_PASSPHRASE"
export JIRED_TOKEN="$CI_JIRA_TOKEN"
jired init --url https://acme.atlassian.net --email ci@acme.example \
           --project PROJ --no-input --json
jired pull --no-input --json
```

`--silent` is worth adding to a scheduled run: it says nothing at all unless the
command fails, which is `--quiet` plus the warnings and the HTTP retry log that
`--quiet` leaves on stderr. The error and the exit code survive it, so a cron job
that mails stderr mails you only when there is something to read.

`--no-input` never prompts and exits 7 naming whatever is missing. A failed `init`
leaves the directory as it found it — no half-made `.jired/` for the retry to trip
over — and `--dir` may name a directory that does not exist yet. Set
`JIRED_NO_KEYRING=1` to ignore a keychain that exists but is locked, and
`creds.storage` to choose between `local_db` (this workspace) and `user_config`
(shared by every workspace on the machine). `JIRED_SECRET_KEY` must be the same
value on every later run; without it the stored token cannot be decrypted.

### Cloud or Data Center

The URL decides: `*.atlassian.net` and `*.jira.com` are Cloud, anything else is
Data Center, and the server's own `serverInfo` corrects the guess during `init`.
The choice picks the REST version, the markup (ADF or wiki) and the credential
kind (Cloud: email + API token; DC: personal access token). A Cloud instance on a
vanity domain is the case that needs `jired init --deployment cloud`.

### The databases

`.jired/` holds two. `state.db` is a cache — the base snapshot, the remote
snapshot and the push journal — and deleting it is safe:

```sh
rm .jired/state.db && jired fetch
```

Your `.md` files are not touched; `fetch` refills the snapshot from the server.
The next `pull` tells the files you edited from the ones it can rewrite by the
`content_hash` each file carries: an edited one is a conflict, as an edit
meeting a server change is (`--strategy ours` keeps your file, `theirs` takes
the server's), and the other files are written from the server as usual. Issues
you created and have not pushed come back from their `NEW-` files. What is
lost is the push journal, and unfinished work has to be pushed again.
`session.db` is the other one: it holds the account and the credential reference,
cannot be rebuilt from the server, and a corrupt one means `jired init --force`.
`jired doctor` reports which of the two is at fault.

## Configuration

Resolution order, highest first: CLI flag → `JIRED_*` environment variable →
the file `--config PATH` names → `.jired/config.toml` → `$XDG_CONFIG_HOME/jired/config.toml` → built-in default →
interactive prompt. `init` writes every setting into `.jired/config.toml` with its
documentation as a comment, so the file is the whole picture; only the four values a
person actually has to supply — URL, email, token, project — are ever prompted for.
Run `jired config list --all` to see every setting, its value, and where it came
from.

Credentials go wherever `creds.storage` says: `keychain` (the default when the
machine has one), `local_db` for `.jired/session.db` in this workspace, or
`user_config` for `credentials.toml` in your user config directory, shared by
every workspace here. The two file-backed stores encrypt the token with a
passphrase from `JIRED_SECRET_KEY`, which is how headless environments work;
`jired doctor` moves the credential when you change the setting.

```sh
jired config set creds.storage user_config --global   # one credential, every workspace
jired doctor                                          # move the existing one there
```

A custom field nobody here works with can be kept out of the files entirely:

```sh
jired config add ignored_custom_fields customfield_10000   # an id, or the field's name
```

The command takes the field out of the files that already carry it, and lists
them. Ignoring hides a field; it never clears one. The value stays on the server
and in the database, `push` refuses to send a copy left in a file, and
`jired config remove ignored_custom_fields customfield_10000` brings it back.
After a `--global` change, or an edit to the config file by hand, `jired doctor`
does the same repair in each workspace.

When one custom field changes in every issue a pull updates, the pull warns and
names the `config add` that would keep it out.

`attachments.mode = attachless` keeps attachment content out of the workspace
entirely: only the metadata, and the files you ask for by name. See
[Attachments](#attachments).

Fields Jira computes for itself — the development panel, Rank, time in status,
SLAs — change without anyone editing the issue, so they are left out without
being listed. They are recognised by their type, not their id, which differs on
every instance.

See [docs/security.md](docs/security.md), which is explicit about what each
store does and does not protect against.

## Reporting a problem

`jired --version` names the exact binary — release, commit, build time and
compiler — so a report says which source produced the behaviour:

```
$ jired --version
jired 0.3.0
commit:  9212430
built:   2026-08-21T10:49:39Z
rustc:   rustc 1.97.1 (8bab26f4f 2026-07-14)
```

`-V` is the same thing on one line, and `jired version` is the same thing as a
command, whose `--json` document also names the target. A `-dirty` suffix on the commit means the binary was built from a tree
with uncommitted changes.

The changelog is compiled into the binary, so the question that follows "which
version is this" has an answer that does not need a checkout:

```sh
jired --changelog                         # what changed in this version
jired --full-changelog                    # in every version
jired version --changelog --since 0.40.0  # in the versions after that one
jired --changelog --json                  # any of them, as `jired/version/1`
```

It is the changelog *that binary* was built from, which is the point: a
`CHANGELOG.md` in a checkout beside it describes wherever that checkout has got
to, and an installed binary has no checkout at all.

## Repairing a workspace

```sh
jired doctor --dry-run   # report only, never changes anything
jired doctor             # show the same list, then ask before repairing
jired doctor -y          # repair without asking (what a script gets anyway)
```

It checks the `.jired/` layout and permissions, the config file, the stored
credentials, filenames that predate a naming convention, issue files whose sections
predate one (subtasks still under `## Checklist` move to `## Children`), custom
fields that disagree with `ignored_custom_fields`, database rows pointing at the
wrong file, the `.gitignore` block, the generated agent docs and the agent
permission files — and repairs what it can. It also asks the server whether the
account administers Jira and, on Data Center, what the credential reaches of
the web pages: whether the server keeps a web session for it (without one, the
Move wizard behind a sub-task's parent and every admin form are out of reach)
and, for an administrator, whether the admin screens open, ask for secure
administrator access, or send it to sign in. That is reported, never repaired,
and never counted as a problem. `--regroup` also rebuilds the grouping folders when nothing else needs
fixing. Run it after upgrading jired, and after changing what is ignored.

## Documentation

- [docs/security.md](docs/security.md) — credential storage, threat model, TLS
- [docs/plans/](docs/plans/README.md) — design and phased delivery plan
- [CHANGELOG.md](CHANGELOG.md) — what changed between versions

## Development

```sh
make setup       # tools and git hooks; needs rustup and uv
make pre-commit  # what the pre-commit hook runs: format and dependencies
make pre-push    # what the pre-push hook runs: format, lint, fast tests
make e2e         # end-to-end, against recorded fixtures
make pre-release # every check, before a release
```

The end-to-end suite runs the real binary against a recorded fixture client, so
it needs no Jira and no network. [AGENTS.md](AGENTS.md) says what a change has
to touch besides the code — tests, schemas, the generated agent docs, this file
— and how versions are cut. [docs/CONVENTIONS.md](docs/CONVENTIONS.md) has the
naming, comment and commit rules, and [docs/TERMS.md](docs/TERMS.md) the words.

## License

MIT ([LICENSE-MIT](LICENSE-MIT)) or Apache-2.0 ([LICENSE-APACHE](LICENSE-APACHE)),
at your option.
