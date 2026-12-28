# ADR-0043: The issue file reader expects hand editing

**Status:** accepted

## Context

People, editors and agents all write issue files. Editors change punctuation, markers get lost, and
files written by older versions of jired stay in use.

## Decision

The reader accepts the variants that have one clear meaning and reports the ones that do not. It
does not drop text quietly. What jired writes reads back as the same value.

## Consequences

- `doc::parse_comments` and `doc::parse_worklogs` treat a level 3 heading in an entry's body as body
  unless it carries an entry's marker. Before the first entry there is no body, so any such heading
  is read as an entry, and a missing marker is reported rather than dropped.
- `doc::parse_comment_heading` and `doc::parse_worklog_heading` accept ` - ` for the em dash, because
  editors mangle it.
- `doc::parse_worklog_heading` names both ways out when the duration is missing. Comments and
  worklogs share the `### [new]` shape, so a comment written one section too low lands there.
- `doc::parse_worklog_heading` accepts a start time without a zone. It means the zone of the person
  writing, which is also the one jired showed them.
- `doc::parse_attachments` accepts a bare target as well as `<…>`. Files written before `<…>` hold
  the bare form.
- `doc::render_child_item` trims the title. A checkbox line cannot carry whitespace at its edges
  through a parse, so jired would report a difference against itself.
- `IssueDoc::render` ends the file with exactly one newline, which keeps diffs and hashes stable.
- `doc::split_frontmatter` reports a missing header as a usage error: the file was hand-edited, the
  same class of mistake as a bad flag.
- `Frontmatter::parse` puts the line and column of a YAML error in the details. They count within the
  header.
- `Frontmatter::set_field` moves a sprint to the end of the list. The list is a history and only its
  last entry is current, the same rule `jired sprint add` follows.
- `Frontmatter::set_field` takes a custom field value that reads as JSON as JSON. The file writes a
  multi-select, or a field jired could not simplify, that way.
- `Frontmatter::set_field` refuses a due date that is not a day. Jira refuses it too, but only at the
  end of a push.
- A temporary key is not a valid Jira key, so no code path can take it for an issue the server knows
  (ADR-0014).
