# ADR-0040: Write Markdown that reads back as the same document

**Status:** accepted

## Context

A push compares the file with what was pulled. Any difference the renderer makes by itself looks
like an edit by the user. The file format also has rules of its own on top of Markdown: a `## `
heading named like one of its sections ends the text before it, and lines are read one at a time.

## Decision

The Markdown renderer writes only what the reader takes back unchanged. Where two spellings would
fuse, it puts an empty comment, `<!-- -->`, between them. Where the file cannot keep something that
is not content, such as `\r\n`, it is normalised on the way in.

## Consequences

- `convert::to_markdown_in` writes `\n` for `\r\n`. A code block pasted from Windows kept its `\r` in
  the snapshot's rendering and lost it in the file, so a comment nobody had touched was planned as an
  edit to someone else's comment.
- `convert::markdown::render_block` closes a level 2 heading named like a file section with ` ##`.
  A Jira heading called `Attachments` would otherwise cut the text there, and the next push would
  send what was left. The closing `##` is not part of the heading's text in Markdown, but it is to
  the file's reader.
- `convert::markdown::convert_inlines` treats a comment as a gap and does not merge the text on
  either side. The gap keeps a key apart from the word beside it, among other things.
- `convert::markdown::render_inlines` requires a non-word character on both sides of an issue key,
  because a key auto-links only on a word boundary.
- `render_inlines` writes a link that shows its target as `<href>` where it can. `[](href)` shows
  nothing at all.
- `render_inlines` flattens nested strikethrough. `~~` has no second spelling and nesting adds no
  meaning.
- `convert::markdown::render_href` escapes `&` only where it would read as an entity: `&amp;` in a
  target came back as `&`. Escaping every `&` would make `?a=1&b=2` harder to read.
