# SCENARIO-0039: Record fixtures

Tests: `tests/e2e/scenario_0039_record_fixtures.rs`, run by `make e2e`.

A server with a project, here replayed from the Cloud fixtures, and an empty directory.

1. Run `jired-record --project PROJ --out DIR`, also with `--json`.
2. Run it without a project or a query, and with a limit that is not a number.

Expected:

- `DIR` holds the recorded files, and the JSON document names each of them.
- A missing or malformed argument is exit 2 and writes nothing.
