# M14 — Screens as files (size: L)

**Goal:** a whole-project `jired pull` writes the project's screens under
`admin/screens/` — one file per screen, its tabs and the fields on each in
order — and `jired push` sends an edited screen back as the fewest tab and
field calls, validated first and read back afterwards.

This file holds **two parts**:

- **Part one — ready to build.** Reading which screens the project uses, and
  reading and changing their tabs and fields. Public REST on both deployments,
  plus one page of the project's settings on Data Center, which a personal
  access token opens.
- **Part two — not ready, do not start.** Creating, renaming and deleting
  screens; screen schemes and issue type screen schemes; changing which screen
  an issue type uses. On Data Center these exist only as the admin screens'
  forms, behind a secure administrator session. Its gate is at the end.

Depends on: M12 (`admin.sync`, the `admin/` folder, `FilePush`, the
places roles were wired in beside the scheme); M10.5 (the page-and-form driver
in `src/api/datacenter/web/mod.rs` — a refactor with no probe behind it: if it
has not been built, build it first, as its own commit, from
[PLAN-0010-admin-foundation.md](PLAN-0010-admin-foundation.md)). No WebSudo, so not M10.6.

## Status

**Part one: done** (M14.1–M14.8, released in 0.45.0). **Part two: blocked on the probe** (P-40,
P-42's write side; [SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md) Phases D and F).

## How to use this document

Work the tasks M14.1 → M14.8 in order. Each task is **one commit** that builds
and passes `cargo test`, `cargo fmt --check` and `cargo clippy --all-targets`
on its own. Nothing is pushed and no version is bumped until the user asks.

If something here contradicts the code you find, the code wins for *how the
repository works* and this document wins for *what the feature does*. If a
decision below cannot be implemented as written, stop and say which one and
why. **Do not start part two**, and do not "finish" part one by reaching into
it: a file edit part one cannot send is refused by name.

Read first: `CLAUDE.md`; [PLAN-0012-roles.md](PLAN-0012-roles.md) and the code it produced
(`src/doc/roles.rs`, `src/sync/roles.rs`, and every place `project_roles` is
wired in — screens go in beside it); `src/api/datacenter/web/mod.rs`;
`src/project/naming.rs` (`sanitize`).

## The design (decided — do not reopen)

### The files

```
admin/screens/
├── scheme.toml                           which screen each issue type uses — read-only
├── 10100 DC Default Issue Screen.toml    one per screen the project reaches
└── 10101 DC Bug Create Screen.toml
```

A screen's file is named `<id> <name>.toml`, the name passed through
`project::naming::sanitize` — the rule issue files follow, and for the same
reason: the id is what identifies the file, the name is for the reader. A
screen renamed on the server has its file renamed by the next pull.

**`scheme.toml`** — the exact rendering of the Data Center fixture of M14.2:

```toml
# Screens of DC — written by `jired pull`. Read-only: which screen an issue
# type uses for which operation is changed in Jira, not here.
#
# The screens themselves are the files beside this one, and those can be
# edited and pushed.

[scheme]
id = "10300"
name = "DC: Issue Type Screen Scheme"

[[screen-scheme]]
id = "10200"
name = "DC: Default Screen Scheme"
default = true
issue-types = ["Story", "Task"]
create = "10100 DC Default Issue Screen"
edit = "10100 DC Default Issue Screen"
view = "10100 DC Default Issue Screen"

[[screen-scheme]]
id = "10201"
name = "DC: Bug Screen Scheme"
issue-types = ["Bug"]
create = "10101 DC Bug Create Screen"
edit = "10100 DC Default Issue Screen"
view = "10100 DC Default Issue Screen"
```

Screen schemes in the order the server gave them; `default = true` written
only where true; `issue-types` sorted; the three operations always all
present, each naming a screen by its file's stem. This file is **never
parsed**: pull overwrites it whenever its bytes differ from what it would
write, and says so with a warning if it had been edited
(*"admin/screens/scheme.toml is read-only: your edit was overwritten"*).

**A screen's file** — `10100 DC Default Issue Screen.toml`, byte for byte:

```toml
# Screen "DC Default Issue Screen" — written by `jired pull`, sent back by `jired push`.
#
# Its tabs in order, and the fields on each in order. Move a line to move a
# field, delete one to take the field off the screen, add one to put a field
# on it (`jired fields` lists the ids). A new tab is a [[tab]] block with a
# name and no id. A screen can serve other projects: they see every change.
#
# The comments are jired's and are rewritten with the file: yours are not kept.

[screen]
id = "10100"
name = "DC Default Issue Screen"

[[tab]]
id = "10200"
name = "Field Tab"
fields = [
    "summary",  # Summary
    "issuetype",  # Issue Type
    "description",  # Description
    "customfield_10100",  # Story Points
]

[[tab]]
id = "10201"
name = "Details"
fields = []
```

Rules: a non-empty `fields` is one id per line, four-space indent, trailing
comma, then two spaces and `# <field name>` when the name is known; an empty
one is `fields = []`. One blank line between blocks. The file ends with one
`\n`. Strings are written with `doc::holders::quote`. Rendering is
deterministic.

### What identifies what

- A screen: its id. `[screen] id` must equal the id at the front of the file
  name; `name` is read-only in part one.
- A tab: its id. A `[[tab]]` without `id` is a tab to create. Tab names are
  unique within a screen (the server's rule).
- A field on a screen: its field id (`summary`, `customfield_10100`). A field
  can be on a screen **once**, on one tab — the server's rule; a file that
  lists one twice is invalid.

Two screens are *the same* when their names, their tabs' ids, names and order,
and each tab's field ids and order are equal. Comments, spacing and field
names do not count.

### Setting

`admin.sync` gains a second legal element, `screens`.

### Snapshots

`workspace` table, per project, jired's own normal form (it is assembled from
several answers, so there is no one payload to keep):

```json
{"scheme": {"id": "10300", "name": "…"},
 "screen_schemes": [{"id", "name", "default", "issue_types": […], "create": "10100", "edit": "…", "view": "…"}],
 "screens": [{"id", "name", "tabs": [{"id", "name", "fields": [{"id", "name"}]}]}]}
```

Keys `project_screens_remote:<PROJECT>` and `project_screens_base:<PROJECT>`.
The base is updated **per screen**: settling one screen replaces that screen's
entry in the base and leaves the others.

### Reading

Two steps, the same on both deployments from the caller's side
(`Screens::screen_wiring`, then `Screens::screen_tabs` per screen):

**The wiring.**

- *Data Center*: one page, `GET /plugins/servlet/project-config/{KEY}/screens`
  through `HttpClient::get_page` (`src/api/http.rs`). No REST route says which screens a project
  uses; this page does, and on a 10.7.4 it opened with a personal access token
  and asked for no secure administrator session (P-02, P-42). What is read,
  and nothing else on the page is relied on:

  | What | Where |
  |---|---|
  | that this is the page | an element with `id="project-config-panel-screens"`. Absent → an error naming the page's `<title>` and final URL (it is a login page, a WebSudo prompt, or a project the account does not administer) |
  | issue type screen scheme id | `data-id` of the element with `id="project-config-screens-scheme-edit"` |
  | its name | the text of the element with `id="project-config-scheme-name"` |
  | each screen scheme | each element whose `class` contains `project-config-screenScheme` (they do not nest; one runs to the start of the next) |
  | — its id | `value` of the `input` with class `project-config-screens-field-screen-scheme-id` |
  | — its name | the text of the element whose class contains `project-config-screenscheme-name` |
  | — whether it is the default | its header (`project-config-scheme-item-header`) contains an element with class `aui-lozenge` |
  | — its issue types | the text of each element with class `project-config-issuetype-name` |
  | — each operation | each `tr` with class `project-config-screens-screen`: the screen's id is `value` of the `input` with class `project-config-screens-field-screen-id`; the operation is `data-operation-id` of the `a` with class `project-config-screen` — `0` create, `1` edit, `2` view; the screen's name is that link's text |

  **"With class X" means X is one of the attribute's whitespace-separated
  tokens, compared case-sensitively** — never a substring, and never on
  lower-cased markup: `project-config-screenScheme` (the item) and
  `project-config-screenscheme-name` (its name) differ by case and a suffix,
  and `project-config-screens-screen` (the row) is a prefix of the two cells'
  classes. Write one small `has_class(tag, name)` and use it for every row of
  this table. Text is unescaped and trimmed. A scheme without all three
  operations, or an
  operation id other than 0, 1, 2, is an error naming what was found: the page
  has changed and guessing would write a wrong file.

- *Cloud*: three reads. `GET issuetypescreenscheme/project?projectId={id}`
  (the numeric id, from `Projects::project(key)`) → the scheme's id and name;
  `GET issuetypescreenscheme/mapping?issueTypeScreenSchemeId={id}` →
  `(issueTypeId, screenSchemeId)` pairs, `issueTypeId` being `"default"` for
  the default; `GET screenscheme?id=…` (once per distinct id, repeated as
  query members) → each one's name and `screens: {default, create, edit,
  view}`, a missing operation falling back to `default`. All three page with
  `startAt`/`maxResults`: walk every page. Issue type ids are turned into
  names with whatever already lists a project's issue types (find the caller
  of `routes::CREATE_META_TYPES`); an id with no name is written as the id.
  Screen names: `GET screens?id=…`. An empty first answer (a team-managed
  project has no such scheme) is `unavailable`, reason *"this project's
  screens are not managed by a scheme"*.

**Each screen's tabs and fields**, both deployments: `GET
screens/{screenId}/tabs` → `[{id, name}]` in order, then per tab `GET
screens/{screenId}/tabs/{tabId}/fields` → `[{id, name, …}]` in order. A few
screens at a time (`buffer_unordered(crate::api::CONCURRENCY)`, as `fetch.rs`
reads issues).

### Fetch and pull

`fetch` (whole project, `admin.sync` has `screens`) reads everything above and
stores the remote snapshot; any failure is `unavailable` with its message and
fails nothing. `pull` then, with `only.is_none()`, after the abort check,
before the dry-run return — the position the scheme and roles have:

1. `scheme.toml`: written when missing or different.
2. For each screen `R` of the remote, with `B` its entry in the base (if any),
   and `W` the parsed file of that id (found by the id at the front of the
   name, whatever the rest of the name is):

   | File | Base | What pull does | outcome |
   |---|---|---|---|
   | missing | any | write `R`; base := `R` | `created` |
   | does not parse | any | `theirs`: write `R`, base := `R` (`updated`). Otherwise leave it, warn | `unsynced` |
   | `W` same as `B` | present | `R` same as `B`: nothing (rename the file if its name is stale). Else write `R`; base := `R` | `unchanged` / `updated` |
   | `W` differs from `B` | present, `R` same as `B` | nothing: a local edit | `unchanged` |
   | `W` differs from `B` | present, `R` differs from `B` | `W` same as `R`: base := `R` (`unchanged`). Else `theirs`: write `R`, base := `R` (`updated`); `ours` and `merge`: base := `R`, keep the file (`unchanged`) — `merge` cannot merge a screen, so it keeps yours, as M9 treats it for a scheme without a base; `abort` (the default): leave both, warn | `unsynced` |
   | parses | absent | `W` same as `R`: base := `R` (`unchanged`). Else as the row above | |

   There is **no line-level merge**: a screen both sides changed is one side's
   or the other's, chosen with `--strategy`.
3. A file whose id is no longer among the remote's screens: deleted when it
   parses and is the same as its base entry (and the entry dropped); otherwise
   left, with a warning that the project no longer uses that screen.

`--dry-run` computes outcomes and writes nothing. An `unsynced` screen never
fails the pull.

Report: `PullReport.project_screens: Option<ScreensPull>` — `{"scheme":
"created"|"updated"|"unchanged", "screens": [{"file", "outcome"}]}`, the
`unchanged` ones left out of `screens`. `FetchReport.project_screens:
Option<SchemeFetch>`.

### Status

`StatusReport.project_screens: Vec<ScreenStatus>` (empty when nothing to say;
`is_clean()` requires empty): per screen file that differs from its base, or
is invalid or unsynced — `{"file", "state": "dirty"|"unsynced"|"invalid",
"changes": […], "problems": […]}`. `changes` are human lines from the push
plan computed against the base (*"add customfield_10200 to Field Tab"*,
*"move labels in Details"*, *"new tab Review"*).

### Validation (offline: `status`, and `push` before any request)

Errors — exit 2, nothing sent:

- not valid TOML; a table other than `[screen]` and `[[tab]]`; a key other
  than `id`, `name` (and `fields` in a tab); `fields` not an array of
  non-empty strings;
- `[screen] id` differs from the file name's, or is not a screen of the base;
- `[screen] name` differs from the base's → *"renaming a screen is not done
  here yet: rename it in Jira"*;
- a tab `id` the base's screen does not have; the same tab id twice; two tabs
  of one name; a tab without a name;
- a field listed twice anywhere in the file;
- no `[[tab]]` at all (a screen keeps at least one tab).

Warnings: a tab of the base is missing from the file — it will be deleted,
with whatever fields were not moved elsewhere.

Online, per screen with a non-empty plan: every field being *added to the
screen* (not merely moved between tabs) is in `GET
screens/{screenId}/availableFields` → else exit 2 naming the field (*"not a
field this screen can take: see `jired fields`"*).

### Push

Scope: `jired push` with nothing named sends every dirty screen along with
issues, the scheme and the roles. Naming one or more screen files sends only
those (and whatever else is named). Naming `admin/screens/scheme.toml` is exit
2: read-only. Never with `--resume`, never from another command's `--push`.

Per screen, M9's steps: parse and validate; plan against the **base**; empty
plan → not in the report. Read the screen live; live differs from base →
**stale**, exit 5, unless `--force` or `--refresh-stale`, which re-plan against
the live screen (the file is the wanted state). Validate online. `--dry-run`
stops with the ops `planned`. Send in order, first failure marks the rest
`skipped`. Re-read: the live screen must now be the same as the file, new tab
ids apart → else a failed op of kind `unsupported_server` (exit 10). Then
rewrite the file from what was read (it gains the new tabs' ids) and set that
screen's base and remote entries.

**The plan**, from current screen `C` to wanted `W`, in this order:

1. **New tabs**: `add_tab` for each `[[tab]]` without an id, in file order.
2. **Renames**: `rename_tab` where an id's name differs.
3. **Fields leaving a tab**: `remove_field` for each field of `C` that `W` has
   on another tab or nowhere, tab by tab in `C`'s order.
4. **Fields arriving**: `add_field` for each field `W` has on a tab that `C`
   does not have there (after step 3 it is on no tab). A new field lands at
   the end of its tab.
5. **Order within each tab**: with `cur` = the tab's field order after steps 3
   and 4 (survivors in their old order, then arrivals in the order added) and
   `want` = the file's order — find a longest subsequence of `want` whose
   members appear in the same relative order in `cur` (a longest increasing
   subsequence of `cur`-positions taken in `want` order; on ties keep the
   earliest). Those stay. Every other field is moved, **in `want` order**:
   `move_field` to `First` if it is `want[0]`, else `After(want[i-1])`. This
   is the fewest moves, and each move's anchor is already in its final place.
6. **Tabs to delete**: `delete_tab` for each tab of `C` the file lacks. After
   steps 3 and 4, so a field moved off it has already left — and before tab
   order, so a tab that is going costs no move. (Built this way: the first
   draft deleted last, which spent a move on a tab about to go.)
7. **Tab order**: the simulated order is the remaining tabs, then the new ones
   in the order created. For `i` in `0..n`, if the tab at position `i` is not
   the file's `i`-th, `move_tab(wanted[i], i)` and update the simulated order.

Op kinds and summaries: `add_screen_tab` *"new tab Review"*,
`rename_screen_tab` *"Field Tab → Main"*, `remove_screen_field` *"labels off
Details"*, `add_screen_field` *"customfield_10200 on Field Tab"*,
`move_screen_field` *"labels after summary"* / *"labels first"*,
`move_screen_tab` *"Details to position 1"* (1-based in the text, 0-based on
the wire), `delete_screen_tab` *"delete tab Old"*. A new tab's id is not known
until step 1 has run: ops on it carry the tab's *name* in the plan and the id
is filled in after the `add_tab` answer. Under `--dry-run` the path shows
`{new:Review}` in its place — put there **after** `Route::url` has built the
path from a stand-in id, because `url` percent-encodes its arguments and the
braces would come out as `%7B…%7D`; `filter::Call::new` does the same for its
`{id}` and is the pattern.

The question before sending names the screens: *"… and 2 screens (a screen can
serve other projects)?"*.

### The wire

Paths under the API prefix, the same on both deployments:

| Op | Method and path | Body |
|---|---|---|
| add tab | `POST screens/{screenId}/tabs` | `{"name": N}` → answers `{"id", "name"}` |
| rename tab | `PUT screens/{screenId}/tabs/{tabId}` | `{"name": N}` |
| delete tab | `DELETE screens/{screenId}/tabs/{tabId}` | — |
| move tab | `POST screens/{screenId}/tabs/{tabId}/move/{pos}` | — (`pos` 0-based) |
| add field | `POST screens/{screenId}/tabs/{tabId}/fields` | `{"fieldId": F}` |
| remove field | `DELETE screens/{screenId}/tabs/{tabId}/fields/{id}` | — |
| move field | `POST screens/{screenId}/tabs/{tabId}/fields/{id}/move` | `{"position": "First"}` or `{"after": F}` |

### Not in scope (part one)

Everything in part two; `showWhenEmpty` (read, kept in the snapshot's raw
field entry if convenient, never written); a `jired screens` command (the
files are the listing); saying how many projects share a screen (no public
route says; the header and the question warn in general); `jired diff` and
`jired reset` for these files.

### What could not be verified from here

Seen on a live Data Center 10.7.4 (2026-12-02), reading only: the paged
`screens` list, a screen's tabs as `[{id, name}]`, a tab's fields as `[{id,
name, type, showWhenEmpty}]`, `availableFields`, and the project settings page
with the markup tabled above. **No write was sent.** From Atlassian's
reference alone:

- `moveField`'s body. Cloud's schema types `after` as a string holding a field
  id but marks it `format: uri`; a Data Center may want the field's URL
  instead of its bare id. The re-read after a push is what catches it (the
  order will not match → exit 10). The probe's F-02 settles it: if it has run,
  its answer is in [PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md#answers-so-far) —
  read it and correct `move_field` before building M14.3.
- that `moveTab`'s position is 0-based;
- the whole Cloud half: no Cloud site has been tried.

## Tasks (part one)

### M14.0 Commit this plan

**Done** — committed with the rest of the administration plan. Start at
M14.1.

### M14.1 The settings page parser

Commit: `feat(api): read a project's screens out of its settings page`

