# ADR-0038: Pin the last certificate the server offers

**Status:** accepted

## Context

An internal instance can use a private CA. `tls::inspect` reads the certificates the server offers so that
one of them can be pinned. The leaf of an internal instance is rotated within months.

## Decision

Pin the last certificate of the chain the server sent, not the leaf.

## Consequences

- `tls::inspect` pins `chain.last()`. When that is a CA certificate, the pin still works after the leaf is
  rotated. When the server sends only its leaf, the leaf is what gets pinned.
- `tls::describe` parses the pinned certificate and drops the result. This fails early on something unreadable;
  the DER bytes are what gets pinned.
- `tls::subject_names` falls back to the common name when a certificate has no SAN. An internal CA may still
  issue such certificates, and the name is all the user has to go on.
