# ADR-0075: Push refreshes other files through a scoped pull that aborts on conflict
**Status:** accepted

## Context
A push changes issues other than the one it sends: the other end of a link, and the parent of a sub-task.
With `--refresh-stale` it also re-fetches issues the server has changed.
These files may hold edits the user has not pushed.

## Decision
All these files are updated by `pull::run_scoped` with `Strategy::Abort`. Push never writes conflict markers, because the user did not ask for an interactive push.

## Consequences
- `retry_stale` leaves a conflicting issue exactly as a plain push would. If the re-fetch fails, the issues stay stale and a warning says so; the push that worked does not fail.
- `retry_stale` retries once, with `refresh_stale` off. An issue that goes stale twice in one push is a signal, not something to chase.
- The retry skips the administration files. `push::run` sends them once, after the retry.
- `--verify` runs before the retry. The retry verifies its own issues against the files as merged; the documents held from the first round predate that merge.
- The retry runs before the grouping folders are rebuilt, so an issue sent on the retry still moves folders.
- `refresh_parents` and `refresh_linked` touch only issues that already have a pulled file. One never pulled is the next pull's to write, not a side effect of a push.
- Both run the pull at most twice. `Abort` writes nothing when any issue conflicts, so the second round holds those that merge cleanly.
- `refresh_linked` carries the last known web links over, since an issue link does not change them on the other end.
- `push::run` reads each row again inside its loop. A link pushed for an earlier issue may have changed this one on the server, and the refresh may have moved its base and its file.
