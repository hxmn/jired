# SPEC-0007: How the Smart Checklist plugin stores a checklist

Scope: the plugin's custom fields and text syntax, as `checklist.rs` and `FieldMap::from_meta` read them.

## Fields

- The plugin has two fields, and their names do not say which is which. One instance calls them `Checklist` and
  `Checklist Text`, another `Smart Checklist` and `Checklists`.
- The schema does say. The text mirror is a `string`; the plugin's own field is `any`. `FieldMap::from_meta` uses that,
  because a mistake writes the syntax into a field that does not read it.
- Data Center sends the plugin's own field as a dump in a one-element array. `from_field` unwraps it.
- The dump lists items in whatever order the database returned them. `rank` is the order Jira shows, so `parse_dump`
  sorts by it.

## Text syntax

- A marker is one ASCII character followed by a space.
- A note continues the item above it. `parse_text` reads both `>` and `>>`, because a note taken for an item would be
  pushed back as one. With no text to learn from, jired writes `>`; `>>` is a nested quote to the plugin.
- A line with no marker is still an item. Dropping it would lose content a person can see in Jira.
- Brackets are a status only at the start of an item. Later brackets, and a leading link, are text.

## Statuses

- The four built-in statuses each belong to one state of the checkbox. The plugin could not have written one against the
  other state, so `marker_for` refuses it and does not guess.
- An instance can configure its own statuses. The plugin drops a name the instance does not have, and the re-read after
  a push reports that.
