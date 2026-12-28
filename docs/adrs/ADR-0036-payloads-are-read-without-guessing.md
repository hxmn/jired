# ADR-0036: Payloads are checked, ordered and never guessed at

**Status:** accepted

## Context

What a server sends ends up in file names, in files under version control, and in decisions a script acts on.

## Decision

jired rejects what would be unsafe, orders what the server does not, keeps what it does not recognise, and
gives no answer where the payload has none.

## Consequences

- `issue_from_json` rejects a key that is not a Jira key. The key names the issue's file and its attachment
  folder, so `../x` or `/etc` would be a path.
- `issue_links` sorts links by type and key, so the server's reordering makes no diff.
- `FieldMap::ignore` and `FieldMap::set_checklist_text` accept a `customfield_` id the instance never reported.
  The field metadata may be older than the config. A name the instance does not have changes nothing, so a
  write is not pointed at a missing field.
- An ignored field is left out of the file, not out of the payload: `custom` still carries it.
- `custom_fields` collects only `customfield_*`. `issue_from_json` therefore reads `duedate` by name. Before
  that, a due date set on the server reached no file and could be written but never seen.
- `rich_text` keeps an object that arrives from Data Center, for example through an unexpected proxy, rather
  than dropping the content.
- `comments_from` never reports a total below the number of comments it was sent. The total says whether the
  list is complete, and a lower one would say a full list needs completing.
- `Rest::board_project_from` names a project only when the board has exactly one. A board is a filter, and a
  filter can span projects. Naming the first would be a guess a script then acts on.
- `Rest::create_meta` returns `None` for an issue type the project does not offer. The create itself then fails,
  with a message about the type.
- `SprintInput::to_body` and `VersionInput::to_body` send an id that is not a number as written, and let the
  server answer.
