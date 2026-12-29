# SCENARIO-0019: Sub-tasks and parents

Tests: `tests/e2e/scenario_0019_sub_tasks.rs`, run by `make e2e`.

In a pulled workspace with sub-tasks.

1. Create a sub-task and push it, also while its parent has local edits.
2. Move an issue with `jired parent` and push.
3. Create or move a sub-task on the server and pull once.
4. Remove a sub-task's parent, put it in a sprint of its own, and add a line under `## Children`.

Expected:

- The parent's file lists the sub-task at once and keeps its own edits.
- The move is sent the way the deployment allows, and the push fails if the server did not make it.
- One pull brings both files up to date. The edits in step 4 are refused.
