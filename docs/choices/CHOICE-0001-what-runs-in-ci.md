# CHOICE-0001: What runs in CI

**Status:** pending

**Question:** The conventions want CI to run the advisory check daily and all tests before a merge. The test
workflow was removed on purpose in 0.39.22. Does it come back?

**Options:** bring back the whole test matrix; add only the daily advisory check; add nothing.

**Chosen:** only the daily advisory check. It needs a schedule, which nothing local gives, and it does not undo
the earlier decision. `make ci` already runs every test before a push, and nothing is merged.
Recorded as [ADR-0086](../adrs/ADR-0086-hosted-ci-audits-and-does-not-test.md).

**If you choose otherwise:** add a workflow that runs `make lint test-all e2e-all` on every push, or delete
`.github/workflows/audit.yml`; then rewrite ADR-0086.
