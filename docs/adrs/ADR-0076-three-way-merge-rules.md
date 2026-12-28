# ADR-0076: Merge by the shape of the data, and never drop unpushed work
**Status:** accepted

## Context
A pull merges base, the server's copy and the working file. Treating every part as one value invents conflicts.
Resolving overlaps carelessly loses edits with no conflict shown.

## Decision
Scalar fields merge as single values, links as a set, and body text by hunk.
Whatever a person wrote and has not pushed survives, or shows up as a conflict.

## Consequences
Planning:
- `pull::run_scoped` plans every issue before it writes any file, so a conflict anywhere can still abort the run.
- `merge_docs` starts from the server's copy, so read-only fields such as `updated`, `url` and `reporter` are fresh.

Links:
- `merge_docs` merges links as a set of pairs. Two people adding different links have not disagreed. As one value, the inverse of a link just pushed conflicted with a link added here. The merge kept the file's list, and the next push sent the missing inverse as a deletion.
- The merged list is rebuilt only when neither side already equals it. Otherwise that side's order is kept, so a pull does not reorder a file.

Body text:
- `merge_text` grows a region until no change from either side reaches into it. Taking partly overlapping changes one after the other moved the cursor back, and base lines one side had deleted returned with no conflict.
- Where two changes start at the same line, an insertion goes first, as it reads in either file.

Unpushed work:
- `[new]` comments and worklogs are always carried over.
- The checklist merges like any other field, because push can send it. Always taking the server's copy fitted a read-only rendering and would lose an unpushed edit.
- `StateStore::replace_comments` marks a comment missing from the payload as deleted and keeps the row. The merge can then tell "deleted remotely" from "never existed".

Conflict records:
- `--strategy merge` records a conflict and keeps it until `resolve --done`, because markers stay until someone edits them. `ours` and `theirs` decide it at once, so the record is cleared.
- A file with no local edits has nothing to decide, so `run_scoped` clears its records. An older version recorded conflicts on links, and `status` went on listing them over files with no markers.

No base:
- When an edited file has no base, `ours` and `merge` keep the file, and the server's copy becomes the base it differs from. The administration files follow the same rule.
