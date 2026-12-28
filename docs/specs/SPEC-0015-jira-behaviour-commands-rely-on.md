# SPEC-0015: Jira behaviour the commands rely on

Scope: Jira Cloud and Data Center, as met by the commands in `src/cli/cmd`.

## Connecting

- Cloud answers plain http with a redirect to https. The redirect drops the credential, after it has crossed the network in the clear. `init::normalize_url` always uses https for a Cloud site. A Data Center server may really be plain http.
- An SSO proxy can answer every path with 200 and its login page. `fetch_spec::run` checks that the body is a description before it writes it. A module that refuses is skipped, and the run fails with the first refusal only if none was written.

## Search

- Cloud's `total` is a lower bound until the last page, which is the one without a page token. `search::fetch` does not stop on `total` while there is a token.
- `search --count` asks for the total only, with no issues.
- `watch::watched_now` asks for `FieldSet::Summary`. The full set would also fetch every comment page.

## Boards and sprints

- Data Center leaves the project out of the board listing. It is in the board's own configuration, so `list::run_boards` asks each unlabelled board. A board that does not answer stays without a project.
- Jira refuses `state: active` on a sprint without both dates, with a 400 that names nothing. `sprint::start` names the missing date.
- The sprint endpoint merges what it is sent. `sprint::start` sends only the dates that were given, and checks the dates the sprint will have.
- Jira accepts a sprint that starts and ends at the same instant. jired refuses it.

## Versions

- A project has one version of a name. Jira refuses a second with a 400. `release::create` checks first and names the one already there.
- Renaming a version does not touch its issues. A fetch of what changed does not see the rename, so `release::edit` suggests `jired fetch --full`.
- Jira's own release dialog offers today as the release date. `release::ship` uses the given date, then the planned one, then today.

## Filters

- An owner has one filter of a name. Jira refuses a second with a 400 that does not say which filter is in the way. `filter::create` looks for it first. On Data Center it can only see the favourites.
- Data Center has no listing of owned filters. jired reads "mine" out of the favourites, so `filter::run_list` does not ask a second time.
- Data Center shares a new filter by the account's default share scope, which can be "everyone". `filter::create` warns about shares nobody asked for.
- Shares are added after the filter exists. If one fails, the filter stays, and the error names its id.

## Issues, fields and catalogues

- Jira answers an issue set as its own parent with a page, not a message. `parent::run` refuses it.
- Data Center never says which resolution is the default. `catalog::run_resolutions` leaves the column out.

## Permission schemes

- An update that carries grants replaces every grant the scheme has. jired sends only the name and the description, and `permission_scheme::edit` checks that the grants did not change.
- A description is cleared by sending it empty, and it is read back as none.
- No route lists the projects that use a scheme. `permission_scheme::delete` checks only the workspace's own project, and the server refuses the rest.

## Users

- A Cloud invitation carries an e-mail address and nothing else. The person picks their own name. The account's id is the server's to give, so `user::create` looks the address up afterwards.
- A payload can lack a display name, and then the id stands where the name goes. `users::people` drops it when a real name was seen: it is not another name of that person.