`src/api/datacenter/web/project_screens.rs` (new; `pub(crate)`), using the
driver's helpers `attr`, `unescape` and `strip_tags` — M10.5 moves them to
`web/mod.rs` with `Form` and `complaint`; if it left them private in
`wizard.rs`, move them now and make them `pub(super)`. Do not add an HTML
crate. Nothing calls `parse` or `PATH` outside tests until M14.2, and `make
lint` is `-D warnings`: put `#[cfg_attr(not(test), allow(dead_code))]` on the
two in this commit and take it off in M14.2.

Also in this commit, the contract test's list of what jired reaches outside
the REST API: add `("/plugins/servlet/project-config/", "which screens a
project uses: the project settings page, since no REST route says")` to
`routes::OUTSIDE_THE_SPEC` — **the prefix, not the path ending in `/screens`**,
which the test would take for the REST route `GET screens` — and in
`tests/dc_spec_contract.rs` raise the pinned count from 3 to 4 and name the
fourth in its message and in the doc comment above the test.

```rust
pub(crate) const PATH: &str = "/plugins/servlet/project-config/{key}/screens";
/// The wiring on the page, or what the page was instead.
pub(crate) fn parse(html: &str) -> Result<ScreenWiring, String>;
```

**Model** (`src/api/model.rs`; all `Serialize + Deserialize + Clone +
PartialEq + Debug`, since the snapshot is these, serialised):

