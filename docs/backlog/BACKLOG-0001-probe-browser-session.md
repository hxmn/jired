# Probe, Phase I — a session from a browser window

**Status:** blocked. **Blocked on:** a person at a desktop with Chrome or
Chromium, who can sign in to the existing instance.

**Unblocks:** [M17](BACKLOG-0003-browser-session.md); the Data Center half of
[M15](BACKLOG-0006-workflows-as-files.md) (a workflow's rules);
[M10.6](BACKLOG-0004-websudo-live.md) on the existing instance.

## What it is

Phase I of [SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md) (steps I-01…I-04),
followed by the two reads the password could not reach. Read-only on the
instance: `GET`s, and a WebSudo prompt the *person* answers in the window.

1. **I-01** Start the installed Chrome or Chromium with a fresh, throwaway
   profile directory and a debugging port bound to loopback, at the
   instance's login page. The person signs in.
2. **I-02** Over the debugging port, read the cookies for the instance's host
   into a jar under `~/jired-admin-probe`. Names are recorded; values never
   leave that directory.
3. **I-03** With that jar and no other credential: the four admin REST reads
   (B-05), an admin page (B-06). Expected: REST refused naming WebSudo, the
   page showing the prompt. The person then passes the prompt **in the
   window**; repeat both.
4. **C-05, C-09** With the elevated session: the workflow XML export, and the
   screen scheme and issue type screen scheme admin pages — the reads
   [PLAN-0021-administration-handoff.md](../plans/PLAN-0021-administration-handoff.md) §4 lists and could
   not make.
5. **I-04** Close the window and repeat step 3; then poll every ten minutes
   until refused.

## What it answers

| Doubt | Question |
|---|---|
| P-60 | Can jired take a session out of a browser window, and does that session serve REST and the admin pages from outside the browser? Which cookies make it? |
| P-61 | How long do the session and its WebSudo last, and do they outlive the window? |
| P-30, P-31 | What the workflow XML holds: how conditions, validators and post functions are spelled, whether screens and statuses are named by id |
| P-41 | Whether screen schemes and their mappings can be read reliably out of the admin pages' markup |

## Rules

The ones of the runbook, and three that matter most here: nothing but reads
on the instance; print shapes, never values; the session cookies are live
credentials — they stay in `~/jired-admin-probe`, mode 600, and are deleted
when the probe ends.

## Done when

The four rows above have answers in
[PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md) §4, committed with the
leak check of the handoff's §6 passing.
