# SCENARIO-0036: Secrets stay secret

Tests: `tests/e2e/scenario_0036_secrets_stay_secret.rs`, run by `make e2e`.

In a workspace whose token is a known string.

1. Set up, pull, and run read-only commands with `JIRED_LOG=trace`; search the output, the configuration and the session database for the token.
2. Run a command with `--insecure`.
3. Loosen the mode of `.jired/session.db` and run a command.

Expected:

- The token is in none of them.
- Every run with certificate checks off says so.
- The database is readable by its owner only, and jired repairs a loosened mode.
