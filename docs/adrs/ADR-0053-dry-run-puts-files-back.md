# ADR-0053: A dry run puts back everything it staged

**Status:** accepted

## Context

Push plans from the files. A staging command with `--dry-run` therefore has to write its edit first. That edit used to stay behind, and the next plain `jired push` sent it.

`--dry-run` without `--push` is a dry run of the push, because the plan is what it is for.

## Decision

A staging command stages, plans, and then restores what was there before. It restores the previous content, not base, so edits that were already waiting survive.

## Consequences

- `edit::Snapshot` holds the files for `comment`, `logwork`, `transition` and `stage::finish`.
- `Snapshot::take` calls `sync::reset::refresh` before it reads a file. Staging renders a clean file anew and records that rendering as base's file. Without the refresh, the older rendering put back would no longer match base, and the issue would look dirty with edits nobody made.
- `attach::run` keeps the previous bytes of each name it replaces. Without the restore the next push uploaded the copies.
- `create::run` removes the draft file and its rows from the state database. Left behind, it was a `NEW-*` issue the next push would have created.
- `sprint create` and `release create` only name the issues they would move. The sprint or version does not exist yet, so there is nothing for a file to name.
- Known gap: `create::run` and `transition::run` return early when the planning push itself fails, before they put anything back. `comment`, `logwork`, `attach` and `stage::finish` restore first and report the error after.
