# CHOICE-0004: Indexing in the parsers

**Status:** accepted, changed to: allowed in the parsers, linted elsewhere

**Question:** "No indexing with values derived from input" taken literally covers every slice at an offset that a
parser has just found in the same text. Are those rewritten too?

**Options:** rewrite all of them with `get`; allow offsets into the text they were found in and turn the lints on
elsewhere; allow them with property tests alone; allow everything.

**Chosen at first:** property tests alone.

**Chosen:** allow offsets into the text they were found in, and turn on `clippy::indexing_slicing` and
`clippy::string_slice`. The wiki and Markdown converters and the fixture client are exempt as modules, and any
other place names its exception. Recorded as
[ADR-0088](../../adrs/ADR-0088-offsets-may-index-the-text-they-came-from.md).

**If you choose otherwise:** remove the exceptions that name ADR-0088 and rewrite what the two lints report.
