# SCENARIO-0026: Versions

Tests: `tests/e2e/scenario_0026_versions.rs`, run by `make e2e`.

In a pulled workspace.

1. Create, list, edit, ship and archive a version with `jired release`, also with `--dry-run`.
2. Put a new version on issues and push, without a fetch in between.
3. Push a version the project does not have.

Expected:

- The calls reach the server, and a dry run sends none.
- Shipping names the unfinished issues and can move them to another version.
- The unknown version is refused when the push is planned.
