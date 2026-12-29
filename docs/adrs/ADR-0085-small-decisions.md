# ADR-0085: Small decisions

**Status:** accepted

Decisions of a line or two that do not need a record of their own. Add to the lists; a decision that grows
an argument gets its own ADR.

## Dependencies

A dependency already in the lockfile through another crate costs nothing to name, and is preferred.

- `zeroize` and `unicode-width` were in the tree already, through `secrecy` and `ratatui`.
- `nix` is the version `rexpect` uses, and is needed only by the pseudo-terminal tests.
- `roxmltree` reads the vendored WADLs in one unit test. It is pure Rust with no dependencies.
- `jsonschema` runs without its default features, which bring in an HTTP client and a C toolchain.
- Default features are off wherever they pull in something jired does not use: the calendar widget and the
  macros of `ratatui`, the WebAssembly parts of `chrono`, `rusqlite` and `indicatif`, the forking of
  `proptest`.

## Duplicate versions

`cargo deny` fails on two versions of one crate. `deny.toml` skips the older versions that a dependency still
asks for, each with the crate that wants it. All of them are build-time macros or thin platform bindings, so
they cost compile time and not behaviour.
