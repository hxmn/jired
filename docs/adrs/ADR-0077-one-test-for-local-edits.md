# ADR-0077: A content hash decides what is edited, and every command asks the same way
**Status:** accepted

## Context
`status`, `diff`, `push` and `reset` answer one question: which issues hold local work? When they answer differently, the user cannot trust any of them.
ADR-0018 chose content hashes over mtime.

## Decision
A file is unedited when its bytes hash to what the last sync wrote. `render::seal` is the one place that computes the hash.
The hash in the frontmatter always describes the server's rendering, also when the file kept a local value.

## Consequences
The hash:
- `diff::run` skips a file whose hash matches, without re-rendering base. Rendering changes between versions and with `ignored_custom_fields`, and that drift would look like an edit. A pull rewrites a file in today's rendering only when the server changes the issue. A command that edits a file refreshes it first with `reset::refresh`.
- `reset::plan` uses the same hash test as push.
- `pull::run_scoped` and `push::rewrite_keeping` seal the file with the base's hash. After a merge or a push that kept a local value, the file does not match its own hash, and so reads as edited. That is all a rebuilt `state.db` has to go on.
- `advance_base` gets the base rendering's hash, not the written file's. They are equal for a clean pull and differ when a local value was kept.
- `pull::run_scoped` uses the file's own hash when it has no base. Without that, an edited file was replaced by the server's copy with no conflict and no warning after `state.db` was rebuilt.
- `reset::restore` leaves base alone but updates the recorded path and hash. An edited summary had renamed the file, and an old hash would keep the issue dirty. Reset seals the way pull does, so the restored file is byte-identical to a pulled one.
- `reset::apply` clears conflicts and journal rows, since the edits they describe are gone.

Work the hash does not show:
- A staged attachment does not change the `.md` file, so `push::run` looks for uploads separately.
- A card moved between board columns changes no file either, so `diff`, `status` and `reset` also call `group::detect_moves`.

What counts as an edit:
- Earlier entries of `sprint:` are the server's history and cannot be sent. `status` and `diff` ignore an edit confined to them; counted, it would never clear. Between two server snapshots `diff` does show it, because a pull would bring it in.
- `diff` shows only what a push would act on, so it lists the same issues as `push --dry-run`.
- Edits to existing comments and worklogs count, not only new entries. Without them `status` called a file clean that the next push would send. A worklog's duration and start time are part of the entry.
- `status` finds edited read-only regions with `push::edited_regions`, which covers comments as well as the description. A region edited in a comment blocks the push too.
- Being behind the server is not unclean: a pull fixes it and no local work is at risk.

Comparing text:
- `render_unguarded` trims sub-task titles. `## Children` is read line by line, so a trailing space can never be read back. `diff` would call the issue modified for ever while `push` had nothing to send.
- `reset::dropped_fields` compares comment ids and bodies, not headings. Base and a parsed file can spell the author and time differently with no edit made.
- `diff::unified` ends both texts with a newline. Without it, adding an entry marks the line above as edited.
