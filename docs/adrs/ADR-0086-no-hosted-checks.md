# ADR-0086: No hosted checks

**Status:** accepted, from [CHOICE-0001](../choices/done/CHOICE-0001-what-runs-in-ci.md)

## Context

The test workflow was removed on purpose ([ADR-0032](obsolete/ADR-0032-no-ci-service.md)). The conventions ask
for two things of CI: a daily check of security advisories, and every test before a merge. jired has no merges:
work is pushed to `main` after the local checks have passed.

## Decision

- The gates are local. [ADR-0089](ADR-0089-what-each-gate-checks.md) says what each one runs.
- `.github/workflows/release.yml` is the only hosted workflow, and it checks nothing.

## Consequences

- An advisory is noticed at the next `make pre-release`, not within a day.
- macOS and Windows are checked by nothing but the release build. Most of the failures the old workflow found
  from September 2026 on were on those two.
