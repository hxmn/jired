# SPEC-0004: Where the Jira Cloud and Data Center REST APIs differ

Scope: requests, paging and payload shapes on the platform and Agile APIs, as jired's client meets them.

## Requests

- Atlassian rejects some clients' POST and PUT without `X-Atlassian-Token`. `HttpClient::new` always sends `no-check`.
- `serverInfo` carries `deploymentType`, the server's own word for what it is. `Rest::server_info` trusts it over
  any guess from the URL.
- Data Center describes its API in WADL files, and answers 406 when asked for them as JSON.
  `datacenter::spec_modules` sets its own `Accept`.
- A Cloud site serves no description a test could read; `PUBLISHED_OPENAPI` is a document Atlassian hosts. The
  routes only Cloud has are `Route`s in `cloud.rs`, outside the shared table, because the contract test would look
  for them in the Data Center description. No test checks them against a server's description.
- A WADL method id is not unique: `getIssue` is in both the platform and the Agile module. The contract test keys on
  method and path.

## Search

- Cloud's search takes `expand` as one string, pages by token and has no offset. Data Center's takes a list and an
  offset. `Rest::search` builds each body.
- On Cloud `isLast` decides. A `nextPageToken` beside a true `isLast` means nothing, and `Rest::search` drops it.
- `client::next_page` treats a token it was already given as a walk that is not advancing, and reports the search
  as short.

## Boards and projects

- Cloud gives a board's project as `location`, spelled `projectKey` in the board listing and `key` in the
  configuration. Data Center omits `location` and answers on the board's project listing.
- Cloud asks the configuration first and Data Center the listing. Each falls back to the other, because which one a
  given Jira version fills in is not certain (`Rest::board_project`, `datacenter::client::board_project`).
- Cloud pages `project/search`, which Data Center does not serve. There `project` answers with the whole list.
- A project's versions come back as one unpaged array. `version` pages across projects, which jired does not ask.

## Issue types, statuses and screens

- Cloud's issue-type route for a project takes the project's id only. `Rest::issue_types` looks the id up first.
- On Data Center `Rest::issue_types` asks the create screen. It offers the types the scheme holds and the account
  may create, which is what `create --type` needs.
- Data Center has paged `…/page` versions of the issue type, status, priority and resolution lists. The unpaged ones
  come back whole, with tens or hundreds of entries, so jired uses those.
- Create metadata comes paged, as a list under `values` where each field carries its `fieldId`, or unpaged, as the
  `fields` object editmeta uses. `Rest::create_meta` reads both.
- A screen's tabs and fields are public REST on both. Which screen a project uses is not, on Data Center; jired reads
  it from the project settings page (SPEC-0005).

## Attachments

- An upload is answered with a one-element array. `Rest::upload_attachment` takes the first element.
