# SPEC-0016: clap, agent permission files, editors and Windows

Scope: tools other than Jira whose behaviour shapes the commands in `src/cli/cmd`.

## clap

- clap names an argument after its field. An argument with the id of a global one replaces the global definition in that subcommand.
- `--for-project` on `boards`, `issue-types` and `statuses` has the id `for_project`. With `project`, `boards --project` was refused.
- `transition --field` has the id `transition_field`. With `fields`, `transition --fields` was refused while every other command took it.

## Agent permission files

- Permission rules match literal text and do not know aliases. `init_agents::READ_ONLY` lists `jired st` beside `jired status`.
- Codex ignores a project's `.codex/` until the project is trusted. `init_agents::write_files` says so, because a rules file that silently does nothing is the likely first experience.

## Windows

- Windows does not delete a file that is open. The run lock is a file in `.jired/`, so `init::run` drops the context before it undoes a failed run.

## Editors

- `EDITOR` may hold arguments, such as `code -w`. `edit::external_editor` splits it on whitespace, and `edit::edit_in_editor` runs it through `sh`.
- `edit::external_editor` parses the file after the editor exits, so a stray edit is reported there and not by the next command.
