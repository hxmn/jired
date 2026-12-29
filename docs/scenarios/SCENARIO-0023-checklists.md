# SCENARIO-0023: Checklists

Tests: `tests/e2e/scenario_0023_checklists.rs`, run by `make e2e`.

In a pulled workspace with sub-tasks and a checklist plugin.

1. Pull issues with checklists, with an empty one, and with none.
2. Edit a checklist and push, also on a new issue and on one that had none.
3. Tick a sub-task's box, with and without a configured done transition.
4. Let the plugin apply the edit late, or never.

Expected:

- A checklist is a section of checkboxes, and sub-tasks show whether they are done.
- The push sends the plugin's own syntax. A checklist jired cannot reproduce is refused.
- A ticked box moves the sub-task only when a transition is configured.
- The push waits for the plugin. An edit that was never applied fails and stays in the file.
