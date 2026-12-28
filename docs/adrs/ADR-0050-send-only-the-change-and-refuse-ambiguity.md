# ADR-0050: Send only what was asked to change, and refuse an ambiguous name
**Status:** accepted
## Context
Sprints, versions and filters are shared by a team. Their update calls merge, so a field left out keeps its value. Names repeat, and a number can be one object's id and another's name.
## Decision
An update carries only the fields the command changes. A name that has two readings is refused with the candidates. Where there is no single answer, jired says so rather than choosing the first.
## Consequences
- `cli::cmd::sprint::start` does not resend dates the sprint already has. What is not sent is what the sprint keeps. Pinned by `starting_a_sprint_sets_its_state_and_leaves_the_rest_alone`.
- `cli::cmd::sprint::edit` with a goal sends the goal and no state, so editing does not start a sprint. An empty goal clears it. An empty name is refused: a sprint without a goal is ordinary, one without a name is nothing to point at. Pinned by `a_sprints_goal_and_dates_can_be_changed_after_it_is_made`.
- `cli::cmd::release::ship` does not resend a release date that is already set. Pinned by `shipping_a_version_names_what_is_unfinished_and_can_move_it_on`.
- An update that changes nothing sends nothing, and an edit with no flags is a usage mistake reported before any request. Pinned by `cloud_lists_owned_and_starred_filters_and_stars_with_its_own_call`.
- `jired boards` leaves `project_key` null for a board whose filter spans two projects. Naming the first would be a guess that a script then acts on. A board that does not answer is null too, and does not fail the listing. Pinned by `a_data_center_board_is_placed_from_its_project_listing` and `boards_says_which_project_each_board_belongs_to`.
- A number that is one sprint's id and another's name is refused, and so is a filter name with two matches. Pinned by `a_sprint_number_that_is_one_sprint_s_id_and_another_s_name_is_refused` and `a_filter_name_that_could_be_two_filters_is_refused_with_their_ids`.
- Sprint names resolve through the sprint cache, so tests that use a name fetch first. A sprint jired created is in the cache at once. Pinned by `a_sprint_just_created_can_be_pushed_into_without_a_fetch`.
- Closing a sprint names the unfinished issues. Carrying them over is a real move, not a staged one, and a closed sprint is refused as the target because it would strand them again. Pinned by `closing_a_sprint_names_what_it_would_strand_and_can_carry_it_over` and `a_sprint_that_cannot_be_closed_says_so_before_sending`.
- `sync::push::unknown_versions` compares version names without regard to case, as the server does, so a refusal over case alone would be jired's own.
