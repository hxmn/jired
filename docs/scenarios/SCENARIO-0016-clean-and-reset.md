# SCENARIO-0016: Clean and reset

Tests: `tests/e2e/scenario_0016_clean_and_reset.rs`, run by `make e2e`.

In a pulled workspace with local edits and files whose issues are gone.

1. Run `jired clean`.
2. Run `jired reset`, with `--dry-run`, with a scope, and for everything.
3. Reset a conflicted issue, a file that no longer parses, a dragged card, and an issue created locally.

Expected:

- `clean` removes files whose issues left the server, except those with unpushed edits.
- `reset` restores the last synced copy and leaves the workspace clean; a dry run writes nothing.
- A local-only issue and a staged attachment stay unless asked for. Without a terminal, `reset` wants a confirmation flag.
