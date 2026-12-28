# ADR-0072: A write counts only when the server's own copy shows it
**Status:** accepted

## Context
Jira can answer 2xx and not apply the change. SPEC-0019 lists the known cases.
After a push the issue file is rewritten from the server. Rewriting after a swallowed change would replace the user's edit with the old value and report success.

## Decision
Push reads the issue back after its operations and compares what can be compared without guessing.
Base advances and the file is rewritten only when that check passes. An accepted change that is not there is a failure, with the exit code of an unsupported server.

## Consequences
- `push::execute` runs `unapplied` before the rewrite. On a mismatch, or on a failed operation, base stays where it was. The edit stays in the file, and `status` and `push --resume` still see it.
- `finish_create` applies the same check to follow-ups. A sub-task created into a sprint gets a 204 and stays with its parent; a checklist property nothing reads is accepted as quietly. The create cannot be undone, but the follow-up is reported as failed.
- `unapplied` for a parent move: the wizard answers in HTML, and a page that renders is not a move. An upgrade can move the form, a permission can be missing, or a step can render again. The read-back is the only evidence.
- `unapplied` for a checklist: a property accepts any document, whether or not anything reads it. Another checklist app may use the same field name, or Smart Checklist may be off for the project. The checklist is compared as text, the way the plan proved jired speaks the plugin's dialect.
- `unapplied` for a sprint reads through the workspace's field map. If `/field` names no Sprint field, every move is reported as unapplied. Such a workspace cannot render `sprint:` anyway, and a loud failure that keeps the edit is the right way to be wrong.
- A blank `sprint:` entry on a new issue resolves to the backlog, so `follow_ups_after_create` expects the backlog, not the blank name.
- `settle` waits only for a checklist write the server accepted. A refused write never arrives, and waiting for it is pure delay. The pause starts at 250 ms for a plugin that is only a moment behind, then backs off, so a minute's wait is about a dozen reads and not hundreds.
- A plugin may still apply the checklist after `settle` gives up. The next pull that leaves the file level with the server clears the journal and the conflicts of that issue. Otherwise the operation stayed `failed` in `status` although the change was in.
- `permissions::push`, `roles::push` and `screen_files::push` read the scheme, the roles or the screen back for the same reason.
- `--verify` mismatches are the same failure as a swallowed write, with the same exit code (`PushReport::exit_code`).
- `differences`, used by `--verify`, compares Markdown as parsed documents. `~x~` and `~~x~~`, `_x_` and `*x*`, and wrapped and unwrapped lines mean the same. Compared as text, a description the server held exactly as asked failed with exit 10.
- `same_value`, used by `--verify`, compares `@[Name](id)` by the id, because the display name can change.
