# SPEC-0010: Wiki markup macros, lists, links and mentions

How Jira's wiki markup spells blocks and bracket forms, and what `convert::wiki` does with each.

## Macros

- Jira draws `{code}` in the middle of a line as code too. `parse_inlines_in` keeps it as a region;
  read as text, it went back with its braces escaped, and Jira drew the braces.
- Jira draws a `{code}` with no language as Java, so `code_language` reads it as `java`.

## Lists and tables

- Wiki markup has no task list. `render_block` writes a bullet with an emoticon, `(/)` for a checked
  item and `(x)` for an unchecked one.
- `parse_list` starts a new list where a top-level marker switches between `*` and `#`.
- A table cell can run on to the next lines, up to the line that closes it. `irregular_table` finds
  the end.

## Links

- `[href]` shows its target, and `[^name]` the attachment's name. `parse_bracket` uses that as the
  link's text. Left empty, the file had `[](href)`, which shows nothing.
- A third `|` field in a link is its tip. Markdown has no place for it, so `parse_bracket` drops it
  rather than leave it in the target.
- `[label]` is a link to `label`, and `[]` is text. A link with no target is therefore written as its
  label alone, without brackets.

## Mentions

- `[~name]` is a mention. A link label that starts with `~` is escaped, or the link would come back
  as a mention.
- The markup has nowhere to put a display name, so `parse_bracket` uses the id for both.
- `[~name]` has no way to quote markup characters. `render_inlines` writes a name that
  `is_representable_user` refuses as plain `@name`. That check also refuses `_` and `-`. A block with
  such a mention does not read back the same, so `written_back_the_same` keeps it as a region.

## Images

- `!name!` embeds an image. A target that does not fit the form is written as a link by
  `render_inlines`, so it survives. With parameters, `!name|thumbnail!`, it is kept as a region.
