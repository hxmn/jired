# Backlog — work that is waiting on something

What cannot be started yet, and exactly what it is waiting for. One file per
item. Work that *can* be started is not here: it is a milestone file under
[../plan/milestones/](../plan/milestones/) or an entry in
[../plan/open-items.md](../plan/open-items.md); for the administration work,
[../plan/admin-handoff.md](../plan/admin-handoff.md) §2 says what is left —
only M10.6 against `loopback`.

**An item here is not to be built, and not to be designed in detail, until
its "Blocked on" line is false.** Each waits on an answer only a live Jira can
give; a task list written before the answer describes a server that may not
exist. When an item is unblocked: write the answers into
[../plan/instance-admin.md](../plan/instance-admin.md) §4, write (or complete)
its milestone file in the form of
[m11-users-groups.md](../plan/archive/m11-users-groups.md), move the item
out of this folder in the same commit, and take its row out of the table
below.

## The items

| Item | What | Blocked on |
|---|---|---|
| [probe-browser-session.md](probe-browser-session.md) | Probe, Phase I: take a session out of a browser window and see what it can reach | A person at a desktop, signing in |
| [probe-write-phases.md](probe-write-phases.md) | Probe, Phases D–H: every experiment that writes | A throwaway Data Center; a Cloud sandbox |
| [m17-browser-session.md](m17-browser-session.md) | M17 — `jired init --auth browser` | probe-browser-session |
| [m10.6-websudo-live.md](m10.6-websudo-live.md) | M10.6 — the WebSudo handshake, seen to work on a live server | probe-write-phases, or M17 |
| [m14-part-two-screen-objects.md](m14-part-two-screen-objects.md) | M14 part two — creating screens and schemes, changing which screen an issue type uses | probe-write-phases; M10.6; on the existing instance, M17 |
| [m15-workflows-as-files.md](m15-workflows-as-files.md) | M15 — workflows as files; written on Cloud | probe-browser-session (to read a workflow's rules); probe-write-phases (Cloud) |
| [m16-workflows-on-data-center.md](m16-workflows-on-data-center.md) | M16 — creating and editing workflows on Data Center | probe-write-phases; M15 |
| [convert-to-subtask.md](convert-to-subtask.md) | Converting an issue to a sub-task and back on Data Center: the Convert wizard, by form posts or a headless browser | P-70, a write on the existing instance with the user's go-ahead; if it fails, M17 too |
| [unverified-wire-details.md](unverified-wire-details.md) | What M9 and M12–M14 send that no server has been seen to accept | probe-write-phases |

```
a person at a desktop ──► probe-browser-session ──► M17 ──┬─► M15 (rules on Data Center)
                                                          ├─► M14 part two, on the existing instance
                                                          ├─► M10.6, seen live
                                                          └─► convert-to-subtask, if P-70 fails
a throwaway Data Center ─┬► probe-write-phases ──┬─► M14 part two
a Cloud sandbox ─────────┘                       ├─► M15 (Cloud) ──► M16
                                                 ├─► M10.6, seen live
                                                 └─► unverified-wire-details
```

## What a person has to provide

Three things unblock everything in this folder. None can be supplied by an
agent.

1. **Twenty minutes at a desktop**, to sign in to the existing instance —
   second factor and all — in a browser window the probe opens. Read-only on
   the instance.
2. **A throwaway Jira Data Center** of the same version (10.7.4) in Docker,
   with an evaluation licence and its setup wizard finished, and the
   go-ahead to write to it. Nothing in the write phases ever runs against the
   existing instance.
3. **A Cloud sandbox site** — the one
   [../plan/cloud-live-test.md](../plan/cloud-live-test.md) provisions — with
   an administrator's e-mail and API token.

## Why the existing instance cannot unblock more

Found by the probe on 2026-12-02
([../plan/instance-admin.md](../plan/instance-admin.md#answers-so-far)): that
server keeps **no session** for a credential sent in a header — a personal
access token or a password. The REST sign-in is refused because two-step
verification is on, and the secure-administrator (WebSudo) prompt accepts the
password and forgets the elevation on the next request. So nothing behind
that prompt — the workflow XML export, the screen scheme pages, every admin
form — can be reached there with a stored credential. Public REST and the
project settings pages are unaffected, which is why M11–M13 and M14's part
one were built without waiting (0.44.0, 0.45.0).
