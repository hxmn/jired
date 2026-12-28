# ADR-0029: TLS without a C toolchain

**Status:** accepted

## Decision

TLS is rustls with the `ring` provider, never aws-lc (`Cargo.toml`, `src/api/http.rs`), so a build needs no C toolchain for it. An untrusted certificate is pinned per workspace on first use, into `.jired/trusted-ca.pem`.

## Where it applies

- [security.md](../security.md)
