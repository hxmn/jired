# SPEC-0014: Platform differences in the end-to-end tests
Scope: Windows, macOS and Unix behaviour that decides how the end-to-end suite sets up or gates a test.
## Windows
- The time zone comes from the system, not from the `TZ` variable. Tests that set `TZ` are not built on Windows (`printed_times_follow_the_readers_timezone_and_json_does_not`, `a_worklog_start_time_is_read_in_the_readers_timezone`).
- The user config directory comes from the shell, not from the environment, so a test cannot give it one of its own. Tests that need their own user config are not built on Windows (`doctor_moves_the_credential_when_creds_storage_changes`, `a_second_workspace_reuses_a_credential_from_the_user_config_store`, `config_works_before_a_workspace_exists`).
- System error texts differ: writing over a directory says "Access is denied" on Windows and "Is a directory" on Unix. jired reports the system's words. The test checks the file name before the reason and not the reason itself (`an_unwritable_file_is_named_in_the_json_error`).
## macOS
- The user config directory is under `HOME`, and `XDG_CONFIG_HOME` is ignored. Linux follows `XDG_CONFIG_HOME`. Tests set both, and ask `jired config path --global` where the directory is.
- The temp directory is reached through a symlink, `/var` to `/private/var`. Paths are compared after `canonicalize`, not as text (`fetch_spec_writes_one_file_per_described_rest_module`).
## Pipes
- `head -1` exits after one line, and the writer gets `EPIPE` on its next write. `json` treats a broken pipe as a normal end. The test runs a real `sh -c '... | head -1'` because that is the shape of the problem (`a_closed_pipe_is_not_an_error`).
