# ADR-0027: Data Center routes are a checked table

**Status:** accepted

## Decision

Data Center routes come from a hand-written table (`src/api/datacenter/routes.rs`), named by the WADL's own method ids and checked against the vendored 10.7.4 description by a test (`src/api/datacenter/routes/tests.rs`); no codegen, since the WADL carries no payload schema.

## Where it applies

- [architecture.md](../architecture.md)
- [PLAN-0006-datacenter-spec-client.md](../plans/PLAN-0006-datacenter-spec-client.md)
- [security-testing.md](../security-testing.md)
