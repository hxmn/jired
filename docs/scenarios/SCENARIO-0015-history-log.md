# SCENARIO-0015: History log

Tests: `tests/e2e/scenario_0015_history_log.rs`, run by `make e2e`.

In a pulled workspace.

1. Run `jired log` on one issue, then on the whole workspace, then again without the network.
2. Limit it by a count, by a span of time, and by field.
3. Name an unknown issue, and a limit that is neither a count nor a span.

Expected:

- Changes, comments and worklogs form one timeline, newest first, and the second run reads the cache.
- The limits hold, and the times are in the reader's time zone.
- Both mistakes are usage errors.
