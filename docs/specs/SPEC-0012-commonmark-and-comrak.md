# SPEC-0012: CommonMark, GFM and comrak behaviour

Parsing rules `convert::markdown` has to write around so that `parse` returns what `render` was given.

## Blocks

- Two lists of the same marker family separated by a blank line parse as one list. `render_blocks`
  puts an empty comment between them.
- `- ---` is a thematic break, not an item holding a rule. `render_block` uses `*` for such a list.
- A space at the start of a line is stripped or starts indented code. `escape_text` writes `&#32;`.
- comrak ends a fenced block's literal with a newline. `convert_blocks` removes it, because the AST
  stores code without it.
- A GFM table always has a header row. An all-empty one stands for a table without a header, and
  `convert_table` reads it back as none.

## Hard breaks

- A hard break needs content before it on its line. A heading or a table cell cannot hold one.
  `render_inlines` writes `<br>` there. After a `<br>` it writes another, which keeps the line from
  becoming an HTML block.
- The parser drops a hard break at the very end of a block, so `render_inlines` writes `<br>` there.
- A `<br>` alone on its line is an HTML block. `convert_blocks` reads it as a paragraph holding one
  hard break.

## Inline text

- `_` never works inside a word. When `push_mark` uses it as the alternate spelling, it asks for a
  boundary on both sides.
- CommonMark strips one space from each end of a code span that has both. `render_code_span` pads
  content with edge spaces or backticks.
- Markdown forbids a link inside a link. `render_inlines` writes the inner one as its text.
- comrak splits text at every escape. `convert_inlines` looks for issue keys in the merged text: node
  by node, `A\_PROJ-1` read the key as standing alone after the `_`, which the server does not.
