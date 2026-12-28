# M4 — Grouping & TUI (size: M)

**Goal:** parent/sprint/board grouping folders regenerable from `state.db` on all
three OSes (with Windows fallback), board moves staged as transitions, and the
interactive TUI screens.

Depends on: M3 complete.

## Status

Grouping is delivered: `by-parent/`, `sprints/` and `boards/` are rebuilt from
`state.db` on every pull and by `doctor --regroup`, links degrade
symlink → hard link → stub, and dragging a card between board columns stages a
transition that `status` and `push --dry-run` both account for.

The TUI framework (M4.6) is built — a component kit of text input, form field,
filtered list and confirm dialog, all state machines the `TestBackend` drives
without a terminal, under a shared form controller (`src/tui/controller.rs`).
Screens on it: the `create` and `edit` forms, the issue picker (`edit`,
`comment`, `open`), `logwork`, `sprint create`, `watch` and `report time`
(`src/tui/`). `init` is a line-based wizard, and `push` confirms with a
line-based plan. Not built: the project/board/sprint pickers, the full-screen
pull and push previews, the conflict resolver and the diff pane. Every command
works non-interactively, so nothing is blocked on them. Nothing verifies the
Windows paths since the CI matrix went in 0.39.22. Checked against 0.45.2.

## Acceptance criteria

- [x] `jired doctor --regroup` reconstructs all grouping links from `state.db`
- [ ] Verified on macOS and Windows, and without symlink privilege (needs CI to run)
- [x] Moving a board symlink between column folders stages a transition visible in `status` and `push --dry-run` (ADR-0004)
- [ ] `init` wizard, pickers, pull/push previews, and conflict resolver work interactively and degrade per spec in `--no-input`
- [x] The `create` form works interactively and degrades to line prompts, then to exit 7
- [x] TUI writes nothing to stdout (stdout reserved for `--json`)

## Tasks

### M4.1 Link abstraction (projector)
- [x] `links.mode = auto|symlink|hardlink|stub` config; auto: symlink → hardlink (same volume) → stub
- [x] Stub format: `.md` with `link:` frontmatter + relative path line
- [x] Windows falls back automatically when a symlink is refused (auto mode tries the next kind rather than reporting the error)
- [ ] `\\?\` long-path handling
- [x] All link artifacts tracked in projector so they are never treated as issues
- **Done when:** all three modes pass the same behavior suite; Windows CI runs both privilege states.

### M4.2 Parent/child grouping
- [x] `by-parent/<Parent file name>/` folders with links to children (epics + subtasks)
- [x] Updated on pull; parent rename tracks folder rename
- **Done when:** epic hierarchy from fixtures projects correctly and regenerates via `--regroup`.

### M4.3 Sprint grouping
- [x] `sprints/<Sprint Name>/` links; closed sprints skipped by default (`sprints.include_closed`)
- [x] Name-collision disambiguation with ` (id)`
- **Done when:** sprint fixture set projects and respects the closed-sprint default.

### M4.4 Board grouping + move staging (ADR-0004)
- [x] `boards/<Board>/<Column>/` links from board config + issue status
- [x] Detect link moved between column folders → stage transition (resolved via status-mapping of target column)
- [x] Staged move shown in `status` and `push --dry-run`; ambiguous column→status mapping → warning, move ignored
- **Done when:** move-detection E2E passes and push applies the staged transition.

### M4.5 `doctor --regroup` + orphan link handling
- [x] Full regeneration of all grouping trees from `state.db` (groups are never source of truth)
- [x] Dangling links (target renamed/removed) repaired or removed
- **Done when:** deleting all grouping folders + `doctor --regroup` restores them byte-for-byte.

### M4.6 TUI framework
- [x] Shared ratatui component kit: list+fuzzy filter, form, confirm dialog; keys arrows/tab, `enter`, `esc`, `f1`
- [ ] Diff pane (waits for the first screen that shows a diff)
- [x] Prompt widget as the last rung of the config resolver (exit 7 in `--no-input`)
- [x] All TUI output on the alternate screen / stderr; stdout untouched
- **Done when:** component kit has smoke tests via `ratatui` TestBackend.

### M4.7 TUI screens
- [x] New-issue form: summary, type, priority, labels, parent, project, description, with the workspace's own values as options
- [x] Assignee autocompletes to the mention as a name is typed, and refuses to save one that matches nobody; the sprint field is a ticked list of every sprint the workspace knows — running, queued, then closed newest first, each row saying which — and the backlog
- [x] Edit-issue form (`jired edit KEY`): the fields a push can send, loaded from the file, marked as they move, written back as a normal local edit; `$EDITOR` on the file where a full-screen terminal is unavailable
- [x] Init wizard: url → deployment and credential inferred → verify → project picker (line-based rather than full-screen; see M1.13)
- [x] Issue picker: `edit`, `comment` and `open` with no key search by subsequence over key and summary, on a table of key/summary/status/priority/assignee/reporter/updated/created/viewed. `^s` sorts by the next column, `^r` reverses, `^f` narrows to a status or a status category; the sort and the filter persist as `ui.issues.sort`/`ui.issues.filter`. `edit` and `comment` see the working copy, `open` every snapshot
- [ ] Project/board/sprint pickers (shared with `list --pick` flows and `assign` user picker)
- [ ] Pull preview: issue tree with changed fields; accept/abort
- [ ] Push preview: op list with per-op diff; confirm (requires `--yes` when non-interactive) — line-based today: `push` prints the plan and asks (`--show-body` for the text), and a non-interactive run skips the question rather than requiring `--yes`
- [ ] Conflict resolver: conflict list → per-field ours/theirs, `e` → `$EDITOR` for body
- [ ] Each screen's `--no-input` degradation matches the spec table — true of the forms that exist (`tests/interactive.rs`)
- **Done when:** wizard-driven init on a clean machine reaches a working pull; degradation tests pass.
