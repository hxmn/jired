# SPEC-0006: Saved filters and their shares

Scope: `filter` on Jira Cloud and Data Center.

## Listing

- Data Center's description has no `filter/my` and no `filter/search`. `filter/favourite` is the only listing, so
  `filter::narrow` answers every question from it.
- On Cloud `filterName` matches a part of the name. `Rest::filters` keeps only the whole-name matches.

## Creating and editing

- Data Center stars a filter made over REST only when asked, although its own "Save as" stars it without asking.
  `filter::create` always sends `favourite` there. On Cloud the star is a call of its own.
- Cloud refuses an edit without a name, even one that changes only the JQL. `filter::update` always sends the name.
- The server merges an edit: a field left out keeps its value.
- Jira keeps one filter of a name per owner.

## Shares

- A project share's `projectId` is a string, as both deployments document it. A version's is a number (SPEC-0008).
- A share with logged-in users goes in as `authenticated` and comes back as `loggedin`, on both deployments.
  `share_from_json` shows `authenticated`, because that is what a reader types back.
- A role share comes back from Data Center as `project` with a `role` beside it, and from Cloud as `projectRole`.
  `share_from_json` maps both to `project_role`.
- The server documents that sharing with everyone replaces every other share. The fixture client does the same.
