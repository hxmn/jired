# ADR-0084: Unsafe code only in the pseudo-terminal tests

**Status:** accepted

## Context

The interactive tests run jired inside a pseudo-terminal. Two things have to be true before the child's first
instruction: the terminal has a size, and it echoes. Setting either from the parent races the child
([SPEC-0018](../specs/SPEC-0018-terminals-os-crates.md)). `CommandExt::pre_exec` runs code between `fork`
and `exec`, and it is `unsafe`.

## Decision

`unsafe` is allowed in the two `pre_exec` calls of the interactive tests and nowhere else. Each makes only
async-signal-safe calls on the child's own stdin, and says so in a `SAFETY` comment.

## Consequences

- The shipped binary holds no `unsafe` of its own. The lint baseline warns about any that appears.
- Another use of `unsafe` needs a new ADR.
