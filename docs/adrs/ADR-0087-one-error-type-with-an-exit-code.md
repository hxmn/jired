# ADR-0087: One error type with an exit code

**Status:** accepted, from [CHOICE-0003](../choices/done/CHOICE-0003-one-error-type.md)

## Context

The conventions ask libraries for typed errors, one enum per module, and binaries for `anyhow`. jired is one
program: its library is private ([ADR-0083](ADR-0083-the-library-is-private.md)) and has no caller outside it.
Inside, `init` and `transition` tell errors apart by `ErrorKind`. Every failure has to reach the user with four
things `anyhow` does not carry: an exit code ([ADR-0015](ADR-0015-exit-codes-are-a-contract.md)), a kind,
structured details and a hint.

## Decision

`JiredError` is the error of the whole program and does what `anyhow` would: a message, a source chain, and
`{:#}` to print all of it. `with_source` plays the part of `.context(...)`. A parser whose caller adds the
place returns a plain `String`.

## Consequences

- One type decides the exit code and the `jired/error/1` document.
- `details.cause` is in that document whenever there is an underlying error.
