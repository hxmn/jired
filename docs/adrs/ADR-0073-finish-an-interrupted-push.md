# ADR-0073: An interrupted push is finished, never repeated blindly
**Status:** accepted

## Context
A push can stop between any two calls: the process ends, the answer is lost, or a later operation fails.
Sending the same create or comment again makes a duplicate on the server.

## Decision
The working copy is the source for a retry, because base does not advance for an unfinished issue. The work is planned again from the file.
Anything the server may already have is recorded or looked up before it is sent again.

## Consequences
- `push --resume` and `execute` clear an issue's old journal rows and plan again from the file. Replaying is safe because base never moved. Keeping the rows gave every retry a growing pile of identical `failed` entries.
- The journal of a `NEW-` issue is not cleared by `push::run`. It says whether a create may already have gone out, and `create_issue` reads it first.
- A create whose answer was lost stays `pending`. The next push calls `find_created` before creating again. Without this a second issue was made.
- `find_created` searches with a relative time, so no time zone is involved. Ten minutes are added for clocks that disagree.
- If the journal's time cannot be read, `StateStore::unsettled_create` looks one day back. The row still proves that a create went out.
- Once Jira gives a key, a failure leaves a row with that key, no base, and the `NEW-` file. No journal row need exist, so `--resume` looks for this state itself. `finish_unsettled_creates` completes it.
- `pull::run_scoped` skips such an issue. Only push keeps what the file asked for that the server never got: checklist, sprint, status and links.
- A failed follow-up does not stop the others, since the issue exists either way. Each is reported, so a `--dry-run` plan and the outcome line up. The result carries the first failure, and the exit code is read from it.
- `finish_create` rebuilds the file from the server but keeps what a failed follow-up did not make true. Rebuilt from the server alone, a refused checklist came back empty, base advanced over it, and `status` called the issue clean.
- Failed follow-ups are journaled under the real key, like failed updates, so `push --resume` finds them.
- `push::run` skips an issue it has just created. A failed follow-up leaves it dirty, and sending that again would repeat the same failure in the same push.
- `record_created` writes each new comment or worklog id into the file at once. Entries go in file order, so each one already marked is one fewer `[new]` ahead of the next.
- `Projector::write` writes the content before it renames the file. Renamed first, a stop left `PROJ-0171. …md` with the `NEW-` frontmatter. `doctor` then renamed it back into a new issue, and the next push created it twice. Written first, a stop leaves the right text under the old name, and the next write renames it.
