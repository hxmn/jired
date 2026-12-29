# SCENARIO-0029: Users and groups

Tests: `tests/e2e/scenario_0029_users_and_groups.rs`, run by `make e2e`.

On an instance where the account administers users.

1. Show, find, create, edit, deactivate, activate and remove users.
2. List, show, create and delete groups; add and remove members.
3. Repeat the writes with `--dry-run`, and with names that do not exist or already do.
4. Turn a write on the account jired itself uses.

Expected:

- Each write is one deliberate call, destructive ones ask first, and a dry run sends none.
- A wrong name is refused before anything is sent. A change the server ignores exits 10.
- jired will not deactivate, remove or lock out its own account.
- On Cloud, users are invited and groups are addressed by id.
