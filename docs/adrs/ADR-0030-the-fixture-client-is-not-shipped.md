# ADR-0030: The fixture client is not shipped

**Status:** accepted

## Decision

The `fixtures` feature is off in `cargo install` builds and on only for the tests (`Cargo.toml`). Left on, a stray `JIRED_FIXTURES` in a shell made `init` accept any token and `push` report success with nothing sent.

## Where it applies

- [security-testing.md](../security-testing.md)
