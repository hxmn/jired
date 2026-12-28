# ADR-0008: Concurrency is a compare before the write

**Status:** accepted

## Decision

Optimistic concurrency = GET `updated` → compare base → PUT (no server CAS exists); the remote is newer when its `updated` is later at whole-second precision.

## Where it applies

- [architecture.md](../architecture.md)
- [security-testing.md](../security-testing.md)
- [SPEC-0001-commands.md](../specs/SPEC-0001-commands.md)
- [sync-algorithm.md](../sync-algorithm.md)
