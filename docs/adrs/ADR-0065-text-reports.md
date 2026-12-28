# ADR-0065: Text reports are laid out from their data and say what happened

**Status:** accepted

## Context

Keys, field names and permission names have no fixed length. Color codes add characters that take no space on
screen. A report that leaves something out is read as if nothing happened.

## Decision

Columns are as wide as the data needs, and text is padded before it is painted. A report names what changed,
what failed and what can be done next.

## Consequences

- `cli::render::diff`, `pull` and `status` compute their column widths. A fixed 14 wrapped on a long key, a fixed 18 on
  almost every custom field name, and keys like `MANAGE_SPRINTS_PERMISSION` overran any fixed column.
- `cli::render::status` and `report::TimeReport::render` pad before painting. Escape codes count towards a format
  width and would push every following column out of line. The time report's first column also makes room for issue
  labels when they are shown.
- `cli::render::diff` names changes in its short form. `0 field(s), +50 -7` for a rewritten description read as
  nothing to send. A row that a push cannot carry is shown and marked as not sendable.
- `cli::render::pull` shows what was fetched, which used to be only in the JSON. Its warnings come with the report,
  because a long pull would scroll them away. A failed issue's error goes on its own line, not straight after the summary.
- `cli::render::pull` does not claim that nothing was written when the strategy is `merge`, the one that writes despite
  a conflict.
- `cli::render::push` always states the count of failures when some results failed.
- `cli::render::status` warns about agent files written by another jired version: an agent reading them plans against a
  binary that is no longer there. It also says how to take back a staged move, for the reader who did not mean it.
- `style` keeps its choice in atomics and not a `OnceLock`, because tests set it per case. A relaxed load is the cost.
- `style::status` leaves a status it cannot place unpainted, so it is not dressed up as a known category.
