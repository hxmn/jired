# SCENARIO-0037: JSON schemas

Tests: `tests/e2e/scenario_0037_json_schemas.rs`, run by `make e2e`.

In a workspace on Cloud and in one on Data Center.

1. Run `jired schema` and compare it with `schemas/`.
2. Run each command with `--json` and validate the document, and the errors of failing ones.
3. Validate the frontmatter of a written issue file.

Expected:

- The command lists exactly the published schemas.
- Every document, error and frontmatter matches the schema it names.
