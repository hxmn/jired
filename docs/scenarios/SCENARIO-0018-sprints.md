# SCENARIO-0018: Sprints

Tests: `tests/e2e/scenario_0018_sprints.rs`, run by `make e2e`.

In a pulled workspace with a Scrum board.

1. Create, start, edit and close a sprint, each also with `--dry-run`.
2. Move issues with `jired sprint add` and `remove`, or by editing the sprint field; push.
3. Name a sprint or a board by number and by name, also one that is unknown or ambiguous.

Expected:

- The calls reach the board, and a dry run prints them and sends none.
- The push moves each issue between boards, and an unknown issue does not stop the rest.
- A change Jira would refuse is refused before sending. Closing a sprint names what it would strand.
- A new sprint can be used before the next fetch.
