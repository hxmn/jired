//! The end-to-end suite: the built `jired` against recorded fixtures.
//!
//! One module per scenario, described by the document of the same number in
//! `docs/scenarios/`.

mod sandbox;
mod workspace;

mod scenario_0003_set_up_workspace;
mod scenario_0004_pull_issues;
mod scenario_0005_push_edits;
mod scenario_0006_read_only_regions;
mod scenario_0007_conflicts_and_recovery;
mod scenario_0008_command_output;
mod scenario_0009_comments_and_worklogs;
mod scenario_0010_transitions_and_assignees;
mod scenario_0011_create_issues;
mod scenario_0012_issue_links;
mod scenario_0013_reports;
mod scenario_0014_attachments;
mod scenario_0015_history_log;
mod scenario_0016_clean_and_reset;
mod scenario_0017_find_and_edit_issues;
mod scenario_0018_sprints;
mod scenario_0019_sub_tasks;
mod scenario_0020_custom_fields;
mod scenario_0021_credentials_and_config;
mod scenario_0022_doctor_repairs;
mod scenario_0023_checklists;
mod scenario_0024_grouping_folders;
mod scenario_0025_watch_issues;
mod scenario_0026_versions;
mod scenario_0027_saved_filters;
mod scenario_0028_permission_scheme_file;
mod scenario_0029_users_and_groups;
mod scenario_0030_project_roles;
mod scenario_0031_permission_schemes;
mod scenario_0032_screens;
mod scenario_0033_instance_catalogs;
mod scenario_0034_many_workspaces;
#[cfg(unix)]
mod scenario_0035_interactive_terminal;
mod scenario_0036_secrets_stay_secret;
mod scenario_0037_json_schemas;
mod scenario_0038_large_workspace;
mod scenario_0039_record_fixtures;
