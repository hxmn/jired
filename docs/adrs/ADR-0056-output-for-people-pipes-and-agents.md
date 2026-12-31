# ADR-0056: One command serves a person, a pipe and an agent

**Status:** accepted

## Context

The same command is read on a terminal, cut by a script, and parsed by an agent with `--json`. What helps one can break another.

## Decision

Text goes through `Out::say`, the result document through `Out::emit`. Stdout under `--json` holds one document. Tables are aligned for people, and tab-separated when `--columns` output is piped.

## Consequences

Documents:

- `schema::run` and `init_agents::write_files` both say and emit. `say` is silent under `--json`, so printing only with it gave zero bytes and exit 0.
- `push::run` emits the whole plan with `cancelled` added. A document with only `cancelled` and `planned` lacked fields `jired/push/1` requires.
- `stage::finish` puts the unsent issues in the document. An agent reading `--json` never saw the hint on stderr, took `"pushed": false` for a detail, and believed the issues had moved. A dry run or an undone edit leaves nothing waiting.
- `transition::run` without a target puts the options in the error, not in a second document.
- `prompt` writes to stderr.
- `version::run` includes the changelog only when asked: every agent would pay for it in every document.
- `pull::run` exits with a conflict code for conflicts, and with a generic failure when an issue could not be converted. Exit 0 would say the workspace is level with the server.
- `init_agents::write_files` prints with `out.say`, not `println!`. A closed pipe (`--print | head`) must end the run, not panic.

Tables:

- Cells are padded before they are painted. Escape codes count towards a format width and push the next columns out of line.
- Widths count characters. A Cyrillic name has about twice as many bytes as characters, and a byte width pads it wrongly.
- `list_issues::layout` replaces tabs and newlines inside a cell, which would forge a column. An empty cell keeps its place in a pipe, so a field can be addressed by number. Trailing spaces are trimmed on a terminal.
- `list_issues::run` prints "no issue matches" only on a terminal. In a pipe it would be a data row. `--keys` prints nothing but keys, for `xargs`.
- An issue file that does not parse is skipped by `list` and `report issues`. `doctor` reports it.

History and reports:

- `log::field_history` applies the limit before `--reverse`. A limit means the most recent N.
- `log::timeline` dates a worklog by when it was booked. Time booked this morning for last Tuesday happened this morning. `report time` reads it the other way round.
- `log::prose_diff` ends both texts with a newline. Otherwise appending a paragraph is reported as an edit to the one above.
- `log::run` sorts by time. Ties are broken by comparing entry ids as text, which is not numeric order when the ids differ in length.
- `log::render` says when history exists outside the window. "Nothing recorded" would read as jired having lost it.
- An issue's current sprint is the last entry of `sprint:`. The earlier ones are history.
- `report::time` learns names from base and then from remote, so the newer copy wins. `lookup::doc`, `log` and `users` prefer remote for the same reason.
- `report::time` emits its document whether it drew the screen or the table, always for the window the command line asked for.

Tests and code layout:

- Tests in `log` do not force the colour mode. It is process-global, and changing it makes tests that run beside them flaky.
- `pull` implements `ValueEnum` for the engine's `Strategy` by hand, so the engine carries no clap.
