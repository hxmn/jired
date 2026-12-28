# ADR-0069: A typed time without a zone is the reader's own

**Status:** accepted

## Context

jired shows local times, so people type local times. The issue file and Jira need one instant that means the
same on every machine.

## Decision

Input without a zone is read in the reader's own zone and rewritten with the offset spelled out. Input that
already names a zone keeps its words.

## Consequences

- `value::parse_local_timestamp` tries the shapes without a zone first. None of them matches text with an offset, and the
  other order would let `parse_timestamp` read a bare date as midnight UTC.
- `tui::logwork` and `tui::sprint` rewrite only times without a zone. Leaving them as typed would name one instant per
  machine.
- `tui::when::ago` says `in the future` for a start time ahead of now. That is a mistake worth naming, not one to
  describe as `in -3 hours`.