```rust
pub struct ProjectScreens { pub scheme: NamedId, pub screen_schemes: Vec<ScreenSchemeUse>, pub screens: Vec<Screen> }
pub struct ScreenWiring { pub scheme: NamedId, pub screen_schemes: Vec<ScreenSchemeUse>,
                          /// Screen id → name, for every screen the schemes reach.
                          pub screen_names: BTreeMap<String, String> }
pub struct NamedId { pub id: String, pub name: String }
pub struct ScreenSchemeUse { pub id: String, pub name: String, pub default: bool,
                             pub issue_types: Vec<String>,
                             pub create: String, pub edit: String, pub view: String } // screen ids
pub struct Screen { pub id: String, pub name: String, pub tabs: Vec<ScreenTab> }
pub struct ScreenTab { pub id: String, pub name: String, pub fields: Vec<ScreenField> }
pub struct ScreenField { pub id: String, pub name: Option<String> }
```

(If a `NamedId`-like type exists already, use it.)

**Fixture page** `tests/fixtures/web/10.7.4/project-screens.html` — write it
by hand from this skeleton, which keeps the markup of a real 10.7.4 page and
none of its values. Keep the odd whitespace and the attribute order; add a
`<html><head><title>Screens - DC - Jira</title></head><body>` wrapper and
some unrelated markup around it (a navigation list of links, a `<script>`
containing the text `project-config-screens-screen` inside a string, so the
parser is shown not to match inside scripts):

