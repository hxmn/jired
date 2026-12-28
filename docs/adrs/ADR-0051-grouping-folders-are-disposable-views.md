# ADR-0051: Grouping folders are disposable views with one meaningful gesture
**Status:** accepted
## Context
`by-parent/`, `sprints/` and `boards/` hold links to issue files. They are built from `state.db`, so they can be thrown away. A link can be a symlink, a hard link or a stub file, depending on the file system.
## Decision
`sync::group::regroup` rebuilds the folders and removes groups that no longer apply. The only thing read back from them is a card moved between two board columns, which stages a transition (ADR-0004).
## Consequences
- `sync::group::made_by_jired` recognises a left-over copy as jired's own. Rewriting an issue file breaks its hard link, and the group folder is left holding the old file as a plain copy. The test writes such a copy and expects the stale group to go. Pinned by `regroup_clears_a_stale_group_rather_than_leaving_it`.
- Links under the grouping folders are never counted as issues, and a second pull finds nothing to do. Pinned by `grouping_folders_are_never_mistaken_for_issues`.
- A stub is readable by a person in any editor, not only resolvable by jired. Pinned by `stub_mode_produces_followable_files_where_links_are_unavailable`.
- A moved card leaves the issue file untouched, so only the board folders reveal it. `push --dry-run` lists it, so nothing happens unannounced. Pinned by `dragging_a_card_between_columns_stages_a_transition`.
- A status edited in the file wins over a board move, as the more explicit statement. Pinned by `an_explicit_status_edit_wins_over_a_board_move`.
- A link dropped in a folder that is not a column of the board stages nothing and says so. Silence would leave the user believing the card had moved. Pinned by `a_card_dropped_somewhere_that_is_not_a_column_says_so`.
- Two boards with one name get a folder each, and a card appears only on a board that maps its status. Pinned by `two_boards_with_one_name_stage_nothing_after_a_pull`.
- A push that moves an issue rebuilds the folders at once, including for a future sprint, where the next sprint is planned. Pinned by `a_push_that_moves_an_issue_rebuilds_the_folder_it_moved_into`.
