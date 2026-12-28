# SPEC-0019: What Jira does with the sync engine's writes and searches
Scope: behaviour of Jira Cloud and Jira Data Center that `src/sync` depends on.

## Writes accepted but not applied, or refused elsewhere
- On Data Center a sub-task's parent changes only through the Move web action. `PUT /issue` takes `parent`, answers success and changes nothing. `push::plan` takes the field out and plans `move_parent`.
- The assignee has a route of its own because it is its own permission. An edit screen without `assignee` is a normal configuration; there `PUT /issue` refuses the field and the route accepts it. `push::plan` always uses the route.
- An assignment can be refused for a missing permission without the status line saying so. `push::unapplied` checks it.
- `POST /issue` takes no `notifyUsers`. A create notifies whatever `--quiet` says.
- A plugin's field may be missing from the create screen, and the whole create is then refused. The checklist goes in a later call (ADR-0071).

## Sprints
- The Sprint custom field is read-only on most instances. Moving an issue is a call to the board API.
- The field is a history. Its last entry is where the issue is now, and only that one can change.
- Sprints that closed while the issue was in them stay listed after it leaves. `push::unapplied` therefore checks that the last sprint is no longer the old one.
- A sub-task takes its sprint from its parent. The board API accepts a sub-task and ignores it. `push::plan` refuses the edit; reverting it from the server would lose it and report success.
- Sprint names repeat. `push::sprint_target` prefers an open sprint over a closed one of the same name.

## Values
- On Cloud the epic is read off the parent. Setting or clearing the parent can change the epic, and `push::differences` allows for that.
- Version names are matched without regard to case, so `push::unknown_versions` does the same. Refusing `RC1` against `rc1` would be jired's rule alone. Jira hides archived versions from every picker, so jired does not suggest them.
- Link ids arrive as numbers or as strings. `push::link_id_in` reads both.
- A symmetric link type has the same name in both directions, so either side may be used.
- An issue with an empty checklist holds null. jired renders an empty string, and `push::plan_checklist` treats them as equal.
- A worklog sent without a start time is dated by the server.
- Cloud names a group by id as well as by name, and prefers the id. A name can change under a grant. `permissions` and `roles` send the id on Cloud.
- Data Center stores a user grant by user key, not by the username people type. The permission resolver sends the key.

## Searches
- The search index is eventually consistent. An issue created a moment ago may be missing.
- Cloud answers a search for a key it does not have with an empty page, not an error. `GET /issue/{key}` is consistent at once and answers 404. `fetch::run_with` reads named issues that way.
- JQL reads a date literal in the zone Jira renders timestamps in. `fetch::build_jql` writes dates in the stored server offset, or in UTC when none is known.
- Cloud answered `2026-12-01T00:00:00Z` and `2h`, pasted in as typed, with an empty page and no error. jired converts every time to the one form the parser takes.
- `fetch::build_jql` addresses a board through its filter.
