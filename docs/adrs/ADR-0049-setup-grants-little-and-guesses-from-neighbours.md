# ADR-0049: Setup grants only read commands and shares settings between neighbours
**Status:** accepted
## Context
`init` writes agent permissions and can start from the workspaces beside it. A directory that holds several workspaces is not a workspace itself.
## Decision
Setup allows agents the commands that cannot change anything, and nothing else. `init` takes the server from neighbouring workspaces when they all use the same one. Commands run in the holding directory work across it or name the workspaces to choose from.
## Consequences
- `cli::cmd::init_agents::codex_rules` writes only `allow` rules. A `prompt` or `forbidden` rule would be jired overruling a decision that is the user's. An agent that has to ask before every `jired status` is one nobody uses, so the read commands are granted. Pinned by `init_creates_the_workspace_and_agent_files`.
- `cli::cmd::init::neighbours` looks at the workspaces beside the new one. A test that expects a missing server has to run in a directory of its own: in the shared temp directory `init` would take another test's server and ask for a token instead. Pinned by `a_missing_required_value_exits_7_and_names_it`.
- A failed `init` removes what it made and leaves an existing directory in place, so the next `init` starts clean. Pinned by `a_failed_init_leaves_the_directory_as_it_was`.
- `doctor --all-workspaces` checks across the workspaces when each was last fetched. A test of a healthy run has to pull them first. Pinned by `doctor_all_workspaces_runs_each_doctor`.
- One workspace whose credential can be lent is enough for an instance command. Pinned by `a_credential_kept_in_one_workspace_is_not_lent`.
- The hint in a holding directory offers `--all-workspaces` only for commands that take it. `push` does not. `doctor` finds its workspace another way and must fail with the same hint. Pinned by `a_workspace_command_in_the_holding_directory_says_which_to_run_it_in` and `a_write_still_needs_a_workspace`.
- `init-agents` in the holding directory writes a root block and no `.jired/`, so nothing reads it as a stale workspace block. Pinned by `init_agents_in_the_holding_directory_writes_the_root_files`.
