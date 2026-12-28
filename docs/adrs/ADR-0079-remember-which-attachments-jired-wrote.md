# ADR-0079: jired remembers which attachment files it wrote
**Status:** accepted

## Context
Any file a user drops into an issue's attachment folder is an upload. jired writes files there too.
When Jira stops listing an attachment, jired's copy looks exactly like a file the user added.

## Decision
An attachment row whose content jired wrote, by download or upload, stays as a tombstone (`deleted_remote`) after the server drops it.
The next pull that writes the issue removes the copy and the tombstone. The recorded hash tells jired's copy from an edited one.

## Consequences
- Forgetting the row made the next push send the dropped attachment back to Jira.
- `StateStore::replace_attachments` deletes the row of a dropped attachment that has no recorded hash, since jired never wrote it. Kept, pull went on trying to download it, and a local file of the same name was never offered for upload.
- Only a payload that carries the attachment list proves one is gone. A listing fetched without that field says nothing.
- `fetch` touches no files, so the tombstone stands until a pull runs `attachments::settle`. That runs before any download, and with `--no-fetch` too.
- `settle` leaves a file alone when a live attachment has the same name. Removing the folder fails when anything is left in it, and that failure is wanted.
- `pending_uploads` hashes a file only when its name matches a tombstone, so `status` stays cheap on a large folder.
- `pull::run_scoped` downloads only when the network is already in use, and never in an attachless workspace (ADR-0028).
- `Mode::from_resolver` validates `attachments.mode` itself. An environment variable or a hand-edited file skips `config set`, and an unknown mode read as `lazy` would download what the user meant to keep out.
