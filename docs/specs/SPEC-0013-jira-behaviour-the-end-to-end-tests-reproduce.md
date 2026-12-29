# SPEC-0013: Jira behaviour the end-to-end tests reproduce
Scope: how Jira Cloud and Jira Data Center behave where the end-to-end suite scripts the fixture client or asserts an unusual request.
## Fields and users
- A Cloud site can have two story-point fields: `Story Points` for company-managed boards and `Story point estimate` for team-managed ones. `/field` can list either first. A live run bound the first and lost the board's estimate. jired follows the field the issue and its screen use, and the test lists the team-managed field first to keep that order covered (`story_points_follow_the_field_the_issue_and_its_screen_use`). A field named by its id on a create comes back as `story_points`, and `--verify` looks for it there.
- The assignee has a route of its own. It clears with a null on the id, such as `{"accountId": null}`. A bare `null` is what a `fields` payload clears with, and is not used here. The assignee never travels in `fields`, which fails on an instance whose edit screen lacks it (`assign_none_clears_the_field_and_pushes_a_null`, `an_assignee_edit_is_its_own_call_on_the_assignee_route`).
- Cloud identifies a user by account id, Data Center by username.
- A user can exist on the instance and still not be assignable to an issue. `assign` searches the assignable users.
- Custom field ids differ per instance, so jired resolves them by name through `/field`.
- Data Center returns a sprint as a stringified Java object. jired reads the name out of it (`data_center_custom_fields_are_mapped_by_name`).
## Links and versions
- For "A is blocked by B", B is the `inwardIssue` of `POST /issueLink`. A link is deleted by its own id, read from the base snapshot.
- A web link needs a title. When none is given jired sends the URL, which is what Jira uses (`web_links_go_out_on_data_center_too`).
- `POST version` takes `projectId` on both deployments. Cloud documents the project key spelling as deprecated, so jired sends the id (`a_version_can_be_created_listed_renamed_released_and_archived`).
- The version update merges, so jired sends only the change.
- Version names match without regard to case.
## Boards and sprints
- Jira takes both sprint dates or neither. An end date alone is silently dropped, so jired refuses it (`the_values_a_sprint_cannot_do_without_are_checked_without_a_terminal`).
- A new sprint is `future`, one sprint can be active per board, and `originBoardId` is a number.
- Data Center leaves `location` out of a board's configuration, which holds only the filter and columns there. jired reads the board's project listing instead (`a_data_center_board_is_placed_from_its_project_listing`).
- Data Center moves a sub-task to another parent through the Move wizard page. `PUT /issue` with `parent` answers success and changes nothing, so the parent leaves the field payload (`a_sub_task_moves_to_another_parent_on_data_center`).
## Search, listings and filters
- Cloud's search index can lag behind an issue. A named fetch reads by key and must work when search answers nothing useful (`a_named_issue_is_read_by_key_and_a_missing_one_is_said`).
- Cloud's status search spells a category `IN_PROGRESS` where the key is `indeterminate`. `api::catalog` reads both as the key (`statuses_carry_the_category_list_takes`).
- Data Center gives issue types no hierarchy number, so `hierarchy_level` is null there (`issue_types_lists_every_type_by_name`).
- A team-managed project's own issue type carries the project in its scope.
- Data Center stars a filter with a field of the filter, and finds filters by name only among the starred ones. Cloud stars with a call of its own and also lists owned filters.
- Jira refuses a second filter of the same name. jired refuses it first and names the one in the way.
- A permission grant to a role stores the role's id.
- Watching uses the watcher route, with the account of the credential in the body.
## API description files
- Jersey 2 puts the REST module in the WADL's `base` URL and nests the resources under it. The flat `path="api/2/search"` of an older Jira does not occur, so the test looks for the method id `searchUsingSearchRequest` (`fetch_spec_writes_one_file_per_described_rest_module`).
- The board and sprint commands use the Agile API, so `fetch-spec` writes its WADL as well as the platform's.
