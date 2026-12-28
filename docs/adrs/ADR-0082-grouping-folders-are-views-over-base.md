# ADR-0082: Grouping folders are disposable views over base
**Status:** accepted

## Context
`by-parent/`, `sprints/` and `boards/` hold links to issue files (ADR-0013). Moving a card between board columns stages a transition (ADR-0004).
Stale links mislead, and a careless rebuild can lose an edit.

## Decision
`group::regroup` rebuilds the folders from base after a command has moved it. It removes only links jired made.
`group::detect_moves` stages a move only when the user can have made it.

## Consequences
Rebuilding:
- `regroup` clears before it links. Otherwise a renamed group, or an issue that left a sprint, would linger.
- `regroup` reads base because it describes the file on disk. An issue fetched but never pulled has no file to link to.
- `link_all` leaves an entry that survived the clearing. An editor that saves by replacing the file has put a real file over the link, and the user's edit is in it.
- Pull and reset rebuild last, and only when the working copy moved.
- `push::run` rebuilds as well. A push moves base, and the next pull usually writes no file, so a new sprint's folder would not appear.
- `fetch` caches boards and sprints, so `doctor --regroup` needs no network.

What goes where:
- An issue that rolled over is listed in both sprints: the one it is in, and the one someone looks back at.
- An epic link and a parent count as the same relationship.
- A parent folder is named after the parent's file. If there is none, its padded key keeps it sorted with the rest.

Detecting moves:
- Two columns whose names sanitize alike share a folder, so `detect_moves` checks all of them.
- A card whose status already has the column's name is not a move. Jira would be asked for a transition the workflow does not offer, and the user did nothing.
- `--verify` expects a moved card's new status, unless the file's own `status:` was edited, which wins.
