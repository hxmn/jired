# SCENARIO-0022: Doctor repairs

Tests: `tests/e2e/scenario_0022_doctor_repairs.rs`, run by `make e2e`.

In a workspace an older jired left behind, or one that is damaged.

1. Run `jired doctor` over old file names, an old checklist section, a renamed setting, and missing defaults.
2. Run it where one issue cannot be converted, and where there is no workspace.
3. Run it with an account that administers the instance and with one that does not.

Expected:

- The old forms are migrated and the defaults restored.
- One bad issue does not stop the rest, and a missing workspace is reported.
- An administrator is told what the credential reaches. Anyone else sees one quiet line.
