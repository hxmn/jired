# ADR-0047: Refuse before anything is sent, and lose no local work
**Status:** accepted
## Context
A refusal from the server arrives after part of a push has gone out. A clean dry run is what makes a push worth trusting, so a problem jired can know about has to show there. A command that guesses, or that deletes a file the server has never seen, costs work that cannot be recovered.
## Decision
What can be checked locally or read first is checked at plan time, and `--dry-run` reports the same refusal. A refused command sends nothing and leaves files as they were. A question that cannot be asked is an error, never a default.
## Consequences
- `sync::screen::refusal` names the field as the workspace knows it, and falls back to the field id. The fixture's `/field` lists no system fields, so the id `priority` is the expected name there: that is the fallback working, not a failed mapping. Pinned by `a_field_the_edit_screen_lacks_is_refused_before_the_server_sees_it`.
- An unknown link direction, version or sprint is refused at plan time, on a create as well as an update. An issue with an unknown sprint used to be created in the backlog. Pinned by `an_unknown_link_direction_is_refused_at_plan_time`, `an_unknown_version_is_refused_at_plan_time` and `create_resolves_its_sprint_and_a_dry_run_leaves_nothing`.
- A sub-task's sprint, a lost parent and a parent in another project are refused in the dry run too, with the edit still in the file. Pinned by `a_sub_task_cannot_be_moved_into_a_sprint_of_its_own` and `a_sub_task_cannot_lose_its_parent_or_change_project`.
- A re-parent that needs a web page is not planned under a token that cannot open one. Least of all is it sent as the `PUT` Jira accepts and ignores. `cli::cmd::parent::warn_about_the_credential` stays quiet for a standard issue: its parent is an ordinary field update the same token sends, and a needless warning teaches people to ignore it. Pinned by `a_move_needing_a_web_page_is_refused_under_a_token_that_cannot_open_one` and `parent_warns_when_the_credential_cannot_reach_the_wizard`.
- `cli::cmd::edit` resolves its issue before it decides it needs a terminal. The missing-terminal error therefore names the key, which is how the test proves each spelling was found. Pinned by `an_issue_is_found_by_key_in_any_case_or_by_its_file_name`.
- `--interactive` with no terminal is refused. Creating something from the defaults would be the wrong way to settle it. Pinned by `the_create_form_is_refused_rather_than_skipped_when_it_cannot_be_shown`.
- A bare number is refused as a duration, because reading it as minutes depends on an instance setting. Pinned by `a_duration_that_is_not_one_is_refused_before_anything_is_written`.
- A dry run of a staging command restores what the file held before, including an edit already waiting there. Pinned by `a_dry_run_of_a_staging_command_leaves_the_files_as_they_were`.
- `resolve --done` refuses a file with markers: pushing markers into the issue would be worse than the conflict. Pinned by `resolve_done_refuses_a_file_that_still_has_markers`.
- `clean` keeps an orphan with unpushed edits unless `--force` is given, because the server has never seen that work. Pinned by `clean_keeps_an_orphan_that_still_holds_unpushed_edits`.
- `attachments prune` keeps a file edited after its upload, since the server has other bytes, and a staged file, since the folder holds its only copy. In lazy mode a pruned file leaves a stub. Pinned by `prune_frees_only_what_the_server_certainly_has`.
- `sync::attachments::pending_uploads` never takes a copy jired downloaded for the user's file. Between a fetch and the pull that copy is still on disk after Jira deleted the attachment. Pinned by `an_attachment_deleted_in_jira_is_not_uploaded_back`.
- An unsupported server is refused before a credential or workspace is written. Pinned by `a_data_center_below_ten_is_refused_before_anything_is_stored`.
