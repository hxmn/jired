# ADR-0039: Keep whole what Markdown or the AST cannot hold

**Status:** accepted

## Context

Jira text can say more than Markdown, or than jired's AST, has room for. Rebuilt from the AST, a
centred paragraph came back left-aligned and a merged table cell came back split, with nothing to
say so. Underline and its kin, read as text, came back escaped on the next push and stopped being
marks.

## Decision

Such a node is kept verbatim in the `RawStore` and shown in the file as a read-only region between
markers. This holds for unknown nodes and for known ones that carry more than the AST holds.
A push rebuilds the region from the stored original, not from the file.

## Consequences

- `convert::adf::block_to_ast` asks `fits_the_ast` first. Block marks, merged or coloured cells and
  header columns make the node a region, so they are not lost silently. A header cell outside the
  header row is a header column, which `table_cells_fit` refuses.
- `convert::adf::text_to_ast` keeps the whole text node raw for a mark with no Markdown form:
  underline, colour, subscript and so on.
- `convert::wiki::parse_inlines_in` keeps underline, superscript, subscript and citation as regions,
  bare or braced, the way the ADF reader keeps the same marks.
- `convert::wiki::parse_macro` keeps a `{code}` with a title, line numbers or a border whole. A fence
  has room for the language only.
- `RawStore::insert` starts with three bytes of the hash and adds more only on a clash. A second
  region with the first one's id was pushed back with the first one's content. The id stays a
  function of the document, so the same document gets the same ids.
- `convert::markdown::parse` takes the store and does not consult it. An id can appear in a file
  before its `raw_block` row has been loaded, and the file must still parse.
- `convert::edited_regions` counts a deleted region as edited, because pushing would drop content.
- `convert::markdown::region_body` strips the container's prefix from block regions only. An inline
  region has no lines of its own: what precedes it belongs to the paragraph. What is left on the
  closing marker's line is that line's indent.
- The prefix is stripped, not ignored, so an edit inside a quoted region, or to the region's own
  indentation, still reads as an edit.
- `convert::markdown::dedent_region` compares the indent by characters. A blank line may hold
  whitespace of its own, and cut at a byte count a no-break space was split and the conversion
  panicked. Only as much indent as the line begins with comes off.
