# ADR-0044: A JSON document carries each parked warning once

**Status:** accepted

## Context

Under `--json` a warning is parked and merged into the result document. Some reports also carry
their warnings themselves, and rendering them parks each one again.

## Decision

`Out::emit` merges the parked warnings into the document's `warnings`, in the shape that document
publishes and without repeating one it already has. `--fields` and `--json-compact` apply last.

## Consequences

- `json::merge_parked` compares a parked warning with `file: message` too. `status` renders its
  warnings that way, and matched on the message alone every one was in its document twice.
- `json::merge_parked` adds a warning as an object when the document's own are objects, and always
  for `status`. A list of mixed shapes would break the published schema.
- `Out::emit` calls `shaped` after the merge. A parked warning can be asked for by name, and
  `--fields` drops it when it was not.
- `Out::report_error` prints the exit code next to the message. The code is the contract agents and
  scripts read, and naming it saves a trip to the docs.
