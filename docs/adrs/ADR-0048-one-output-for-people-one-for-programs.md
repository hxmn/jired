# ADR-0048: Printed output serves the reader, JSON keeps the whole record
**Status:** accepted
## Context
The same command is read by a person at a terminal, by a pipe, and by an agent. Layout, local time and shortening help the first and break the others.
## Decision
JSON carries every event and value, with times in UTC. Printed output may group, align, shorten and use the reader's zone. Off a terminal a row is a record with a tab between fields.
## Consequences
- `cli::cmd::log` pads the time column to the longest heading. A shorter heading is therefore followed by a varying number of spaces, and the test matches the row in pieces. Pinned by `log_gives_one_hand_on_one_issue_a_single_heading`.
- Neighbouring events by one person on one issue share a heading. A span within a day prints the date once, and a longer one prints it at both ends. JSON stays one entry per event. Pinned by the same test.
- A blank line in a description diff must not read as a gap between blocks. Pinned by `log_entries_are_separated_by_a_blank_line_and_nothing_else_is`.
- Printed text diffs are a rendering: JSON keeps both texts whole. Pinned by `log_diffs_a_text_field_and_leaves_short_changes_alone`.
- History that is older than the window asked for is said to exist, so it is not read as an empty changelog. Pinned by `log_takes_a_span_as_a_limit`.
- Printed permissions are padded to the longest one listed. In the test that is `MANAGE_SPRINTS_PERMISSION`, 25 characters. Pinned by `status_lists_the_schemes_local_edits`.
- `list --columns` puts one tab at each boundary with no padding off a terminal, so a field can be addressed by number. It prints the name out of `@[Name](id)` and the current sprint; JSON keeps the id and the sprint history. An unknown column is refused rather than left out quietly. Pinned by `list_columns_pick_the_fields_and_tab_separate_them_off_a_terminal` and `list_reports_the_sprint_history_the_file_carries`.
- `style` lets `--color always` outrank `NO_COLOR`: the variable is a standing preference, the flag was just typed. Under `auto` a pipe stays plain, so tests for colour ask for `always`. Pinned by `colour_is_on_by_default_and_can_be_turned_off_either_way`.
- `--quiet` keeps warnings and `--silent` drops them. A failure keeps its message and exit code under `--silent`. Pinned by `silent_says_nothing_unless_the_command_fails`.
- `version --json` leaves the changelog null unless `--changelog` is given, so agents that never read it do not pay for it. Pinned by `the_binary_carries_the_changelog_it_was_built_from`.
- `--json-compact` drops nulls and empties but keeps `false`, which is a value. Pinned by `json_compact_drops_nulls_and_empties`.
