# ADR-0037: Writes are planned as data and read back

**Status:** accepted

## Context

`--dry-run` has to show the request a write really sends. Some request bodies come from Atlassian's reference
and not from a recording, so they can be wrong.

## Decision

Calls that change filters, the directory, roles, screens and permission schemes are built as `Call` values.
A dry run prints them and a write sends them. The result is read back from the server.

## Consequences

- `filter::Call::new` puts `{id}` back after URL encoding. In a dry run `%7Bid%7D` reads as a bug in the
  request, not as the id that will be given.
- `Rest::create_filter` plans again with the id the server gave, because the follow-up calls address it.
- `Rest::update_filter` reads the filter again. On Cloud the star is a second call, which the answer to the
  `PUT` predates.
- These bodies came from Atlassian's reference, not from a recording. The read-back is what would show one to be wrong:
  - `directory.rs`: the members of `createUser`, `active` in `updateUser`, `name` in `addUserToGroup`.
  - `roles.rs`: a member is added by username in `{"user": [...]}` and removed with `?user=`.
  - `screens.rs`: `moveField` takes a bare field id in `after`; `moveTab` counts from 0. The calls are the same
    on both deployments.
  - `permissions.rs`: a `POST` with `permissions` creates the scheme with those grants; a `PUT` without them
    leaves the grants alone.
