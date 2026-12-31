# ADR-0089: What a commit, a push and a release must pass

**Status:** provisional, from [CHOICE-0007](../choices/CHOICE-0007-what-each-gate-checks.md)

## Context

The conventions name three gates and give the first two a budget: 10 seconds for a commit, 1 minute for a push.
There are no hosted checks ([ADR-0086](ADR-0086-no-hosted-checks.md)). On the development machine, after an edit
to one source file, the formatting and the dependency check take 5 seconds, clippy about 10 more, clippy and the
unit tests together about 35, and the end-to-end tests over a minute.

## Decision

- `make pre-commit`, run by the hook: the formatting, and the versions, licences and sources of the dependencies.
- `make pre-push`, run by the hook: the formatting, `make lint` and `make test`.
- `make pre-release`, run by hand before a release is pushed: every check, with the advisories, the slow tests
  and the build of the API documentation.

## Consequences

- A commit may hold code that does not compile. The push that carries it is refused.
- The end-to-end tests run in no hook. Whoever changes behaviour runs `make e2e` before pushing.
- A build from an empty target directory exceeds both budgets.
