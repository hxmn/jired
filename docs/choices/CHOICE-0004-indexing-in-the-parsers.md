# CHOICE-0004: Indexing in the parsers

**Status:** pending

**Question:** "No indexing with values derived from input" taken literally covers every slice at an offset that a
parser has just found in the same text. Are those rewritten too?

**Options:** rewrite all of them with `get`; allow offsets into the text they were found in; allow everything.

**Chosen:** allow offsets into the text they were found in, with a property test per parser. Everything else was
audited, and the panics found are fixed. Recorded as
[ADR-0088](../adrs/ADR-0088-offsets-may-index-the-text-they-came-from.md).

**If you choose otherwise:** turn on `clippy::indexing_slicing` and `clippy::string_slice` in `Cargo.toml` and
rewrite what they report, mostly in `src/convert/` and `src/tui/`.
