# Backlog

One file per item: first what cannot be started yet, and exactly what it is
waiting for, then what is [ready to pick up](#ready-to-pick-up). For the
administration work,
[PLAN-0021-administration-handoff.md](../plans/PLAN-0021-administration-handoff.md) §2 says what is left —
only M10.6 against `loopback`.

**A blocked item is not to be built, and not to be designed in detail, until
its "Blocked on" line is false.** Each waits on an answer only a live Jira can
give; a task list written before the answer describes a server that may not
exist. When an item is unblocked: write the answers into
[PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md) §4, write (or complete)
its milestone file in the form of
[PLAN-0011-users-groups.md](../plans/PLAN-0011-users-groups.md), move the item
out of this folder in the same commit, and take its row out of the table
below.

## Blocked

| Item | What | Blocked on |
|---|---|---|
| [BACKLOG-0001-probe-browser-session.md](BACKLOG-0001-probe-browser-session.md) | Probe, Phase I: take a session out of a browser window and see what it can reach | A person at a desktop, signing in |
| [BACKLOG-0002-probe-write-phases.md](BACKLOG-0002-probe-write-phases.md) | Probe, Phases D–H: every experiment that writes | A throwaway Data Center; a Cloud sandbox |
| [BACKLOG-0003-browser-session.md](BACKLOG-0003-browser-session.md) | M17 — `jired init --auth browser` | probe-browser-session |
| [BACKLOG-0004-websudo-live.md](BACKLOG-0004-websudo-live.md) | M10.6 — the WebSudo handshake, seen to work on a live server | probe-write-phases, or M17 |
| [BACKLOG-0005-screen-objects.md](BACKLOG-0005-screen-objects.md) | M14 part two — creating screens and schemes, changing which screen an issue type uses | probe-write-phases; M10.6; on the existing instance, M17 |
| [BACKLOG-0006-workflows-as-files.md](BACKLOG-0006-workflows-as-files.md) | M15 — workflows as files; written on Cloud | probe-browser-session (to read a workflow's rules); probe-write-phases (Cloud) |
| [BACKLOG-0007-workflows-on-data-center.md](BACKLOG-0007-workflows-on-data-center.md) | M16 — creating and editing workflows on Data Center | probe-write-phases; M15 |
| [BACKLOG-0008-convert-to-subtask.md](BACKLOG-0008-convert-to-subtask.md) | Converting an issue to a sub-task and back on Data Center: the Convert wizard, by form posts or a headless browser | P-70, a write on the existing instance with the user's go-ahead; if it fails, M17 too |
| [BACKLOG-0009-unverified-wire-details.md](BACKLOG-0009-unverified-wire-details.md) | What M9 and M12–M14 send that no server has been seen to accept | probe-write-phases |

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
   [SCENARIO-0001-cloud-live-test.md](../scenarios/SCENARIO-0001-cloud-live-test.md) provisions — with
   an administrator's e-mail and API token.

## Why the existing instance cannot unblock more

Found by the probe on 2026-12-02
([PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md#answers-so-far)): that
server keeps **no session** for a credential sent in a header — a personal
access token or a password. The REST sign-in is refused because two-step
verification is on, and the secure-administrator (WebSudo) prompt accepts the
password and forgets the elevation on the next request. So nothing behind
that prompt — the workflow XML export, the screen scheme pages, every admin
form — can be reached there with a stored credential. Public REST and the
project settings pages are unaffected, which is why M11–M13 and M14's part
one were built without waiting (0.44.0, 0.45.0).

## Ready to pick up

What finished plans and the 2026-12-01 Cloud campaign left undone, and nothing
blocks. When one is done, delete its file in the same commit; when one is
dropped, say why in the commit message. Numbers are never reused.

| Item | What |
|---|---|
| [BACKLOG-0010-field-conflicts-in-the-file.md](BACKLOG-0010-field-conflicts-in-the-file.md) | Field conflicts are not written into the file |
| [BACKLOG-0011-heading-disagrees-with-summary.md](BACKLOG-0011-heading-disagrees-with-summary.md) | A `#` heading that disagrees with `summary:` goes unremarked |
| [BACKLOG-0012-new-issue-named-by-another.md](BACKLOG-0012-new-issue-named-by-another.md) | A `NEW-` issue named by another file |
| [BACKLOG-0013-pull-force-wording.md](BACKLOG-0013-pull-force-wording.md) | `pull --force` says more than it does |
| [BACKLOG-0014-diff-remote-e2e-test.md](BACKLOG-0014-diff-remote-e2e-test.md) | `diff --remote` and `diff --against remote` have no end-to-end test |
| [BACKLOG-0015-no-tui-in-env-only.md](BACKLOG-0015-no-tui-in-env-only.md) | `JIRED_NO_TUI` is not in `config::keys::ENV_ONLY` |
| [BACKLOG-0016-man-page.md](BACKLOG-0016-man-page.md) | No man page |
| [BACKLOG-0017-cloud-campaign-findings.md](BACKLOG-0017-cloud-campaign-findings.md) | The Cloud campaign's minor findings |
| [BACKLOG-0018-mentions-with-underscore.md](BACKLOG-0018-mentions-with-underscore.md) | A mention with `_` or `-` makes its paragraph read-only |
| [BACKLOG-0019-dry-run-restore-on-error.md](BACKLOG-0019-dry-run-restore-on-error.md) | A failed `--dry-run` leaves its edit behind |
| [BACKLOG-0020-flaky-bad-gateway-test.md](BACKLOG-0020-flaky-bad-gateway-test.md) | A retry test fails about once in 60 runs |
