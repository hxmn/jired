# ADR-0061: Reuse only a credential that can be read back, and keep its files private

**Status:** accepted

## Context

A token can be in the OS keychain, in the shared user file or in the workspace's `session.db`.
A stored entry can exist and still be unreadable. Other tools can put files in the same
configuration directory, or loosen its permissions.

## Decision

A credential is offered for reuse only after it has been read back. Files that hold credentials
are private to their owner, and jired repairs them when they are not.

## Consequences

- `auth::existing` skips a user-file entry that is missing or cannot be decrypted. Such an entry is
  worse than none: it would be reported as reused, then fail at the first request.
- `auth::store` prefers the keychain when `creds.storage` is unset, and falls back to this workspace.
- `auth::load` reads a user-config credential from the shared file. The workspace row only points at it.
- `auth::crypt` sets scrypt to about 16 MiB of memory (`log_n` 14, `r` 8, `p` 1). That makes offline
  guessing costly without making a CI run feel stalled.
- `auth::user_store::save` restricts the directory even if other tools keep files there. It replaces an
  older, looser file instead of reusing it.
- `auth::user_store::load` repairs a file that other users can read, and warns: that is a finding, not a detail.
  `tests/no_secrets.rs` checks the same repair for the session database.
- `config::Resolver::describe` reports a secret as present or absent and never prints it.
