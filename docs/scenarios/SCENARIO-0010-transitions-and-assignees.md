# SCENARIO-0010: Transitions and assignees

Tests: `tests/e2e/scenario_0010_transitions_and_assignees.rs`, run by `make e2e`.

In a pulled workspace.

1. List an issue's transitions, stage one, and push it; do the same for several issues at once.
2. Ask for a transition the workflow does not offer, and one that needs fields.
3. Run `jired assign` with `--me`, a name, and nobody; push.

Expected:

- The push applies the transition, and an issue that cannot make it does not stop the others.
- A refused transition names the ones available, or the fields it needs.
- The assignee goes out as a call of its own, after the fields, and the push fails if the server did not apply it.
