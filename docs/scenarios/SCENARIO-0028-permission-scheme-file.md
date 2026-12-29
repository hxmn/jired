# SCENARIO-0028: Permission scheme file

Tests: `tests/e2e/scenario_0028_permission_scheme_file.rs`, run by `make e2e`.

In a workspace whose account may read the project's permission scheme.

1. Pull the project, then pull again after a grant changed on the server.
2. Edit `permission-scheme.toml`; run `jired status`, `jired push --dry-run` and `jired push`.
3. Push an unknown permission, group or role, and push after the server's scheme changed.
4. Push only the scheme file, then only an issue.

Expected:

- The file lists every grant, merges the server's changes into local edits, and is not rewritten when nothing changed.
- The push adds grants before it revokes any, and leaves the file clean.
- Unknown names and a stale scheme are refused before anything is sent. A grant the server ignores exits 10.
- Naming one leaves the other alone. An account that may not read the scheme pulls without it.
