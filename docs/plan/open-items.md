# Open items

Work that a finished, archived milestone or the 2026-12-01 Cloud campaign
left undone, and that nothing blocks: each item can be picked up today. Work
that waits on a person or a live server is in
[../backlog/](../backlog/README.md); a milestone still under way keeps its
own list in [milestones/](milestones/).

Each item names where it came from. When one is done, take it out of this
file in the same commit; when one is dropped, take it out and say why in the
commit message. Checked against 0.45.2.

## Sync and push

- **Field conflicts are not written into the file.** Under `--strategy
  merge` a field both sides changed keeps the local value, and the conflict
  lives only in `state.db`, where `resolve --list` shows it
  (`src/sync/merge.rs`); body hunks are the only thing that gets markers.
  The plan was a `field: {ours, theirs}  # jired-conflict` form in the
  frontmatter. Either build it or settle on what ships.
  *From M2.5 and Cloud finding F-026.*
- **A `#` heading that disagrees with `summary:` goes unremarked.** D6 makes
  the frontmatter the source of truth; the warning that the heading was
  edited instead was never built. *From M2.3.*
- **A `NEW-` issue named by another file.** Push creates every `NEW-` issue
  before touching existing ones, but nothing orders one `NEW-` issue
  against another, and neither `push` nor `State::rekey_issue` rewrites a
  `NEW-` key that another file holds as its `parent:` or `epic:`. No test
  covers an epic and its child created in one push. *From M2.8 and M3.5's
  "Done when".*
- **`pull --force` says more than it does.** Its help reads "Overwrite local
  changes with remote state", but it is `--strategy theirs`, which settles
  conflicts for the server and keeps every change only the file made
  (`src/cli/cmd/pull.rs`, `src/sync/merge.rs`). Reword the help, or make it
  mean what it says. *Found checking sync-algorithm.md, 2026-12-05.*
- **`diff --remote` and `diff --against remote` have no end-to-end test.**
  *From M2.6.*

## Contract

- **`JIRED_NO_TUI` is not in `config::keys::ENV_ONLY`**, the list that feeds
  the help text and the agent docs, though `src/tui/mod.rs` reads it. Add it,
  with the test that keeps the list honest. *Found checking commands.md,
  2026-12-05.*

## Release

- **No man page.** `clap_mangen` could render one from the same definitions
  completions come from. *From M5.6.*

## The Cloud campaign's minor findings

The campaign ([archive/cloud-run-2026-12-01-findings.md](archive/cloud-run-2026-12-01-findings.md))
graded these S3. No commit since names them; F-020 and F-035 are confirmed
still present in 0.45.2, the rest are unchecked since the run. (Its runbook
finding, F-005, is answered in [cloud-live-test.md](cloud-live-test.md).)

| Finding | What |
|---|---|
| F-006 | A custom datetime is written in the profile's zone while `created`/`updated` are UTC |
| F-007 | `boards/<board>/` lists every workspace issue, whatever the board's filter |
| F-008 | `list` sorts keys as text: PROJ-1, PROJ-10, PROJ-2 |
| F-009 | Empty service-desk custom fields on every issue; deleting the line sends a clear |
| F-013 | An unknown priority is not checked at plan time (exit 1 generic); an unknown component is created by Cloud |
| F-018 | `sprint add` on a sub-task stages a change push then silently plans nothing for |
| F-020 | Staging commands with `--dry-run` report `"pushed": true` (`src/cli/cmd/stage.rs`) |
| F-023 | A nested bullet list comes back loose (blank lines between levels) |
| F-025 | A filter share Cloud drops or refuses is not reported as such |
| F-027 | `clean --dry-run --force` still keeps dirty orphans |
| F-028 | Pushing to an issue deleted on the server: exit 2 `usage`, a query string in the message, a pending op that `--resume` retries forever |
| F-030 | Read-only regions that hide their content: decisions, complex tables, emoji, dates, smart links, marked text |
| F-031 | Editing one paragraph rewrites the whole description (table `colwidth`, mark order) |
| F-032 | An exit-6 push result drops the `regions`/`node_types` details; `--allow-lossy` pushes jired's own label into Jira |
| F-033 | Files the lazy pull downloads get no sha256, so `attachments prune` keeps them as unverified |
| F-034 | After `reset` of an attachment-only change, `status` still lists the issue dirty |
| F-035 | The network-error hint promises a connectivity check `doctor` does not make (`src/api/http.rs`) |
| F-036 | A full pull asks for each issue's remote links one request at a time |
| F-037 | `jired-record` writes 7 of the ~30 files the fixture client reads, and scrubs the project key as a person (M7.4 needs it fixed) |
| F-038 | Cancelling `create -i` or `sprint create -i` exits 1 `generic` |
