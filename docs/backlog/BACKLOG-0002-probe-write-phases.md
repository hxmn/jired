# Probe, Phases D–H — the experiments that write

**Status:** blocked. **Blocked on:** a throwaway Jira Data Center 10.7.4 in
Docker (evaluation licence, setup finished) for Phases D–G; a Cloud sandbox
site for Phase H. And a person's word to go ahead on each.

**Never the existing instance.** These phases create users, groups, schemes,
screens and workflows.

**Unblocks:** [M14 part two](m14-part-two-screen-objects.md),
[M15](m15-workflows-as-files.md) (Cloud),
[M16](m16-workflows-on-data-center.md), [M10.6](m10.6-websudo-live.md),
[unverified-wire-details.md](unverified-wire-details.md).

This is task **M10.2** of
[../plan/milestones/m10-admin-foundation.md](../plan/milestones/m10-admin-foundation.md);
the steps are in [../plan/admin-probe.md](../plan/admin-probe.md).

## What it is

| Phase | Does | Answers | Needs beyond the instance |
|---|---|---|---|
| B (on the new target) | Sessions and WebSudo again, where a session may persist; one write under each credential (B-10); jired's own push (B-11) | Whether an instance without two-step verification keeps a session; whether writes are guarded where reads were not | — |
| D | D-00: the admin actions and their form fields, read from the installation's own files. D-01…: a person performs eight actions once with network recording on | P-32…P-36, P-40, P-41: what each admin form sends | A person at a browser for the captures (the files settle most of it without one) |
| E | Users, groups, roles, grants: create, change, delete | P-21…P-23; the unverified details of M9, M12, M13 | — |
| F | Screens: create by form, tabs and fields by REST, schemes, assignment | P-40, P-41; M14's unverified details | WebSudo that holds |
| G | Workflows: import, build step by step, draft and publish, rules, statuses, scheme migration | P-05 (writes), P-32…P-37 | For the app half of P-34: one free app that adds a workflow rule |
| H | Cloud: workflows, screens, groups, invitations, group grants | P-24, P-50…P-52 | The Cloud sandbox |
| Z | Delete every probe object; list leftovers | — | — |

## Done when

Every doubt named above has an answer, or a reasoned "could not be asked", in
[../plan/instance-admin.md](../plan/instance-admin.md) §4; Phase Z's list of
leftovers is empty or explained; scrubbed responses and pages are saved as
fixtures (`tests/fixtures/admin/`, `tests/fixtures/web/`) with invented names
only.
