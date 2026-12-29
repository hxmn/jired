# CHOICE-0001: What runs in CI

**Status:** accepted, changed to: no hosted checks at all

**Question:** The conventions want CI to run the advisory check daily and all tests before a merge. The test
workflow was removed on purpose in 0.39.22. Does it come back?

**Options:** bring back the whole test matrix; add only the daily advisory check; add nothing.

**Chosen at first:** only the daily advisory check. It needs a schedule, which nothing local gives, and
it does not undo the earlier decision. `make ci` already runs every test before a push, and nothing is merged.

**Chosen:** nothing. `make ci` runs the advisory check too. Recorded as
[ADR-0086](../../adrs/ADR-0086-no-hosted-checks.md).

**If you choose otherwise:** add a workflow that runs `make lint test-all e2e-all` on every push, or one that
runs `make audit` every day; then rewrite ADR-0086.
