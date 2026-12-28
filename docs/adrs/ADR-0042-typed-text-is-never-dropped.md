# ADR-0042: Text typed in the file is never dropped on read

**Status:** accepted

## Context

Markdown lets raw HTML through, and Jira has no HTML. Skipped as HTML, a `<details>` block went
missing whole, `http://<host>:<port>/api` became `http://:/api`, and `Vec<String>` became `Vec`.

## Decision

HTML that is neither a comment nor a line break tag is the text someone wrote. It is sent as text.

## Consequences

- `convert::markdown::convert_blocks` turns an HTML block into a paragraph, with a line break between
  its lines.
- `convert::markdown::convert_inlines` keeps an inline tag as literal text.
- A comment stays a gap (ADR-0040), and `<br>` stays a hard break.
- A wrapped source line is a space, not a break, so reflowing the Markdown does not change what is
  pushed.
