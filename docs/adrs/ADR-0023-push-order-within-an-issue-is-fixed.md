# ADR-0023: Push order within an issue is fixed

**Status:** accepted

## Decision

Push order per issue: create → fields → assignee → parent move → description → sprint move → transition → comments → worklogs → sub-task transitions → attachments → comment deletions; `NEW-` issues before existing ones.

## Where it applies

- [architecture.md](../architecture.md)
- [SPEC-0001-commands.md](../specs/SPEC-0001-commands.md)
- [sync-algorithm.md](../sync-algorithm.md)
