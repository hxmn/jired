# SCENARIO-0038: Large workspace

Tests: `tests/e2e/scenario_0038_large_workspace.rs`, run by `make e2e-all`.

A generated project of 2000 issues.

1. Pull everything, then pull again with nothing changed.
2. Edit a tenth of the files; run `jired status` and `jired push --dry-run`.
3. Pull an attachless workspace with and without attachments on the server.

Expected:

- Every issue is written once, and the second pull writes nothing.
- `status` and the unchanged pull stay within their budgets ([ADR-0070](../adrs/ADR-0070-tests-guard-contracts.md)).
- Attachments cost the attachless pull no requests, folders or stubs.
