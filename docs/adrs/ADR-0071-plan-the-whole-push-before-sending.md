# ADR-0071: Plan the whole push before sending, and order it so failures cost least
**Status:** accepted

## Context
One issue file becomes several Jira calls. Any of them can fail, and Jira has no transaction around them.
ADR-0023 lists the order. This record gives the reasons for it, and for planning before sending.

## Decision
Everything that can be refused is checked before the first call for an issue. That includes what follows a create.
Operations run in a fixed order, ordinary edits first and risky ones later.

## Consequences
- `push::run` asks the edit screen about the field payload and the description before sending. Otherwise a missing field is named by a 400 that arrives after other work has gone out.
- `create_issue` checks the create screen the same way. A refused field is named, `--dry-run` shows it, and nothing has been sent.
- `follow_ups_after_create` plans the sprint, status, checklist and links before the create, so `--dry-run` shows them. A plan that listed only `create_issue` let a move or a transition go unnoticed until the file came back without it.
- `follow_ups_after_create` resolves link directions before sending. An unknown direction refuses the issue while the edit is still on screen, not after the create has happened.
- The checklist is a follow-up, not part of the create payload. A plugin's field may be missing from the create screen, and Jira would then refuse the whole create. The plugin's own UI also writes it as a separate update. It is the only field update a follow-up carries, which `keep_unapplied` relies on.
- The edit screen cannot be asked about a follow-up checklist, because it is described per issue and there is no issue yet. This is safe: Data Center writes the plugin's property, which no screen governs, and `check_screen` does not check Cloud's screens.
- With `--quiet`, `create_issue` checks the right to silence follow-up edits before the issue exists. The create itself takes no `notifyUsers`.
- In `plan`, a sub-task's parent move on Data Center comes after the field update. It uses a web wizard outside the REST API and can stop with a step half-finished. The description, sprint, status, comments and attachments still come after it.
- In `plan`, the status transition comes after the fields, because the transition's screen may require them.
- In `plan`, attachment uploads come after the edits, so a failed upload cannot fail a good field edit. Only comment deletions are planned later.
