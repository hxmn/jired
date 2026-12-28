# ADR-0074: A failure stops only its own part and is reported for what it is
**Status:** accepted

## Context
A push or a pull touches many issues and many lookups. One bad file, one missing listing or one unreadable cache row says nothing about the rest.
People and scripts act on the report, so a failure must be neither hidden nor misnamed.

## Decision
A failure becomes a result or a warning for the thing it concerns, and the run goes on.
A lookup that only improves an error message never causes one. "Could not be read" means unknown, not "none".

## Consequences
Issues:
- `push::run` turns a failure into an `IssueResult` and continues. A `?` in that loop would throw away the report of everything already pushed.
- `pull::run_scoped` fails only the issue whose snapshot cannot be converted. It does not convert an issue level with the server at all: a plain pull once panicked over one that had not moved in weeks.
- `pull::run_scoped` also fails only the issue whose file cannot be written. A refused file name once stopped the pull there, and every issue after it in key order stayed unwritten on every later pull.
- A missing attachment never fails a pull. The stub still records it, and the report says it was not downloaded, because the user asked for it.
- `reset::plan` goes on when a file does not parse, since that is the case reset exists for. Only the list of dropped edits is lost.

Unknown keys:
- `push::run` fails a named key the workspace does not have. "Nothing to push" read as the issue being clean. If every named key is missing it stops, because an empty `wanted` means every issue.
- `reset::plan` refuses an unknown key as a typo, and names an issue that was already clean, so the user knows it was looked at.

Lookups:
- `check_screen` passes when the server describes no screen or the lookup fails. The server's answer to the write is the backstop.
- `fetch::run_with` refreshes versions and link types on a best-effort basis. An old list stays; with none, push does not check version names, and `jired link` does not check directions. Push still refuses an unknown direction when it plans.
- A cached row this binary cannot read is a cache miss, not corruption. This holds for `StateStore::versions` and `permission_scheme`; the next fetch rewrites the row.
- `field_meta.schema_json` now holds the whole schema. Older rows hold the bare type string and are read as such.
- `store::open_db` does not call a failed open corruption. It is almost always a permission or a path, and calling it corruption sends people to delete a good database.

Reports:
- `PushReport::exit_code` keeps the code of a single kind of failure, so a script can tell an expired token from a lossy block. Mixed kinds have no single right code and stay generic (ADR-0015).
- `push::run` warns about work an earlier push left in the journal for issues this push did not touch. `failed: 0` alone would suggest nothing is left. An issue in `results` already tells its own story.
- A failed operation carries the request it sent, so the report shows which call got the error.
- The stale message in `execute` prints times with their offset. They are compared with `jired.base_updated`, which is UTC.
- Comments removed from a file but kept on the server are push warnings, not log lines. A log line is easy to miss at the default verbosity and never reached the JSON report.
- Attachment warnings are collected into the pull report, where a long pull cannot scroll them away.
- `pull::field_changes` reports `updated` when nothing a file shows has changed, such as a vote, a watcher or a rank. That is better than an empty list. It lists custom fields one by one, since "custom changed" tells nobody anything.
- `Projector::read` adds the file's name to a parse error and keeps the error's kind, so a bad hand edit stays a usage error. `state::issue_row_from` reads the key first, so a corrupt row can be named.
- `Progress::bar` draws nothing for fewer than five items, where it would only flash past.
