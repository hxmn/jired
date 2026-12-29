# CHOICE-0003: One error type

**Status:** accepted

**Question:** The conventions want `thiserror` enums in libraries and `anyhow` in binaries. jired has one
hand-written error type for both. Is it replaced?

**Options:** `thiserror` enums per module with `anyhow` above them; keep `JiredError`; `anyhow` everywhere.

**Chosen:** keep `JiredError`, and give it `anyhow`'s behaviour: messages without their cause, and `{:#}` for the
chain. The two commands that tell errors apart, `init` and
`transition`, do it by `ErrorKind`, and `anyhow` cannot carry the exit code, details and hint every error
needs. Recorded as [ADR-0087](../../adrs/ADR-0087-one-error-type-with-an-exit-code.md).

**If you choose otherwise:** add an enum per module under `src/`, map each variant to an exit code and hint in
one place, and rewrite ADR-0087.
