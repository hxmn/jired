# ADR-0081: Administration files change the server in a safe order and infer nothing drastic
**Status:** accepted

## Context
The permission scheme, project roles and screens belong to the project, not to an issue. A wrong or half-finished push can lock people out.
ADR-0031 says how they sync as sets. This record covers ordering, validation and recovery.

## Decision
Additions go before removals. Validation uses what the server says now, and a missing list never counts as an empty one.
After a push, the file holds the server's state plus whatever it still asks for.

## Consequences
Order against issues:
- `push::run` sends these files after the issues. A refused file must not keep an issue from going out.
- `pull::run_scoped` handles them after the conflict abort, so exit 5 still means nothing was written, and before the dry-run return, so the plan includes them. A pull of named issues leaves them alone, and a problem with one is a warning. A narrowed fetch does not read them either.

Permissions and roles:
- `permissions::push` revokes after every grant, so replacing one administrator with another never leaves the project with none. `roles::push` removes members last for the same reason.
- `permissions::validate` refuses an unknown permission only when it has a catalog. An empty catalog is one that could not be read. `push` prefers the live catalog and falls back to the cached one. When pull cannot refresh it, a stale one still names the permissions.
- `permissions::pull` ignores a base of another scheme. The project was given a different one since the last pull. Roles have no such identity, so their base is always usable.
- `roles::validate` refuses a missing role line. Reading it as "remove everyone" would infer the largest change from the smallest edit. A role that was already empty may go.
- `roles::pull` rewrites the file when a role appears or goes on the server, even if no member changed.
- With no base, a file equal to the server's copy has nothing to send. The base is what a rebuilt `state.db` lost.
- After a push the file is the merge of the server's state and what it still asks for. After a partial push, the next one plans only the rest.

Screens:
- `screen_files::plan` creates tabs, renames them, takes fields off, puts fields on, orders the fields, deletes tabs, then orders the tabs. Tabs go only after the fields wanted elsewhere have left them. A field wanted nowhere goes with its tab, at no extra call.
- `kept` finds the longest run of fields already in order, so the fewest are moved. It is quadratic, which is fine for the tens of fields a tab holds.
- `push` plans against the live screen. Under `--force` the file is the wanted state, whatever the server did since.
- `push` checks fields new to the screen, not ones moved between tabs, against what the screen can take.
- `push` writes the ids of new tabs into the file, so the push after a partial one does not create them again.
- `pull` cannot merge a screen's order. `merge` keeps the file, as `ours` does, and its difference becomes an edit to push.
- The file of a screen the project no longer uses is deleted, or kept with a warning when it has edits.
- The scheme wiring file is only ever written. An edit there changes nothing on the server, so it is overwritten and the user is told.
