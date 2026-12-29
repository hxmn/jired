# SCENARIO-0012: Issue links

Tests: `tests/e2e/scenario_0012_issue_links.rs`, run by `make e2e`.

In a pulled workspace on Cloud or Data Center.

1. Run `jired link` and `jired unlink`, or edit the lines under `## Links`; push.
2. Add links on both sides and pull.
3. Add web links, links on a new issue, and a chain of links across several issues.
4. Use a link direction the instance does not have.

Expected:

- Each changed line becomes its own call, and links on a new issue go out after its create.
- The pull keeps the links added on both sides.
- The unknown direction is refused when the push is planned.
