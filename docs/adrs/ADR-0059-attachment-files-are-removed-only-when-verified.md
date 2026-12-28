# ADR-0059: Attachment content is removed only when it is known to be the server's

**Status:** accepted

## Context

An attachment folder holds downloads, files staged for upload, and downloads someone edited. `attachments prune` frees space and must not lose the last two. Attachless mode itself is ADR-0028.

## Decision

`prune` removes a file only when its hash matches the bytes jired fetched or sent. Everything else is kept, with a reason. Explicit downloads have no size limit unless `--max-size` sets one.

## Consequences

- `attach::prune` compares hashes. The size cannot tell an edit that kept the length.
- A file that is neither live nor staged but was deleted in Jira is reported as such. The next pull removes it.
- In attachless mode `attach::prune` uses `remove_dir`, which fails while anything is left in the folder. That failure is wanted and ignored. In lazy mode a stub takes the file's place, so the folder still shows what the issue has.
- `attach::pull` does not apply `attachments.auto_download_max`. That setting limits what a pull takes on its own. Skipping a large file someone asked for would be the opposite of the answer.
- `attach::pull` downloads nothing for a key the workspace does not have, as it always did. An unknown `--name` is an error.
- `attach::pull` opens the client only when something is missing.
- `attach::run` checks the size limit before it copies, so a file the server will reject does not stay in the folder.
- `attach::list` has three answers: downloaded, stub, and neither. An attachless workspace has no stub to point at.
