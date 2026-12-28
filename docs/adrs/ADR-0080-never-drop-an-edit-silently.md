# ADR-0080: Push refuses or reports an edit it cannot send, and never guesses
**Status:** accepted

## Context
Some edits have no safe request: a changed read-only region, a field with another home, a link with no known id.
Skipping them quietly ends in a push that reports success and a file that loses the edit.

## Decision
Create and update use one field mapping, `issue_field`. It answers for every editable field: send it, handle it elsewhere, or refuse it with a reason.
Where the target is uncertain, push warns and sends nothing.

## Consequences
Mapping:
- `create_issue` once had a field list of its own. It lacked `assignee`, so a create dropped it and reported success.
- `epic` on Data Center is the Epic Link field, which jired does not send yet. It is reported, because `diff` calls it sendable.
- On Cloud an edit to `epic` is sent as `parent`. When the parent is not the epic, `epic_as_parent` only warns: the issue is a sub-task, the epic belongs to its story, and moving it under the epic was not asked for.

Read-only regions:
- `push::run` stops an issue whose read-only region was edited, before any call. The payload is rebuilt from the store, so the edit would be dropped and the original text sent back as a success. Comments and worklog notes are checked as well as the description.
- With `--allow-lossy` the markers are removed first. Left in, they would still resolve to the stored text.

Story points and custom fields:
- Story points live in a custom field whose id differs between instances. If there are two, the edit or create screen says which one to use, and it is asked only when needed.
- `plan_custom_fields` does not send a `custom:` entry for a field with a home of its own. An older jired left such a copy; clearing one field while setting the other emptied the board's estimate.
- `differences` looks for a story-point field under `story_points`, because the server's copy never comes back under `custom:`.
- Ignored fields are absent from base. A leftover copy in the file would look new on every push, so it is reported and not sent.
- The ignore list is workspace configuration that the client does not know, so `rewrite_keeping` applies it to the issue the client returns.
- Removing a `custom:` entry clears the field. Leaving the server's value would make the file lie about the issue.
- A custom value is shaped like the server's last one. A new issue has none, so the field's schema decides.

Deletions:
- `plan_links` does not delete a link when the snapshot has no id for it. A guess could delete somebody else's link.
- Deleting comments or worklogs on the server needs an explicit flag, because the working copy cannot bring them back.
- Changes to past sprints are reported. No API rewrites them.
