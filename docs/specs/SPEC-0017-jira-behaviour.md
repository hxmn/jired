# SPEC-0017: Jira behaviour behind the rules, screens and tests

Scope: Jira Cloud and Data Center behaviour that `rules`, `value`, `tui` and the contract tests rely on.

## Sprints and boards

- A board has one running sprint at a time. `tests/schema_contract.rs` closes one before it starts the next.
- Boards over one backlog commonly share a sprint pool. `rules::sprint::check_one_running` counts only a running sprint that is
  the board's own.
- Jira takes both sprint dates or neither. It silently drops an end date sent alone, so `tui::sprint` asks for the start.
- An issue can return to a sprint. `rules::sprint::set_current_sprint` keeps one entry for it, or its history would name the sprint twice.

## Sub-tasks

- In a Cloud team-managed project a story has its epic as `parent`, but an epic's sub-task list holds no stories.
  `rules::subtasks::reconcile` reads the issue type's `subtask` flag.
- Jira lists sub-tasks in creation order. `reconcile` adds missing ones in that order.
- Entries in the list can carry different keys and say the same thing. `reconcile` then keeps the server's entry, so it does not
  count as a change.
- A parent and a sub-task can be read in the same second. `reconcile` then believes the sub-task, the copy a push has just confirmed.

## Search and sharing

- A 400 from search means the query was refused. `rules::filter::check_jql` reports a usage error, exit 2, and saves nothing.
- The API calls sharing with every signed-in user `loggedin`. `rules::filter` accepts it beside `authenticated`.

## Times and durations

- `duedate` and custom date fields hold a date with no time. `value::parse_timestamp` reads it as midnight UTC.
- Jira reads a bare number as minutes only because of an instance setting. `value::parse_duration` refuses it.

## Content formats

- ADF puts a set of marks into one order and takes an image as a link to it. `src/convert/tests.rs` therefore compares the shape of a
  Cloud table, and checks that a second trip changes nothing.
- Wiki markup carries a mention's user, not the name shown for it. A table with mentions is compared by shape.
- Jira links bare issue keys, and they are read back as keys.

## Data Center description and tokens

- Some WADL resources start their path with a slash and some do not. `src/api/datacenter/routes/tests.rs` trims it.
- `getUser` is the method id of both `myself` and `user`, and only one takes `expand`. The test finds an exception by id and parameter.
- An Atlassian API token starts with `ATATT`. `tests/no_secrets.rs` refuses it in fixtures.
