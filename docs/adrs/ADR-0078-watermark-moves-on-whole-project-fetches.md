# ADR-0078: Only a whole-project fetch moves the watermark or finds deletions
**Status:** accepted

## Context
An incremental fetch asks for what changed since a watermark. The watermark claims that the whole project was read as of that time.
A fetch can also be narrowed to issues, a query, a sprint, a board or a start time, and it can be interrupted.

## Decision
Only a fetch that covers the whole project moves the watermark. Only a walk of the whole project from the start marks issues as deleted.
A stopped walk resumes from the newest issue it stored.

## Consequences
Watermark, in `fetch::run_with`:
- `pull PROJ-1` once moved the watermark to now. An edit made to another issue in between was then missed by every incremental pull until `--full`. A sprint or a board is as narrow as a query.
- `--updated-since` does not move it. Its start time may be later than the watermark.
- Issues named by key ignore the watermark. One it had already passed was otherwise never fetched.

Deletions:
- A resumed walk or an `--updated-since` fetch sees only part of the project. Treating unread issues as deleted made `clean` offer their files.

Resuming:
- Each page and the walk's progress are committed together, so an interrupted fetch asks only for what is newer than the newest stored issue.
- Results are ordered by `updated`, which keeps pages stable while issues change. An issue edited during the walk moves to the end and is met twice, so changed keys are counted once.

What changed:
- Stored times stop at the second, and two writes in one second looked the same. `StateStore::upsert_remote` breaks the tie with the milliseconds in Jira's raw payload. `fetch::web_links` uses the same test.
- A parent is not in an incremental fetch when only its sub-tasks changed, so `reconcile_subtasks` updates its list.

Order and scope:
- Field definitions are refreshed first, because everything that reads a snapshot later resolves custom fields through them.
- `--updated-since` is checked before any request, so a mistyped time costs nothing.
- `pull::run` limits the merge to the named issues, not only the fetch. Otherwise `jired pull PROJ-1` also wrote every issue an earlier fetch or push had left behind.
- `build_jql` does not prompt for a missing project. Its error names the flag and the setting, which helps a person and a script more.
