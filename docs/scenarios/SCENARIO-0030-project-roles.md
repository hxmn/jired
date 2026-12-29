# SCENARIO-0030: Project roles

Tests: `tests/e2e/scenario_0030_project_roles.rs`, run by `make e2e`.

On an instance where the account administers the project.

1. List, create, edit and delete roles with `jired roles` and `jired role`.
2. Ask for `admin/roles.toml` and pull; pull again after a member changed on the server.
3. Edit the file, then run `jired status` and `jired push`, also with `--dry-run`.
4. Push an unknown user or role, and push after the server's roles changed.

Expected:

- The file is written only when asked for and merges the server's changes into local edits.
- The push adds members before it removes any, and sends nothing for issues or other files that were not named.
- Unknown names and stale roles are refused before anything is sent. A member the server ignores exits 10.
