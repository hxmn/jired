# ADR-0086: Hosted CI audits the dependencies and does not test

**Status:** provisional, from [CHOICE-0001](../choices/CHOICE-0001-what-runs-in-ci.md)

## Context

The test workflow was removed on purpose ([ADR-0032](obsolete/ADR-0032-no-ci-service.md)). The conventions
ask for two things of CI: a daily check of security advisories, and every test before a merge. Advisories
appear without a commit, so no local gate can catch them in time. jired has no merges: work is pushed to
`main` after `make ci` has passed.

## Decision

- `.github/workflows/audit.yml` runs `make audit` once a day.
- `make ci`, run by hand before a push to `main`, stays the gate for everything else.

## Consequences

- A new advisory shows up as a failed workflow within a day.
- The tests run only on the machine of whoever pushes. macOS and Windows are still checked by nothing but the
  release build.
