# SCENARIO-0005: Push edits

Tests: `tests/e2e/scenario_0005_push_edits.rs`, run by `make e2e`.

In a pulled workspace.

1. Edit fields and the description in an issue file; run `jired status` and `jired diff`.
2. Run `jired push --dry-run`, then `jired push`, also with `--no-notify` and with `--verify`.
3. Push a field the edit screen lacks, a changed key, and a field the server accepts and ignores.

Expected:

- `status` and `diff` show the edit without the network, and the dry run prints the exact calls and sends none.
- The push sends only what changed and leaves the workspace clean; a new comment's heading gets its real id.
- A field that cannot be sent is refused or warned about, never dropped in silence. A change the server ignored fails the push.
