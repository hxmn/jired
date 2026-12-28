# M10.6 — the WebSudo handshake, seen to work

**Status:** specified, and buildable against the loopback server; **its
success has not been seen on any live Jira.** **Blocked on (for that):**
[BACKLOG-0002-probe-write-phases.md](BACKLOG-0002-probe-write-phases.md) (Phase B on the throwaway
instance), or [M17](BACKLOG-0003-browser-session.md).

The task is in
[PLAN-0010-admin-foundation.md](../plans/PLAN-0010-admin-foundation.md).

## What is known

On the probed 10.7.4 (2026-12-02): the prompt's form is
`/secure/admin/WebSudoAuthenticate.jspa` with `webSudoPassword`,
`webSudoDestination`, `webSudoIsPost`, `atl_token`; a correct answer is a
`302` to the destination with `X-Atlassian-WebSudo: Has-Authentication` and a
new `JSESSIONID`. **And the next request met the prompt again**, because that
server keeps no session for a credential sent in a header.

So on that instance the handshake can only end in its refusal: *"this server
keeps no session for a stored credential … sign in through a browser"*.

## What is not known

- Whether an instance **without** two-step verification keeps the session for
  a basic credential, so that the repeated request arrives at the page. This
  is the one case in which the handshake succeeds without a browser.
- With a cookie session from a browser (M17): which request raises WebSudo
  when jired holds no password.

## Why it is here although it can be built

Building it now is allowed (handoff §2, row 7) and gives M17 the refusal
message it needs. But no admin form can be posted on the strength of it until
one of the two unknowns is answered — M14's part two is its first real user —
so "done" for this task includes a live run, and that is what waits.