```html
<div id="project-config-panel-screens" class="project-config-panel">
  <div class="aui-page-header project-config-panel-header"><div class="aui-page-header-actions">
    <div id="project-config-tab-actions-list" class="aui-dropdown2  aui-style-default" role="menu" hidden><ul>
      <li><a id="project-config-screens-scheme-edit" class="aui-list-item-link" data-id="10300" href="/jira/secure/admin/ConfigureIssueTypeScreenScheme.jspa?id=10300">Edit screens</a></li>
      <li><a id="project-config-screens-scheme-change" class="aui-list-item-link" data-id="10200" href="/jira/secure/project/SelectIssueTypeScreenScheme!default.jspa?projectId=10200">Use a different scheme</a></li>
    </ul></div></div>
    <div class="aui-message aui-message-info">The project uses
      <h4 id="project-config-scheme-name" class="project-config-scheme-name" title="">DC: Issue Type Screen Scheme</h4></div></div>
  <div id="project-config-screens-10200"
       class="project-config-scheme-item project-config-webpanel project-config-screenScheme collapsed">
    <div class="project-config-scheme-item-header">
      <h3>
        <span class="project-config-icon24-screen project-config-toggle"></span>
        <span class="project-config-screenscheme-name project-config-scheme-item-name project-config-toggle"
              title="">DC: Default Screen Scheme</span>
        <span class="aui-lozenge status-default">Default</span>
      </h3>
      <input class="project-config-screens-field-screen-scheme-id" type="hidden" value="10200"/>
    </div>
    <div class="project-config-scheme-item-content project-config-screens-association project-config-split-panel">
      <div class="project-config-split-panel-nav project-config-screens-issuetypes">
        <ul class="project-config-list project-config-itemlist">
          <li><span class="project-config-list-label">
            <img class="project-config-icon project-config-icon-issuetype" alt="" height="16" src="/jira/secure/viewavatar?size=xsmall&amp;avatarId=10315&amp;avatarType=issuetype" title="Story" width="16" />
            <span class="project-config-issuetype-name"
                  title="Story">Story</span>
            <span class="project-config-list-default aui-lozenge">Default</span>
          </span></li>
          <li><span class="project-config-list-label">
            <span class="project-config-issuetype-name"
                  title="Task">Task</span>
          </span></li>
        </ul>
      </div>
      <div class="project-config-split-panel-content project-config-screens-definition">
        <table class="aui project-config-datatable"><tbody>
          <tr class="project-config-screens-screen">
            <td class="project-config-screens-screen-operation">Create Issue</td>
            <td class="project-config-screens-screen-name">
              <input class="project-config-screens-field-screen-id" type="hidden"
                     value="10100"/>
              <a href="/jira/plugins/servlet/project-config/DC/screens/10100"
                 class="project-config-screen" data-operation-id="0">
                <span class="icon-default aui-icon aui-icon-small aui-iconfont-admin-jira-screens"></span>DC Default Issue Screen</a>
            </td>
          </tr>
          <!-- two more rows: data-operation-id="1" and "2", same screen -->
        </tbody></table>
      </div>
    </div>
  </div>
  <!-- a second scheme item: id 10201, "DC: Bug Screen Scheme", no lozenge in its
       header, issue type "Bug", rows 0 → 10101 "DC Bug Create Screen",
       1 → 10100, 2 → 10100 -->
</div>
```

