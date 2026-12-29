# ADR-0063: An error states its real cause, and an ambiguous name is refused

**Status:** accepted

## Context

People and agents act on what an error says. A vague or wrong message leads to a harmful repair, and a
guess between two matching names acts on the wrong object.

## Decision

An error message carries its cause and the facts its hint refers to. It names corruption only when the data
is damaged. When a name matches more than one thing, jired asks for an id.

## Consequences

- `error::JiredError::to_json` includes the cause in `message`. `i/o error` alone was all an agent was told when
  a file could not be written.
- A message says what failed and leaves the cause to `source()`. `{}` prints the message alone; `{:#}` and
  `JiredError::chain` print every cause behind it, and everything shown to a person or an agent uses them.
- The `From<rusqlite::Error>` conversion reports `CorruptState` only for a corrupt file or one that is not a
  database. A busy database means another process, and a read-only one means the filesystem. Calling anything
  else corrupt sent people to delete a database that was fine.
- `workspace` puts the lock holder's pid and start time in the message. They used to be details only, which the
  human renderer never prints, so the hint told people to check something they could not see.
- `cli::render::push` prints the hint of a failed result. The report used to keep only the message.
- `rules::filter::resolve` tries the exact id or full name first. `ann` is a prefix of `anna`, and sharing a
  filter with the wrong person is a leak.
- `rules::sprint::pick_board` refuses a name that several boards have. Guessing would create the sprint on the wrong one.
