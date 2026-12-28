# ADR-0026: The client limits its own rate

**Status:** accepted

## Decision

Client rate limiter (8 rps Cloud / 4 rps DC) + `Retry-After` backoff, 5 retries.

## Where it applies

- [PLAN-0008-attachless.md](../plans/PLAN-0008-attachless.md)
- [SPEC-0001-commands.md](../specs/SPEC-0001-commands.md)
