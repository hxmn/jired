# SCENARIO-0032: Screens

Tests: `tests/e2e/scenario_0032_screens.rs`, run by `make e2e`.

In a workspace that asks for `admin/screens/`.

1. Pull the project, then pull again after a screen changed, was renamed or fell out of use.
2. Add and move fields, and add, rename, reorder and delete tabs; push, also with `--dry-run`.
3. List a field twice, list one the screen cannot take, and edit the read-only scheme file.
4. Push after the server's screen changed.

Expected:

- Each screen is one file. Local edits are kept, and an unchanged screen is not rewritten.
- The push makes the smallest set of calls and leaves the file clean.
- Mistakes and a stale screen are refused before anything is sent. An order the server does not keep exits 10.
