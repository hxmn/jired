# Markdown format & conversion spec

## File naming

- `KEY. Summary.md` with the issue number zero-padded to four digits,
  e.g. `PROJ-0142. Fix login flow.md`, so a directory listing sorts numerically.
  The padding is a filename convention only; the key stays `PROJ-142`.
- Sanitization: strip `/\:*?"<>|` and control chars, collapse whitespace, trim
  trailing dots/spaces (Windows), cap at 120 chars with `…`.
- Identity is the `KEY.` prefix (fallback: frontmatter `key`) — never the full name.
  Rename detection on pull/push matches by prefix so edits survive renames.
- Attachments live in a hidden sibling folder: `.PROJ-0142. Fix login flow/`;
  the folder rename tracks file renames.
- Grouping folders (`by-parent/`, `sprints/`, `boards/`) are visible and can never
  collide with dot-prefixed attachment folders (ADR-0013). Sprint/board name collisions
  disambiguate with ` (id)`.

## Example file — `PROJ-0142. Fix login flow.md`

````markdown
---
# frontmatter exactly as specified in architecture.md
---

# Fix login flow

## Description

Login fails when SSO is enabled. See PROJ-99 for background.

<!--jired:raw:r1a2b3-->
> ⚠️ **[jired: Jira panel (warning) — read-only]**
> Do not deploy before the cert rotation.
<!--/jired:raw:r1a2b3-->

Steps:

- [ ] Reproduce with SAML tenant
- [x] Capture HAR file

## Checklist

- [ ] `IN PROGRESS` Reproduce on staging
- [x] Confirm the SSO settings

## Children

- [ ] PROJ-143 Add integration test
- [x] PROJ-144 Update runbook

## Comments

### [c-10812] Jane Doe — 2026-08-15T10:32:00Z

Repro confirmed on staging. cc @[Ilya A](5b10a2…)

### [new]

Fixed by rotating the IdP cert — see attached HAR.

## Attachments

- [login-trace.har](.PROJ-0142. Fix login flow/login-trace.har) (2.1 MiB)
- [screenshot.png](.PROJ-0142. Fix login flow/screenshot.png) (184.0 KiB)
````

Fixed section order, parseable by heading: `# summary` → `## Description` →
`## Checklist` → `## Children` → `## Comments` → `## Worklogs` → `## Attachments`.
Frontmatter `summary` is the source of truth over the `#` heading (ADR-0006).

Rich text keeps its own headings at their own levels — Jira's `h2.` is `## ` in
the file too. Inside `## Description`, and inside a comment or a worklog body,
only one of the section names above ends the text; anywhere else a `## ` heading
opens a section. A level-2 heading of the text's own with one of those names is
written with a closing sequence, `## Attachments ##`: Markdown reads the same
heading, and the file reader does not take it for a section. The +2 demotion
this plan first called for was never built, and is not wanted: it cannot
represent h5 and h6, and without it a file reads as the issue does.

## Conversion pipeline

`ADF ⇄ JiredAst ⇄ Markdown ⇄ JiredAst ⇄ wiki` — one internal AST (ADR-0025).

Bidirectionally supported: paragraphs; headings 1–6, at their own levels; bold/italic/strike/code/links;
bullet/ordered lists; task lists (ADF `taskList`; wiki has none → lossy); code
blocks with language; blockquotes; GFM tables; rules; mentions `@[Name](id)`
(accountId on Cloud, username on DC); bare issue keys ⇄ Jira issue links. An
ADF `emoji` node is a read-only region. A node of a known type that carries
what the AST cannot hold is read-only too: a paragraph or heading with
alignment or indentation, a table with merged or coloured cells, a header
column, numbered rows, or a cell holding more than one paragraph. Left out on
purpose, and reset by an edit: `localId`, a table's layout and width, and its
column widths. A task list read back from Markdown gets a `localId` derived
from its content, since ADF requires one.

On Data Center a `{code}` that names no language is read as Java, as Jira draws
it, and goes back as `{code:java}`; `{noformat}` is a fence with none. A
`{code}` with any parameter but the language, an inline `{code}`, a table with
a row of mixed header and plain cells or a cell over several lines, and any
block that the writer would give back meaning something else, are read-only
regions.

Wiki markup marks a span inside a word with braced delimiters, `a{*}b{*}c`,
because a bare `*` there is text; Jira's editor writes that form wherever a mark
touches a letter, and pads a code span the same way with `{}`, an empty token
its renderer drops: `run{{{}make build{}}}`. Both are read as the mark or the
code, and written back in that form where a bare delimiter would not pair.