The trap this fixture is built to hold: the **issue type's** `Default`
lozenge (class `project-config-list-default`, inside the list, not the header)
must not make a scheme the default. The page's names are exactly those of the
`scheme.toml` example — M14.6's first test compares bytes — so anything else
is tested on small strings.

**Tests** (unit): on the fixture, the wiring equals the `scheme.toml`
example's content. On small strings built in the test: a screen named
`R&amp;D Screen` in the markup comes out as `R&D Screen`; a login page
(`<title>Log in - Jira</title>`, no panel) is `Err` carrying the title; a
scheme item with two rows is `Err`; `data-operation-id="3"` is `Err`; an
element whose class is `project-config-screens-screen-name` is not taken for
a row.

### M14.2 API: read

Commit: `feat(api): the screens a project uses, with their tabs and fields`

**Routes** (Data Center table; ids from the WADL — checked):

| Const | id | Method | Path | Query |
|---|---|---|---|---|
| `SCREEN_TABS` | `getAllTabs` | GET | `screens/{screenId}/tabs` | `projectKey` |
| `SCREEN_TAB_FIELDS` | `getAllFields` | GET | `screens/{screenId}/tabs/{tabId}/fields` | `projectKey` |
| `SCREEN_AVAILABLE_FIELDS` | `getFieldsToAdd` | GET | `screens/{screenId}/availableFields` | — |

