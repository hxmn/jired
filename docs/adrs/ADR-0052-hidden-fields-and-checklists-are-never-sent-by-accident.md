# ADR-0052: A field missing from a file by jired's choice is never read as a deletion
**Status:** accepted
## Context
jired leaves some custom fields out of issue files: the ones Jira computes, and the ones in `ignored_custom_fields`. In a file, a missing field normally means the user deleted it, and a push clears it on the server. Checklists belong to a plugin and are written as a property that Jira accepts whether or not the plugin reads it.
## Decision
Ignoring or un-ignoring a field rewrites the files in the same command. A leftover field in a file is warned about and not sent. A checklist write counts only once the plugin has taken it up.
## Consequences
- `config remove ignored_custom_fields` puts the field back into the files from the database, where the value was all along. If it stayed out, the file would read as having deleted the field and push would clear it on the server. Pinned by `an_ignored_custom_field_leaves_the_files_and_stays_out`.
- `config add` takes the field out of files that carry it, so there is no second step to forget, and that removal is not an edit to push. The list is written above the first table of `config.toml`, where a root-level key has to live. Pinned by the same test.
- A field ignored by a hand edit can still be in a file. Push only looks at a file it has a reason to look at, so the leftover matters only beside a real edit, which is when it would have been sent. The test therefore edits another field too. Pinned by `an_ignored_field_left_in_a_file_is_reported_rather_than_pushed`.
- A computed field an older jired wrote is not sent, and the push says so until `doctor` removes it. Ordinary unmapped fields stay. Pinned by `a_computed_field_left_in_an_old_file_is_never_sent` and `computed_custom_fields_stay_out_of_the_file`.
- `sync::push::plan_checklist` plans one property write with the text and nothing derived from it, and no `PUT /issue`. An emptied section sends an empty text. Pinned by `a_checklist_edit_is_pushed_as_the_plugins_own_syntax` and `a_checklist_can_be_written_onto_an_issue_that_had_none`.
- A checklist the plugin never applies fails and stays in the file. Tests set `checklist.apply_wait` to 0 when nothing is coming, only to save time. Pinned by `a_checklist_property_nothing_reads_fails_and_keeps_the_edit`.
- A checklist refused on a new issue stays in its renamed file and `--resume` sends it as an update. The refusal is scripted for `DC-90001`, because the fixture client numbers new issues from 90001 in a fresh fixture. Pinned by `a_new_issues_checklist_the_server_refused_stays_in_its_file`.
- `doctor` moves an old `## Checklist` of sub-tasks to `## Children` and restores the plugin's checklist from the last snapshot, dropping its `custom:` entry. The result is byte for byte what a pull writes, so the file is in sync and a second run does nothing. Pinned by `doctor_moves_an_old_checklist_section_into_children`.
