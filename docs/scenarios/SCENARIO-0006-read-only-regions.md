# SCENARIO-0006: Read-only regions

Tests: `tests/e2e/scenario_0006_read_only_regions.rs`, run by `make e2e`.

In a pulled workspace where an issue has content jired cannot convert.

1. Push an edit elsewhere in the same issue.
2. Edit the region itself, in the description and in a comment, and push.
3. Push that edit again with `--allow-lossy`.
4. Copy a region into a new comment and push.

Expected:

- An untouched region goes back byte for byte.
- An edited region blocks the push with exit 6, and the rest of the push still goes out.
- With `--allow-lossy` the edited text is sent. The copied region is refused, not dropped.
