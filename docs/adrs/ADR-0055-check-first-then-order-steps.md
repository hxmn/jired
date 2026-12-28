# ADR-0055: Check before changing, and order steps so a failure can be recovered

**Status:** accepted

## Context

Many commands edit several files or send several requests. A failure in the middle leaves some done and some not.

## Decision

Mistakes about the command are found before a file is opened or a request is sent. Steps that depend on each other run in the order that leaves a recoverable state. What will be lost or left behind is shown before the question or the first step.

## Consequences

Checks first:

- `set::run` checks the field name before it opens a file. A refusal on the fourth file would leave three edited. Identity fields are checked first, so `key` is reported as refused, not as unknown.
- `group::members` finds every user before it sends anything. A typo in the third name must not leave the first two changed.
- `logwork::run` parses the duration again, after the form and the prompts, so the flags-only path is checked too. A duration Jira refuses would fail the push after the field edits beside it had gone out. `sprint::create` repeats its checks for the same reason.
- `filter::create` parses `--share` before any request. The `edit` commands refuse an empty change before they open anything.
- `resolve::run` refuses `--field` with a resolution before it reads the conflicts: `--field` narrows the listing only.
- `transition::stage_one` reports required fields before it writes. With several issues, one that cannot move does not stop the others.

Order:

- `sprint::close` carries unfinished issues over, then closes. An issue cannot be rescued out of a closed sprint. If the carry-over fails, the sprint stays open.
- `release::ship` moves unfinished issues first and stops if that fails. A released version with open work still pointing at it is what `--move-unfixed-to` prevents.
- Both list the unfinished issues before anything moves. They read the working copy, because those are the files a carry-over edits.
- `filter::share` removes before it adds, so `--remove group:a --add group:a` shares again.
- `comment::run` picks the issue before it opens an editor for the body, because both use the terminal.
- `create::run` applies flags after the template, `--like` and the form. A flag wins, and it goes through the same setter as `jired set`.

Data people could lose:

- Sprint and filter and version `edit` keep an empty `--goal` or `--description`. It is the only way to clear one, so it must not be filtered out as missing.
- `permission_scheme::assign` compares the project with the workspace's own config file. `--project` and the environment point one command elsewhere and must not cause the workspace's scheme file to be rewritten.
- `permission_scheme::assign` refuses while the scheme file has edits, because it rewrites that file.
- `resolve::run` re-merges only issues that are behind the server. An issue level with it, as `pull --strategy merge` leaves it, has nothing to re-merge, so its fields are settled in the file.
- `resolve::run` clears the conflicts of every issue it decided. The pull clears only the issues it wrote, and the rest were still shown by `resolve --list`.
- `push::run` plans first and asks before sending. The plan sends no change, but it does read from the server: edit and create metadata, and link types.
- `group::delete` refuses a group one is a member of, unless `--swap` is given: it could take away the access needed to undo it.
- When the server took a change but the local cache could not be saved, `sprint::remember` and `release::remember` warn and do not fail. Only a fetch is needed.
