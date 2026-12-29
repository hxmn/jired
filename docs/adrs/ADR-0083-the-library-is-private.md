# ADR-0083: The library is private

**Status:** accepted

## Context

jired is one package with a library and two binaries. The library exported every module, so the compiler took
each `pub` item for something another crate might call. It could not say that an item had no caller, and the
public documentation rules applied to 2,300 items nobody outside the package can use.

## Decision

The library exports `main` and, with the `fixtures` feature, `record`. Every module is private. The binaries
call those two functions and nothing else, and the package is not published to crates.io.

## Consequences

- The compiler reports unused code. Making the modules private found some 45 functions, fields and constants
  with no caller, among them one Data Center route.
- Tests that need the inside of the library are unit tests: the route table against the WADLs, the conversion
  properties, and the exit-code table. End-to-end tests run the binary only.
- An item only tests use carries `#[cfg(test)]`.
