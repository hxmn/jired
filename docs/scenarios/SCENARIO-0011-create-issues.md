# SCENARIO-0011: Create issues

Tests: `tests/e2e/scenario_0011_create_issues.rs`, run by `make e2e`.

In a pulled workspace.

1. Run `jired create` with a summary and other fields, from a template, and `--like` another issue; push.
2. Lose the answer to the create, or fail the read that follows it, and push again.
3. Leave out the summary, and set a field the create screen lacks.

Expected:

- A local file is written first, and the push turns it into a real issue with every field the file carries.
- The next push finishes an unfinished create and makes no second issue.
- Missing or impossible fields are refused before the issue is made.
