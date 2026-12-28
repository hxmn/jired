# ADR-0058: `doctor` surveys first, and never turns a repair into an edit

**Status:** accepted

## Context

`doctor` renames files, rewrites config and moves credentials. Someone who runs it to find out what is wrong should see the list first. A repair that touches issue files can also lose edits or look like one.

## Decision

`doctor` runs every check dry, asks, then runs them again to repair. A script or `--yes` is not asked. The checks run in a fixed order. A repair keeps an issue that was in sync in sync, and leaves anything a person may have written.

## Consequences

Starting:

- `doctor::run` and `config path` open the config leniently. A file that does not parse is what they are asked about; refusing to start locked people out.
- A bad `attachments.mode` is one finding in `check_attachments`, so the other checks still run.
- `doctor::run_across` reads the state of the agent docs before it runs the workspaces' own doctors. Their `agents` check repairs exactly that, and nothing would be left to report.

Order in `doctor::collect`:

- `check_sections` and `check_custom_fields` run before anything is renamed, because they rewrite files where they stand.
- `check_filenames` passes its final names to `check_state_paths`. Reading the disk instead, a dry run would report the two repairs undoing each other.
- A rename also rebuilds the grouping folders, whose links go by file name.

File names, in `check_filenames`:

- A file whose `key:` disagrees with its name about which issue it is was edited by hand. Following it renamed the file into another issue's name and pointed that issue's row at it.
- A file of an unfinished create is left for the push that finishes it. A rename here lost it its row.

Contents:

- `check_sections` moves lines from an old `## Checklist` to the children section. Before the split, those lines were subtasks.
- It fills the worklogs from the snapshot only when the heading is missing. A file that has it may hold time that is not pushed yet.
- Without a readable account there is no snapshot. That costs the checklist and the worklogs, not the move.
- `check_custom_fields` drops ignored fields, and fields with a place of their own, even from an edited file. Neither is an entry a person wrote for push to send.
- After rewriting a file that was in sync, `doctor` records the new hash as base's. Only the shape changed, not the issue.
- `config add` and `config remove` on `ignored_custom_fields` rewrite the issue files at once. Push misreads a file that disagrees with the list. A global change can only tell the user to run `doctor` in each workspace.
- `check_attachments` removes a dot-folder only if it removed a stub from it. A folder the user made is theirs.
- `check_config` moves settings that were renamed. Left alone, one reads as configured and does nothing.
