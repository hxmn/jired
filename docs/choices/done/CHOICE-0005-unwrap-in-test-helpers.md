# CHOICE-0005: `unwrap` in the helpers of `tests/`

**Status:** accepted

**Question:** Rule 47 says the helpers in `tests/` return a `Result`. Are the existing ones, which `unwrap` and
`assert!`, rewritten?

**Options:** rewrite them, with an `unwrap` at every call; leave them.

**Chosen:** leave them. The helpers are called from almost every end-to-end test, so a `Result` moves one `unwrap`
to thousands of call sites and points at the same line of the same test. Clippy does not report them.

**If you choose otherwise:** change `tests/e2e/workspace.rs` first and the helpers of each scenario after it.
