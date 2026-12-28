# ADR-0045: A push is held to what the server did, not to what it answered
**Status:** accepted
## Context
Jira answers success to writes it does not make. A push can also stop part way. A result that says "done" for either hides lost work, and `--resume` can only finish what was recorded.
## Decision
After a push jired re-reads the issue. An operation the server accepted and did not apply fails the issue. The edit stays in the file, base does not advance, and the operation waits in the journal for `push --resume`.
## Consequences
- `sync::push::run` keeps the journal and leaves base alone when the server rejects an update. A rejected update leaves the same state as a crash, which is how the test simulates one. With the server healthy again, `--resume` completes the same work. Pinned by `an_interrupted_push_is_replayed_by_resume`.
- A failed operation still carries the request that was sent. A real push used to drop it. Pinned by `a_change_the_server_accepts_and_ignores_fails_the_push`.
- A refused assignee fails the push and stays in the file, since it was never sent anywhere that kept it. Pinned by `an_assignee_the_server_did_not_apply_fails_the_push`.
- A sprint on a new issue is set by the `move_sprint` operation, not by the create payload. The rewritten file showing the sprint is the evidence that the move landed. Pinned by `creating_an_issue_sends_every_field_the_file_carries`.
- When a follow-up to a create is swallowed (`sync::push::keep_unapplied`), the file is renamed to its real key and keeps the unapplied edit. `status` sees an ordinary edit, and `--resume` sends an update, not a second create. Pinned by `a_swallowed_follow_up_to_a_create_fails_the_issue_and_keeps_the_edit` and, for a checklist, `a_new_issues_checklist_the_server_refused_stays_in_its_file`.
- `sync::push::verify` does not count a link that another issue in the same push made. The test gives the first issue an edit of its own so that it is sent, and held to its file, before the second issue's link reaches it. Without that edit the failure is not reproduced. Pinned by `verify_does_not_count_a_link_another_issue_made_as_a_failure`.
- Unfinished work from an earlier push is a warning only for issues this push did not touch. An issue in `results` already says it, and must not be reported twice. Pinned by `push_warns_about_unfinished_work_it_did_not_touch`.
- One issue's failure is reported in its own result, not as an error of the whole run. Other issues in the push still go out. Exit code 6 means that lossy blocks were the only kind of failure. Pinned by `editing_a_read_only_region_blocks_the_push_with_exit_6` and `a_lossy_block_does_not_discard_the_rest_of_the_push`.
- `push --refresh-stale` keeps both changes when the incoming one is unrelated, and leaves a real conflict and the local edit alone. Pinned by `refresh_stale_retries_an_issue_whose_incoming_change_is_unrelated` and `refresh_stale_leaves_a_real_conflict_alone`.
