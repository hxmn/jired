# SCENARIO-0031: Permission schemes

Tests: `tests/e2e/scenario_0031_permission_schemes.rs`, run by `make e2e`.

On an instance where the account administers permission schemes.

1. List and show schemes, by name and by id.
2. Create one, empty and as a copy; edit its name and description.
3. Assign one to the workspace's project and to another; delete one.
4. Repeat the writes with `--dry-run`, and with names that do not exist or already do.

Expected:

- Grants are printed as the workspace file spells them.
- Assigning and deleting ask first, and a dry run sends nothing.
- Assigning to the workspace's project rewrites `permission-scheme.toml`, unless it has local edits. The project's own scheme cannot be deleted.
- An account that may not read schemes exits 3.
