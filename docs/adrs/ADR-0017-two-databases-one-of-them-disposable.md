# ADR-0017: Two databases, one of them disposable

**Status:** accepted

## Decision

Two DBs: `session.db` precious/0600, `state.db` deletable cache (+ push journal).

## Where it applies

- [architecture.md](../architecture.md)
- [SPEC-0001-commands.md](../specs/SPEC-0001-commands.md)