## Lossy-region mechanism (the invariant)

Any node with no faithful Markdown form (panel, expand, media, layout, macro,
unknown) is stored **verbatim** in `state.db.raw_block` and rendered between
`<!--jired:raw:ID-->` … `<!--/jired:raw:ID-->` markers containing an approximate,
read-only rendering. The rendering opens with a label naming the node and its
read-only status — `**[jired: Jira panel (warning) — read-only]**`,
`**[jired: media login-trace.png — read-only]**`, `**[jired: <type> — read-only]**`
for anything unrecognised (`src/convert/adf.rs`); wiki markup uses the same shape
with the panel's own title, `**[jired: Jira panel "Warning" — read-only]**`
(`src/convert/wiki.rs`). What to do about it belongs in the error message, not in
every block.

- On push, the region is reassembled **from `raw_block.node_json`, never from the
  file text** — an untouched region pushes back byte-identical *by construction*.
- The between-marker text is compared, line endings aside, with the rendering
  stored in `raw_block.approx_md`; if it differs at push time →
  exit 6 unless `--allow-lossy` (then best-effort conversion, raw block dropped,
  loss diff shown in `--dry-run`).
- Deleted marker pair = node deletion, also gated by `--allow-lossy`.
- `jired.lossy: true` in frontmatter whenever a file contains ≥1 raw block.

Worked example: the warning panel above survives ten pull/push cycles byte-identical;
editing text inside it makes `push` fail with
`{"code":6,"details":{"issue":"PROJ-142","regions":["r1a2b3"],"node_types":["panel"]}}`.

## Comments

- `### [c-ID] Author — timestamp` per comment; body edit → comment update on push
  (permission failure surfaces the server error without aborting other ops).
- New comment: `### [new] optional-note`; heading rewritten with the real ID after push.
- Deletion requires `--allow-comment-delete`; otherwise a deleted section is
  restored on pull and push warns.
- Inline (not sidecar) chosen (ADR-0002): one issue = one file is the agent-usability
  contract; a sidecar doubles rename tracking and splits context.

## Checklists (three cases)

| Case | Behavior |
|---|---|
| (a) Subtasks | Rendered `- [ ] KEY Title` under `## Children` — they are issues of their own, not lines of a list. Checking a box maps to the configured done-transition — **off** until `children.done_transition` is set (ADR-0012). A sub-task's title here is not sent — rename it in its own file; new unprefixed lines are meant to create subtasks — until push can, it refuses the issue (exit 2, the line named, `jired create --parent` as the hint) and the line stays in the file. |
| (b) ADF task lists in description (Cloud) | Round-trip in place as GFM task lists; checked state pushes. |
| (c) Plugin checklists (Smart Checklist and the like) | Fields found by display name (`Checklist`, `Checklist Text`, `Checklist Progress`), parsed by `api::checklist` from whichever form the server sends — the Data Center `toString()` dump, the plugin's text syntax, or JSON — and rendered read-only under `## Checklist` as `- [ ] `STATUS` Title`. The fields stay out of `custom:`; an edit to the section is warned about by push, never sent. |

## Attachments

- `attachments.mode` decides what a pull leaves in the dot-folder.
  `lazy`, the default (ADR-0005): metadata stubs (`<name>.jiredstub` JSON) until
  `jired attachments pull`; eager auto-download only ≤ `attachments.auto_download_max`
  (default 256 KiB). `attachless` (ADR-0028): no download, no stub, no folder;
  `jired attachments list` reports the metadata and `attachments pull ISSUE
  [--name FILE]` fetches on request.
- Each `## Attachments` line is the name, the link into the dot-folder and the
  size — nothing about whether the content is here — so the file is the same
  bytes in both modes, and a link or embedded image may point at content not
  yet fetched.
- New files placed in the dot-folder are uploaded on push; upload cap
  `attachments.max_upload` (default 50 MiB, server limit re-checked).
- MIME from the file extension (`mime_guess`); a download is checked against
  the size the server gave, and its sha256 recorded for `prune`.
- `## Attachments` section is auto-maintained (regenerated on pull/push).
- jired's own copy of an attachment the server dropped — downloaded, or
  uploaded and recorded by hash — is removed by the next pull rather than
  offered for upload; a copy that was changed is kept and offered.
  `jired attachments prune` frees content that hashes to what jired fetched or
  sent.