Cloud-only (`src/api/cloud.rs`, as `Route` consts with the OpenAPI
`operationId` as id): `ITSS_FOR_PROJECT` — `getIssueTypeScreenSchemeProjectAssociations`,
`issuetypescreenscheme/project`, query `startAt`, `maxResults`, `projectId`;
`ITSS_MAPPINGS` — `getIssueTypeScreenSchemeMappings`,
`issuetypescreenscheme/mapping`, query `startAt`, `maxResults`,
`issueTypeScreenSchemeId`; `SCREEN_SCHEMES` — `getScreenSchemes`,
`screenscheme`, query `startAt`, `maxResults`, `id`; `SCREENS` — `getScreens`,
`screens`, query `startAt`, `maxResults`, `id`.

**`src/api/screens.rs`** (new): `tabs_from_json`, `fields_from_json` (ids
through `filter::id_of`: a tab id is a number on the wire), and the three
Cloud parsers for the wiring.

**Trait** `Screens`, added to the `JiraApi` bound in both places:

```rust
#[async_trait]
pub trait Screens: Send + Sync {
    /// Which screens the project uses, for which issue types and operations.
    async fn screen_wiring(&self, project: &str) -> Result<ScreenWiring>;
    /// One screen's tabs in order, each with its fields in order.
    async fn screen_tabs(&self, screen_id: &str) -> Result<Vec<ScreenTab>>;
    /// The fields that could be added to this screen.
    async fn screen_available_fields(&self, screen_id: &str) -> Result<Vec<ScreenField>>;
}
```

REST `screen_wiring`: by `self.deployment` — Data Center fetches the page and
calls `project_screens::parse`, an `Err(what)` becoming
`JiredError::unsupported_server` with the hint *"the project's settings page
did not answer as a 10.7.4's does"* and `what` as a detail; Cloud does the
three reads.

**Fixture**: `screens.json` in jired's normal form — the snapshot's three
members plus `"available": [{"id","name"}]`. `screen_wiring` builds from the
first two members and the screens' names; `screen_tabs` finds the screen;
missing file → the 403 that `scheme_refused` builds. The fixture client parses
no HTML.

`tests/fixtures/screens/datacenter/screens.json` (and `…/cloud/`, identical
but for the project): the scheme and two screen schemes of the `scheme.toml`
example; screen `10100` as its example file shows; screen `10101` *DC Bug
Create Screen* with one tab `10202` *Bug* holding `summary`, `description`,
`environment`; `available`: `labels` *Labels*, `customfield_10200`
*Reviewer*, `priority` *Priority*, `duedate` *Due Date*.

**Tests** (unit): parsers on both deployments' shapes; a tab id as a number
and as a string.

### M14.3 API: write

Commit: `feat(api): add, rename, move and delete a screen's tabs and fields`

Routes (WADL ids — checked): `ADD_SCREEN_TAB` `addTab`; `RENAME_SCREEN_TAB`
`renameTab`; `DELETE_SCREEN_TAB` `deleteTab`; `MOVE_SCREEN_TAB` `moveTab`
(`screens/{screenId}/tabs/{tabId}/move/{pos}`); `ADD_SCREEN_FIELD` `addField`;
`REMOVE_SCREEN_FIELD` `removeField`; `MOVE_SCREEN_FIELD` `moveField`. Methods
and paths as *The wire*.

`src/api/screens.rs`: one planned-`Call` function each, and

```rust
pub enum FieldPlace { First, After(String) }
```

