# ADR-0066: Time reports use the server's seconds and the account that booked them

**Status:** accepted

## Context

A worklog's text, such as `1d`, depends on the instance's working day. Display names change. Staged entries
have no server data yet.

## Decision

A time report uses the server's count and account wherever it has them, and reads the file's text only for time
that has not been pushed or was edited since.

## Consequences

- `report::TimeReport::build_with` prefers the server's seconds. Taking `1d` for 8h counted an 8-hour entry on a
  7.5-hour instance as 8.5.
- `report::TimeReport::build_with` matches people by account, and by name only where no account is known. A person seen
  under several names gets the newest one.
- `report::TimeReport::build_with` treats a staged entry with no start as booked now, because a push will date it so.
- `report` bounds its walk up the parents to 32 steps, so a cycle in the data cannot loop for ever.
- `report::format_hm` keeps 40 hours as `40h`. A day is an instance setting, so hours are not turned into days.
