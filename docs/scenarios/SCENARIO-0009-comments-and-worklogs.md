# SCENARIO-0009: Comments and worklogs

Tests: `tests/e2e/scenario_0009_comments_and_worklogs.rs`, run by `make e2e`.

In a pulled workspace.

1. Run `jired comment` and `jired logwork` on an issue, then `jired push`; repeat with `--push`.
2. Edit a comment and a worklog that are already on the server, and remove a worklog.
3. Name no issue, an unknown issue, and a duration that is not one.

Expected:

- Each is staged in the file and sent by the push, or sent at once with `--push`.
- An edited worklog is sent whole. A removed one is reported and not deleted unless asked for.
- Bad input is a usage error, and nothing is written.
