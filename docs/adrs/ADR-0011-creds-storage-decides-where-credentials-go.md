# ADR-0011: creds.storage decides where credentials go

**Status:** accepted

## Decision

Credentials go where `creds.storage` says: the keychain, `.jired/session.db` or the shared user file. The two file stores hold a scrypt(`JIRED_SECRET_KEY`) → XChaCha20-Poly1305 blob, plaintext only with `--insecure-store`; a store that cannot work here is an error, never a quiet downgrade.

## Where it applies

- [architecture.md](../architecture.md)
- [security-testing.md](../security-testing.md)
