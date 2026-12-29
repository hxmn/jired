# SCENARIO-0024: Grouping folders

Tests: `tests/e2e/scenario_0024_grouping_folders.rs`, run by `make e2e`.

In a pulled workspace with parents, sprints and boards.

1. Pull with folders by parent, by sprint and by board column.
2. Drag a card into another column and push, also into a folder that is not a column.
3. Run `jired doctor --regroup` after folders went stale.
4. Pull where symbolic links cannot be made.

Expected:

- The folders link to the issue files and are never taken for issues.
- A dragged card stages a transition, unless the status was edited too. A card where it belongs stages nothing.
- The folders are rebuilt, and files jired did not make stay.
- Without links, jired writes files that can be followed.
