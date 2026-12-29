# SCENARIO-0025: Watch issues

Tests: `tests/e2e/scenario_0025_watch_issues.rs`, run by `make e2e`.

In a pulled workspace, and in an empty one.

1. Run `jired watch` for every issue.
2. Run it without a terminal and with nothing named.

Expected:

- Each issue is watched once.
- Without a terminal the command says what to pass instead. An empty workspace is reported.
