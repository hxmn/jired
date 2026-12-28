# ADR-0067: Forms prefill, complete and never trap the user

**Status:** accepted

## Context

The create, edit, log-work and sprint screens share one form controller. Values such as keys and
mentions are hard to remember, and a workspace that has pulled little knows few of them.

## Decision

A form shows what it will save. It takes the suggestion on screen, puts the cursor on the first missing value and
always leaves a way out. A value the workspace does not know can still be typed.

## Consequences

- `tui::controller::FormController` treats `^c` as a way out even in the middle of an edit. Keys a field does not want move between
  fields. Enter submits, except in the body, which needs it for new lines; `^s` submits from there.
- `tui::create` and `tui::sprint` use a typed field when no project or board is known. An empty list could not be corrected.
- `tui::create` and `tui::sprint` set a choice only when a seed was given. Setting `None` would clear the
  default. Seeds from the command line win over the catalog's order.
- `tui::logwork` and `tui::sprint` start on the first value still missing, and prefill the time or name, so
  what will be recorded is visible and can be corrected.
- `tui::sprint` renumbers the offered name when the board changes. It builds the end dates when the list opens, since they
  depend on the start typed so far, and so it offers the list before there are items.
- `tui::edit` and `tui::logwork` let Tab complete before it moves on, as a shell does. Enter also accepts the
  suggestion, because refusing what the form just offered is only annoying.
- `tui::edit` completes a half-typed assignee before saving: Jira wants the id inside the mention. A mention already in the
  file is accepted, because it may name someone found in no other issue of this workspace.
- `tui::logwork` refuses an issue the workspace does not hold. Only its own issues have a file to stage the entry in, so such a
  key is a typo.
- `tui::field` ignores chords when a letter jumps to an option: `^l` opens the list and must not jump to `Labels`.
- `tui::form` places detail text after the value, a two-column gap and the marks around a choice. A list opens above
  the footer, whose hints say how to close it.
- `tui::input` puts a caret on a soft wrap at the start of the next row, where the next character will appear. Row ranges leave
  out the newline, so positions before and after a break differ. One cell is reserved for the caret.
- `tui::input` edits by grapheme. One backspace removes a whole family emoji, not a fragment.
- Rendering is tested at small sizes: an off-by-one in the footer arithmetic would panic.
