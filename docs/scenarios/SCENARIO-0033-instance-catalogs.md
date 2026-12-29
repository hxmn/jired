# SCENARIO-0033: Instance catalogs

Tests: `tests/e2e/scenario_0033_instance_catalogs.rs`, run by `make e2e`.

In a workspace on Cloud or Data Center.

1. Run `jired issue-types`, `statuses`, `priorities`, `resolutions` and `link-types`.
2. Narrow them by text, by kind and by project.
3. Run `jired fetch-spec`.

Expected:

- Each lists what the instance has, in its own order where the order means something.
- A project narrows the list to what it can use, and an unknown one is a usage error.
- Data Center writes one file for each REST module it describes. On Cloud the command points at the published description.
