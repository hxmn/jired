# M16 — creating and editing workflows on Data Center

**Status:** blocked; outline only. The largest and least certain part of the
administration plan. **Blocked on:** [M15](BACKLOG-0006-workflows-as-files.md) (the
file format) and [BACKLOG-0002-probe-write-phases.md](BACKLOG-0002-probe-write-phases.md) (Phases D and
G: P-05's write side, P-32…P-37).

## What it would be

Pushing a changed workflow file to a Data Center, which has no public REST
for it. The likely form: edit in place — on a draft when the workflow is
active — through the workflow designer's own internal endpoints (statuses,
transitions, their screens), transition properties through the public REST
routes, then publish the draft; a new workflow is created empty and built the
same way. XML import stays a way to create a workflow whole, for a system
administrator.

The designer's routes are described by the server itself and vendored:
`docs/specs/datacenter/10.7.4/…-workflowDesigner-1.0.wadl` (31 methods) and
`…-projectconfig-1.wadl` (14).

## What is known

Reading through the designer works with a personal access token and needs no
elevation (P-05, read side). If its *write* routes behave the same, most of
this milestone needs no web session at all — which would matter a great deal
on an instance like the probed one.

## What is not known

| Doubt | Question |
|---|---|
| P-05 | Do the designer's write routes accept a token, without WebSudo? |
| P-32 | Creating a workflow: XML import, or step by step? Import is reported to answer 200 and create nothing |
| P-33 | The edit cycle on an active workflow — draft, change, publish — and what a draft refuses |
| P-34 | Whether a condition, validator or post function can be added by posting a form; an app's rule has fields of its own |
| P-35 | Creating a status |
| P-36 | Publishing a workflow scheme's draft when issues have to be migrated |
| P-37 | Whether a project's workflow scheme can be changed by REST at all |

## Decided already

Rules start **read-only**: a changed rule is refused with "change it in
Jira", unless P-34 shows the forms post cleanly. App-provided rules stay so.
Changing a live project's workflow scheme goes through the migration wizard
and is the last thing built, if it is built. Everything P-32…P-37 does not
prove is refused by name rather than attempted.

## Ready when

M15 is built and P-05, P-32…P-37 have answers. Then it is scoped to what was
proved, and its milestone file is written.
