# ADR-0032: No CI service

**Status:** accepted

## Decision

`make ci`, run by hand, is the gate before a push to `main`. The only hosted workflow is `.github/workflows/release.yml`, and it runs no tests.

## Where it applies

- [security-testing.md](../security-testing.md)
