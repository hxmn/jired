# SCENARIO-0027: Saved filters

Tests: `tests/e2e/scenario_0027_saved_filters.rs`, run by `make e2e`.

In a workspace on Cloud or Data Center.

1. Create, run, edit, share and delete a filter with `jired filter`.
2. Save a filter whose JQL the server refuses.
3. Name a filter that could be two.

Expected:

- Each step reaches the server and shows in `jired filters`.
- The refused JQL exits 2 and writes nothing.
- The ambiguous name is refused with both ids.
