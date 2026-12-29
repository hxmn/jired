# SCENARIO-0021: Credentials and configuration

Tests: `tests/e2e/scenario_0021_credentials_and_config.rs`, run by `make e2e`.

In a workspace and outside one.

1. Set, add and read settings with `jired config`, including unknown settings and wrong values.
2. Break the configuration file and run the commands that repair it.
3. Store the credential in each store, change `creds.storage`, and run `jired doctor`.
4. Set up a second workspace on the same server.

Expected:

- Mistakes are named and nothing wrong is stored. A broken file does not lock out what mends it.
- The credential moves to the store that was asked for. An unavailable keychain is refused and not downgraded.
- The second workspace reuses a credential kept in the user's store.
