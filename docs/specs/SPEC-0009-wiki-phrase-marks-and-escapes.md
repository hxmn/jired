# SPEC-0009: Wiki markup phrase marks and escapes

How Jira reads `*`, `_`, `-`, `+`, `^`, `~`, `??` and the backslash, and how `convert::wiki` follows it.

## Backslash

- A backslash makes the punctuation after it literal. Before anything else it is a backslash: Jira
  shows `\n` pasted from JSON as those two characters. `parse_inlines_in` keeps it; read as an
  escape, it was lost from the file, and the next edit of the description pushed the text without it.
- An escaped character is text, not part of a run of delimiters. `\**b*` is a literal star and then
  bold, and `*\**` is a bold star. `mark_close` tracks this.
- An escaped delimiter does not close a mark. Closing there cut the mark short.

## Runs

- Jira draws `--` as a dash, not as an empty strikethrough. A delimiter next to its own character
  neither opens nor closes a mark. `mark_close` and `Line::mark_pairs` apply the same rule, so both
  hyphens are left for Jira to draw.

## Spans inside a mark

- A code span or a link inside a mark is written as it is, and its text is not prose. `mark_close`
  steps over both, so a delimiter in them does not close the mark.

## Braced marks

- `{*}`, `{-}`, `{_}` and the rest are braced delimiters, not macros. `macro_at` refuses a name that
  does not start with a letter or a digit. Read as a macro, a line starting `{-}gone{-}` became a
  read-only block.
- jired writes the braced form only where a bare delimiter would be text. A literal `{*}` in the file
  is escaped, so it does not come back as a mark.
