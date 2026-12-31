# M17 — a session from a browser window

**Status:** blocked; outline only. **Blocked on:**
[BACKLOG-0001-probe-browser-session.md](BACKLOG-0001-probe-browser-session.md) (P-60, P-61).

**Unblocks, on an instance that keeps no session for a stored credential**
(the probed one): everything behind the secure-administrator prompt —
[M14 part two](BACKLOG-0005-screen-objects.md), the rules half of
[M15](BACKLOG-0006-workflows-as-files.md), the form half of
[M16](BACKLOG-0007-workflows-on-data-center.md).

## What it would be

`jired init --auth browser`: find Chrome or Chromium, open the instance's
login page in a window with a throwaway profile, wait for the person to
finish signing in (single sign-on, second factor, whatever the instance
asks), take the session cookies over the DevTools protocol, store them as the
existing `cookie` credential, close the window. The browser *opens a
session*; it does not click through Jira. Behind a `browser` cargo feature,
in `src/browser/`, used by the command layer only — `api` is handed a
finished connection and never learns a browser exists.

Outline: [PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md) §3 (the third
transport) and §6.

## What is not known

- That cookies read this way work from outside the browser at all (P-60).
  Some deployments bind a session to more than its cookie.
- Which cookies are needed, and how long the session lasts once the window
  is closed (P-61) — this decides whether an admin command needs the window
  kept open, and what jired says when the session has lapsed.
- How WebSudo is raised in such a session: jired has no password to answer
  the prompt with. Either the person passes it in the window, or jired asks
  for the password at the terminal. Decided after the probe shows how long
  an elevation lasts.
- Which crate drives the DevTools protocol, and whether it builds on every
  platform jired ships for.

## Ready when

P-60 and P-61 are answered. Then a milestone file is written with tasks; it
is tested by hand and against a loopback page, never in `make pre-release`.
