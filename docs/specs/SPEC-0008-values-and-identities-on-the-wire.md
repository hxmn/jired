# SPEC-0008: Field values and identities on the wire

Scope: how Jira Cloud and Data Center spell values, people and groups in payloads.

## Custom fields

- Jira clears a field when sent null, whatever its type. `custom::expand` sends null for an empty value.
- Cloud's paragraph field takes a document. A plain string is a 400 that asks for "an Atlassian Document", so `expand`
  converts the text as it does a description. Data Center's field takes the string, which is wiki markup already; a
  Markdown pass would mangle it.
- A cascading select's `child` is half its value. `custom::simplify` leaves the whole object alone.
- `simplify` leaves an array that does not reduce to scalars alone, because it could not be expanded again without guessing.
- `expand` wraps a single value written where the field takes several. The intention is clear and does not fail a push.

## Story points and epics

- Company-managed projects name the field `Story Points`, team-managed ones `Story point estimate`. A site can have both.
- `FieldMap::from_meta` puts `Story Points` first. A field missing from a project's screens never holds a value there,
  so the order costs a team-managed project nothing, and where both hold one it is the board's. The sort is stable, so
  fields of the same name keep the server's order.
- A team-managed screen carries only its own field, so a first estimate goes there. A screen that carries neither
  still gets the preferred field.
- Cloud team-managed projects model an epic as the parent. Company-managed projects and Data Center use the Epic Link
  custom field. `normalize::epic_key` tries the field first.

## Sprints, versions, worklogs and links

- A sprint's `originBoardId` and a version's `projectId` are numbers.
- The sprint update merges: an absent key keeps the value. An absent key and a null are different, and a null `goal` is
  how a sprint loses one by accident. `SprintUpdate::to_body` leaves unset fields out, and clears a goal with an empty
  string.
- The version update merges too. Jira refuses a second version of the same name in a project.
- Older Data Center payloads omit a worklog's `timeSpent`. The seconds are always there, so `one_worklog` rebuilds the
  text from them.
- Data Center sends sprints as strings rather than objects.
- Jira gives a remote link's id as a number, and the path carries it as text.

## People and groups

- Cloud identifies a user by `accountId`, Data Center by `name` or `key`.
- On Data Center a role member is named by username, not by user key. A permission grant spells the same person
  differently.
- Renaming a Data Center user moves every group membership with it.
- On Data Center `Rest::find_users` asks for inactive accounts too, because an administrator may be about to
  reactivate one.
- Cloud's group names need not be unique, so jired prefers the group's id and falls back to the name.
- Creating a Cloud user is an invitation. Without `products` it makes a site member who cannot open Jira. The person
  sets their own name later.

## Roles and permission schemes

- A role belongs to the whole instance; who holds it is set per project.
- A permission scheme is read through the project and its grants are written through the scheme. A scheme can be shared,
  so a write changes every project that uses it.
