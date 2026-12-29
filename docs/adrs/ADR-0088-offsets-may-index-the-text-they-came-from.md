# ADR-0088: Offsets may index the text they came from

**Status:** provisional, from [CHOICE-0004](../choices/CHOICE-0004-indexing-in-the-parsers.md)

## Context

The conventions forbid indexing with values derived from input. The readers of wiki markup, Markdown and Jira's
web pages, and the text input of the screens, are scanners: they find an offset in a text and slice that text
there. Rewriting some 300 such slices with `get` would replace a panic with a silently wrong result, in the code
whose correctness matters most.

## Decision

- An offset may index the text or list it was found in, by `find`, `position`, `char_indices` or a loop over it.
- Every other value from outside goes through `get`, `split_once`, `strip_prefix` or checked arithmetic: a
  number, a name, or a constant offset into text someone typed.
- A property test feeds each reader arbitrary text and expects no panic.
- A conversion that panics all the same fails its own issue (`convert::guarded`), not the run.

## Consequences

- `no_edited_body_panics_the_parser` found two headings and one attachment line that stopped every command that
  read the file.
- A new reader needs such a test.
