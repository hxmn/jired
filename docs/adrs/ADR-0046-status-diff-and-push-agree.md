# ADR-0046: `status`, `diff` and `push` agree on what an edit is
**Status:** accepted
## Context
The three commands answer one question about one working copy. When they differ, the user cannot tell which is wrong. The differences came from changes nobody made: a newer renderer, history the server owns, text a line-based section cannot hold.
## Decision
An edit is something a person changed and a push can act on. A file whose bytes are what jired last wrote holds no edit, however base renders today. What jired writes itself is a sync, not an edit.
## Consequences
- `sync::diff::run` trusts the recorded content hash first. The test ignores a field by hand in `config.toml`, without `doctor`, because `config add` and `doctor` would rewrite the file and remove the drift: base must render without the field while the file still carries it. A real edit to the same file still shows. Pinned by `an_untouched_file_diffs_clean_however_base_renders_today`.
- Staging one field in a file an older jired wrote sends only that field, and leaves the file in today's rendering, so its read-only regions resolve against the store. A dry run on it puts back a clean file. Pinned by `staging_a_field_in_an_old_rendering_stages_only_the_field`.
- Earlier sprints are the server's record. A file that names only the current sprint, as files did before jired kept the whole list, is not an edit. Beside a real change the sprint row is shown, marked, and left out of the counts, and the push plan matches. Pinned by `diff_leaves_out_sprint_history_it_could_never_push`.
- A sub-task summary that ends in a space is not a change to its parent. The parent's `## Children` list is kept in step with the sub-task's own summary, so the test sets the space on both issues, as Jira holds it. Pinned by `a_child_summary_ending_in_a_space_is_not_a_change`.
- Edited comments and edited read-only regions inside comments show in `status` as they do in `push`. Pinned by `editing_a_comment_already_on_the_server_is_reported_as_dirty` and `editing_a_region_inside_a_comment_blocks_the_push_too`.
- A checklist edit is unpushed work and `status` says so. It used to call the file clean, when push could do nothing about it. Pinned by `a_checklist_edit_is_pushed_as_the_plugins_own_syntax`.
- A card moved on a board shows in `diff` as well as in `status`. Pinned by `dragging_a_card_between_columns_stages_a_transition`.
- An edited `key:` gives exactly one warning. A rendered copy of the same warning once came back as a second entry (F-039), so the count is asserted. Pinned by `an_edited_key_is_refused_and_doctor_does_not_follow_it`.
- A field `diff` calls a change and `push` cannot send is a warning, not silence. Pinned by `a_field_push_cannot_send_is_warned_about_rather_than_dropped`.
- Listing a new sub-task under its parent is a sync: nothing to push, nothing to pull, and the next pull leaves the file alone. Pinned by `a_pushed_sub_task_is_listed_under_its_parent_at_once`.
- `sync::reset` drops the local edit and its conflict, and restores the file name as well as the content. The test renames the file because `jired edit` renames on save. An issue the server has moved on stays `behind`: catching up is a pull's work. Pinned by `reset_puts_an_edited_file_back_and_leaves_the_workspace_clean` and `reset_clears_the_conflict_the_dropped_edit_caused`.
- A conflict settled with `resolve --theirs` is listed as decided by the pull it ran, not as still standing. Pinned by `resolve_theirs_takes_the_server_value_and_clears_the_conflict`.
