# ADR-0035: The fixture client behaves like a real server

**Status:** accepted

## Context

End-to-end tests run several `jired` processes against recorded files. Each process has a fresh client. A
fixture that is kinder than a server, or that forgets writes, lets a bug pass here and fail against Jira.

## Decision

`FixtureClient` keeps its state on disk, applies each write the way the server would, and reads through the
real client's functions where it can. Recordings are scrubbed of people but stay coherent.

## Consequences

State across processes:

- `FixtureClient::open` counts ids from above every issue, remote link, filter and share on disk.
  `create_version` does the same for versions. Starting from the same number gave the second issue created in
  a test the first one's key.
- `create_sprint` writes `sprints.json` back, so the next process sees the sprint.
- `set_issue_property` keeps a late write on the issue itself, so the pull after the push sees the plugin
  catch up. `read_once` moves `updated` when that write lands, as any write does.
- `record` can write a journal to disk, so a test can inspect the calls another process made. `update_fields`
  records the query as part of the path: a test tells a quiet edit from a loud one by it, and a fault scripted
  for one is not the other's.

Writes:

- `bump_updated` moves `updated` on every write. Without it the optimistic-concurrency check is never exercised.
  `set_watching` does not call it, because watching is not an edit and a server does not move `updated` for it.
- A write scripted to be ignored leaves `updated` alone too, which is how the reported case was seen from outside.
- `create_issue` uses the whole id in the key. Its last three digits made `PROJ-001`, a key no Jira gives out.
  Its file, `PROJ-0001`, reads back as `PROJ-1`, so the scan did not match it and `status` called every edit clean.
- `create_issue` adds the `subtask` flag to the issue type, as a server does. The flag says whether `parent`
  makes the issue a sub-task. The fixture knows types by name only.
- `do_transition` sends the status category. A server always does, and `list --category` and `sprint close`
  read it. Only those two commands would notice it missing.
- `upload_attachment` lists the file on the issue. Otherwise the next read shows it missing and jired keeps
  offering to upload it.
- `move_to_sprint` borrows the sprint field's id from another issue when an issue has never been in a sprint.
  Otherwise the fixture accepted the move and recorded nothing.
- `create_link` skips an end that is not in the recording, as a pull that never fetches it would.
- `assign` takes the display name from the recorded directory, so a re-read renders the name a file would show.
- `create_permission_scheme` stores grants as a server answers them: a copied role grant reads back with the
  role's name. `create_role` shapes the new role's URL like its neighbours'.

Reads:

- `server_info` reports the recorded `deploymentType`. Echoing the assumption would make `init`'s detection
  untestable.
- `search` sorts by `updated` when the query asks for it, because a fetch resumes from the newest it stored.
  Otherwise it sorts by key, so nothing depends on map iteration.
- `board_project` uses the real client's `single_project`, and `filters` uses `filter::narrow` on Data Center.
  A test then meets the server's limits, not the fixture's.
- `versions` fails when `versions.json` was not recorded. An empty list would have push refuse every name in
  `fix_versions:`. A recorded version that names no project belongs to the one asked about.
- `sprints` reads one `sprints.json` for boards that share a pool, and a file per board for the others.
- `jql_matches` answers `watcher = currentUser()`, which `jired watch` asks, from the flag the fixture's own
  watch call set.

Scrubbing (`scrub.rs`):

- The same person gets the same pseudonym everywhere, and an address still looks like an address, so parsing
  code is still exercised.
- `pseudonym` leaves issue keys alone. They are structure, not identity.
- `replace_known` replaces the longest names first, so a full name goes before a part of it.
- `scrub_fields` treats a Data Center user key (`JIRAUSER…`) as a person wherever it appears.
