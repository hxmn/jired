# SCENARIO-0017: Find and edit issues

Tests: `tests/e2e/scenario_0017_find_and_edit_issues.rs`, run by `make e2e`.

In a pulled workspace.

1. Find issues with `jired list`, `search`, `show`, `open`, `users` and `fields`.
2. Name an issue by key, by key in another case, and by file name.
3. Change issues with `jired set` and `jired label`, and pipe `jired list --keys` into them.
4. Run `jired edit` and `jired open` with nothing named and no terminal.

Expected:

- `list`, `show`, `users` and `fields` answer from the working copy, with the columns and sections asked for.
- Every spelling finds the same issue.
- Only the named field or label changes, and a field that cannot be written is refused before any file is.
- Without a terminal the command says what to name or use instead.
