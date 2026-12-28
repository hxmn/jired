# ADR-0041: The wiki writer escapes what the reader would pair up

**Status:** accepted

## Context

Literal text in the file must reach Jira as text, and Jira's text must come back from an untouched
file unchanged. Which delimiters pair up depends on their neighbours, on the rest of the line and on
the escapes already written. How Jira reads the marks is in SPEC-0009.

## Decision

`convert::wiki` holds one set of rules, used by both its reader and its writer. The writer escapes a
delimiter when the reader could pair it. Where the neighbour is not known, it escapes as if the pair
were complete. Issue keys follow one rule in the wiki reader and the Markdown reader.

## Consequences

- `escape_text` repeats until nothing changes. An escape changes what its neighbour sees: in `--a-`
  with the second hyphen escaped, the first one opens onto a backslash. `Line::mark_pairs` therefore
  takes the backslash of an escape as the next character.
- `escape_text` leaves a backslash before a letter alone, so the server's text stays byte-identical.
  At the end of the text a mark or a link may follow, so a backslash there is escaped.
- `render_inlines` looks for a partner anywhere on the line. A `*` in bold text closes the bold even
  with a code span in between.
- `render_inlines` escapes a delimiter that touches the same delimiter of the mark beside it. A run
  neither opens nor closes, and `*a*` followed by `*b` left the bold open.
- `guard_block_starts` breaks a list marker of two or more characters at its last one. Escaped at the
  first, a bold span that starts `*# …*` lost its opening star and went to Jira as literal text.
- `parse_inlines_in` reads the backslash of `\h2.` and `\bq.` at a line start as that guard, not as
  text.
- Inside a link label `|` is escaped by `escape_in_brackets`, so `render_inlines` turns the table
  rule off there.
- `issue_key_end` accepts an underscore in a project key, `A_PROJ-1`, as the Markdown reader does.
  `A_-1` is not a key: a project key ends in a letter or a digit. Nor is `PROJ-1\-`, which is
  `PROJ-1-` with its hyphen escaped.
- `push_mark` drops a mark with no content. `**` or `__` would read back as literal text.
- `split_row` steps by whole characters. A byte step would slice inside a cell that starts with `Ф`.
