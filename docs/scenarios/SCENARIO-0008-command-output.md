# SCENARIO-0008: Command output

Tests: `tests/e2e/scenario_0008_command_output.rs`, run by `make e2e`.

Any command, in any directory.

1. Run commands with `--json`, `--fields`, `--json-compact`, `--quiet` and `--silent`, also when they fail.
2. Run them with each colour flag, and with another `TZ`.
3. Close stdout, or the pipe reading it, while a command writes.
4. Run `jired version`, also with its changelog.
5. Run `jired` and `jired-record` with `--version`, `--changelog`, `--full-changelog`, `--help` and `--agents-help`, also
   beside a command.

Expected:

- With `--json` stdout holds one document and stderr holds only the structured error; without it a person reads the narration on stdout.
- Printed times follow the reader's time zone, and JSON times do not.
- A closed pipe is not an error, and a closed stdout keeps the exit code.
- The version names the commit, the build time and the changelog the binary was built from.
- Both binaries describe themselves with the same flags, without a workspace or a server, and run no command.