Trait `Screens` gains `add_screen_tab(&self, screen_id, name) ->
Result<ScreenTab>` (the answer's id is needed), `rename_screen_tab`,
`delete_screen_tab`, `move_screen_tab(screen_id, tab_id, pos: usize)`,
`add_screen_field(screen_id, tab_id, field_id)`, `remove_screen_field`,
`move_screen_field(screen_id, tab_id, field_id, &FieldPlace)`.

Fixture: `record`, `applies`, rewrite `screens.json`. It enforces the server's
rules so tests can rely on them: a field already on the screen cannot be added
(`bad_request`); a field not in `available` and not on the screen cannot be
added; a duplicate tab name is refused; the last tab cannot be deleted;
deleting a tab drops its fields; a new tab gets its id from `next_id()`.
Adding a field removes it from `available`; removing one puts it back.

Tests: each call's method, path and body; the fixture's refusals.

### M14.4 The file formats

Commit: `feat(doc): admin/screens — a screen's tabs and fields, and the read-only scheme`

`src/doc/screens.rs`:

```rust
pub const DIR: &str = "admin/screens";
pub const SCHEME_FILE: &str = "admin/screens/scheme.toml";
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenDoc { pub id: String, pub name: String, pub tabs: Vec<TabDoc> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabDoc { pub id: Option<String>, pub name: String, pub fields: Vec<String> }
impl ScreenDoc {
    pub fn parse(text: &str, file: &str) -> Result<Self>;       // structure only
    pub fn render(&self, field_names: &BTreeMap<String, String>) -> String;
}
/// One screen scheme as `scheme.toml` shows it. `create`, `edit` and `view`
/// are file stems (`10100 DC Default Issue Screen`), computed by the caller.
pub struct SchemeUseDoc { pub id: String, pub name: String, pub default: bool,
                          pub issue_types: Vec<String>,
                          pub create: String, pub edit: String, pub view: String }
/// The read-only wiring file. `scheme` is the issue type screen scheme's (id, name).
pub fn render_scheme(project: &str, scheme: (&str, &str), uses: &[SchemeUseDoc]) -> String;
/// `Some(id)` when the path is a screen's file: `admin/screens/<id> <anything>.toml`.
pub fn screen_id_of(arg: &str) -> Option<String>;
pub fn names_scheme_file(arg: &str) -> bool;
```

`doc` cannot name `api` (`tests/layering.rs`): `SchemeUseDoc` is `doc`'s own
plain struct, filled by `sync` from the model, and the file *name* of a screen
is computed in `sync` with `project::naming::sanitize` (`sync → project` is
allowed).

Tests: both examples render byte for byte; `parse(render(d)) == d`; every
structural error of *Validation* names what is wrong; a tab without `id`
parses as `None`; `screen_id_of` accepts `admin/screens/10100 X.toml`,
`./admin/screens/10100 X.toml`, an absolute path, and refuses `scheme.toml`,
`admin/roles.toml`, `admin/screens/notes.toml`.

### M14.5 The plan

Commit: `feat(sync): the fewest calls that turn one screen into another`

`src/sync/screen_files.rs`, pure code first. (Not `screens.rs`: `src/sync/
screen.rs` exists and is something else — the check that a field is on an
issue's edit screen — with a `Screen` enum of its own. In the new module the
model's type is always written `model::Screen`.)

```rust
pub enum ScreenOp { AddTab{name}, RenameTab{tab, name}, RemoveField{tab, field},
                    AddField{tab: TabRef, field}, MoveField{tab: TabRef, field, place: FieldPlace},
                    MoveTab{tab: TabRef, pos: usize}, DeleteTab{tab} }
pub enum TabRef { Id(String), New(String) }   // New = by name, until created
pub fn plan(current: &Screen, wanted: &ScreenDoc) -> Vec<ScreenOp>;
/// What a server holding `current` would hold after `ops` — the test oracle.
pub fn apply(current: &Screen, ops: &[ScreenOp]) -> Screen;
pub fn same(a: &Screen, b: &ScreenDoc) -> bool;
```

**Tests** — this is the commit where the algorithm is proved:

- one case per step of *The plan*, with the exact ops expected: a field
  inserted in the middle is one add and one move; a field moved down five
  places is **one** move; two fields swapped is one move; a reversed tab of
  four is three moves; a field moved from one tab to another is one remove,
  one add, and a move only if it is not last; a new tab with fields; a tab
  deleted after its field moved off;
- a property test without a new dependency: for a few hundred seeded random
  pairs (a small xorshift in the test) of current and wanted screens over the
  same field pool, `same(apply(cur, plan(cur, w)), w)` holds, and the number
  of `MoveField` ops in a tab never exceeds `len − longest_common_subsequence`;
- `plan(x, x)` is empty.

### M14.6 Setting, snapshots, fetch, pull

Commit: `feat(pull): a project pull writes its screens`

`admin.sync` accepts `screens`: add it to `ADMIN_FILES` and to the key's
`expected` text and doc, and change M12's
`config_add_refuses_an_admin_file_jired_does_not_know` to try `workflows`
instead. State accessors `project_screens` /
`set_project_screens` beside the roles'. `sync::screen_files::{enabled, refresh,
pull}` and the wiring into `fetch.rs`, `pull.rs`, `render/pull.rs`, the two
schemas — every place M12.6 touched, in the same order.

**Tests** (e2e; helper `screens_ws()` on `roles_ws()`'s pattern — copy the
fixture directory, `init`, then `jired config add admin.sync screens`):

1. `a_project_pull_writes_the_screens` — three files, byte for byte.
2. `screens_are_not_pulled_unless_asked_for`.
3. `an_account_that_may_not_read_screens_pulls_without_them`.
4. `re_pulling_unchanged_screens_rewrites_nothing` (compare mtimes or use the
   report: no `screens` entries, scheme `unchanged`).
5. `a_screen_changed_on_the_server_is_rewritten`.
6. `a_screen_edited_locally_is_kept`.
7. `a_screen_both_sides_changed_is_left_unsynced_and_theirs_takes_the_servers`
   — and `--strategy ours` keeps the file and makes it a plain local edit.
8. `a_screen_renamed_on_the_server_has_its_file_renamed`.
9. `a_screen_the_project_stopped_using_loses_its_file` — and keeps it, with a
   warning, when the file had edits.
10. `an_edited_scheme_file_is_overwritten_with_a_warning`.
11. `a_named_pull_and_a_dry_run_write_no_screens`.
12. `doctor_and_clean_leave_the_screens_alone`.
13. The `pull` and `fetch` documents validate.

### M14.7 Status and push

Commit: `feat(push): send a screen's tabs and fields, validated first`

`sync::screen_files::{validate, local, push}`; `StatusReport.project_screens`;
`PushOptions` gains `screens: FilePush` and `screen_files: Vec<String>` (ids;
empty = every dirty screen); `PushArgs::options()` partitions a fourth way
with `doc::screens::screen_id_of`, and refuses `names_scheme_file`;
`retry_stale` forces `Skip`; `PushReport.project_screens: Vec<IssueResult>`
(`key` = the file), in `all_results()` after the roles. Every refusal is a
failed `IssueResult`, never an `Err` — M9's rule. The two "nothing planned"
conditions (`cmd/push.rs` and `render_with` in `src/cli/render/push.rs`) also
require `project_screens` to be empty.

Schemas, in this commit: `project_screens` in `schemas/status.json` and
`schemas/push.json`, and in every schema that embeds the workspace state
(`grep -ln '"permission_scheme"' schemas/` finds them — do what M12.7 did for
`project_roles`). No schema forbids extra properties, so forgetting this
fails no test; it is still part of the change.

**Tests** (e2e; `journaled`, or `journaled_code` where the exit code is not
0 — tests 8–13 and 15):

1. `status_lists_a_screens_local_edits` — the `changes` lines.
2. `push_dry_run_shows_the_screen_calls_and_sends_nothing`.
3. `push_adds_a_field_where_the_file_puts_it` — journal: one POST
   `…/tabs/10200/fields` `{"fieldId":"labels"}`, one POST `…/fields/labels/move`
   `{"after":"summary"}`; the file afterwards has the comment `# Labels`;
   status clean.
4. `push_moves_a_field_with_one_call`.
5. `push_moves_a_field_to_another_tab`.
6. `push_creates_a_tab_and_fills_it` — the file gains the new tab's id.
7. `push_renames_reorders_and_deletes_tabs`.
8. `a_field_listed_twice_is_refused` — exit 2, empty journal.
9. `a_field_the_screen_cannot_take_is_refused` — exit 2, empty journal.
10. `a_renamed_screen_is_refused_and_says_where_to_rename_it`.
11. `a_screen_the_server_changed_is_refused_as_stale` — exit 5; `--force`
    then makes the server match the file.
12. `an_order_the_server_does_not_keep_is_exit_10` — `ignored.json` on the
    move.
13. `a_failed_call_skips_the_rest_and_leaves_the_file_dirty` — `faults.json`.
14. `naming_a_screen_file_pushes_only_that_screen` — with a second dirty
    screen, a dirty issue, dirty roles.
15. `naming_the_scheme_file_is_refused_as_read_only`.
16. `another_commands_push_never_sends_a_screen`.
17. The `status` and `push` documents validate.

### M14.8 Documentation, the check, the release when asked

Commit: `docs: screens as files`

`README.md` (a `### Screens` section: the files, `admin.sync`, what can be
edited and what is read-only, who can use it — Jira administration; on Data
Center the credential must be able to open the project's settings page);
`docs/specs/SPEC-0001-commands.md`; `docs/architecture.md` (the two keys, the page
read as the one non-REST read); `init_agents.rs` (a row for `admin/screens/`,
pinned-text tests); this file's Status; the rows in `PLAN-0019-instance-administration.md` §6 and
`docs/plans/README.md`.

Then `make ci`, and by hand against the fixtures: pull, edit a screen three
ways, `status`, `push -n`, `push`, `status`.

Release when the user asks: a **minor** bump.

## Part two — not ready

**Do not build this.** Its backlog entry:
[../../backlog/m14-part-two-screen-objects.md](../backlog/BACKLOG-0005-screen-objects.md). What it will hold, so part one leaves room for it:
`jired screen create|rename|delete`, screen schemes and issue type screen
schemes as objects, an editable `scheme.toml`. On Cloud all of it is REST
(`createScreen`, `updateScreen`, `deleteScreen`, `createScreenScheme`,
`updateScreenScheme`, `createIssueTypeScreenScheme`,
`appendMappingsForIssueTypeScreenScheme`,
`assignIssueTypeScreenSchemeToProject` …). On Data Center it is the admin
screens' forms (`AddFieldScreen.jspa` and its relatives), which need M10.6's
WebSudo handshake and form fields nobody has recorded yet.

It becomes ready when, in [PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md) §4, P-40
has an answer and P-42's write side has one — the probe's D-00 and F-01, F-03,
F-04, F-05, all of which need a throwaway Data Center and the administrator's
password. On an instance that keeps no session for a stored credential — the
probed one, with two-step verification on — it also needs M17's browser
session before a single form can be posted. Then this section is replaced by tasks in the form of part one's,
written by whoever ran the probe, from the recorded forms.

## Traps, collected

- **`scheme.toml` is never parsed and never pushed.**
- **The page parser matches markup, so it fails loudly**: anything unexpected
  is an error and the screens are `unavailable` — never a half-read wiring.
- **The issue type's `Default` lozenge is not the scheme's.**
- **A field lives on one tab of a screen.** Moving it between tabs is a remove
  then an add; the plan's order (step 3 before step 4) is what makes the add
  legal.
- **A new tab has no id until the server answers.** Ops on it are by name
  until then; after the push the file is rewritten with the id.
- **The base is per screen.** Settling one screen must not mark the others
  synced.
- **Stale is judged per screen**, against the live read of that screen — not
  against the remote snapshot, which is as old as the last fetch.
- **Nothing here needs a secure administrator session.** If a read lands on
  the WebSudo prompt, report `unavailable`; do not answer the prompt (that is
  M10.6, and a password jired may not have).
- **The shared fixtures must not gain `screens.json`.**
- **The fixture's `next_id` starts from the issues and filters on record**, in
  every process: two commands that each create a tab would hand out the same
  id. No test here does that; if one is added, seed `next_id` from the tab ids
  in `screens.json` too.
- **No real names**: the fixture page is written by hand from the skeleton
  above, never copied from a saved page of a real instance.
