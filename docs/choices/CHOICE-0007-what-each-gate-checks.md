# CHOICE-0007: What each gate checks

**Status:** pending

**Question:** `make check` ran the formatting, the lints and the unit tests on every commit, and `make ci` every
check before a push. Which checks go into `pre-commit` (10 seconds) and `pre-push` (1 minute)?

**Options:** clippy in `pre-commit`, which alone takes the 10 seconds; the end-to-end tests in `pre-push`, which
alone take the minute; only what fits.

**Chosen:** only what fits: the formatting and the dependency check on a commit, the formatting, the lints and the
unit tests on a push, everything before a release. Recorded as
[ADR-0089](../adrs/ADR-0089-what-each-gate-checks.md).

**If you choose otherwise:** change the prerequisites of `pre-commit` and `pre-push` in the `Makefile`, and
ADR-0089.
