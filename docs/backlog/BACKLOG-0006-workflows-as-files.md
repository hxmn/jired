# M15 — workflows as files; written on Cloud

**Status:** blocked; outline only. **Blocked on:**
[BACKLOG-0001-probe-browser-session.md](BACKLOG-0001-probe-browser-session.md) (P-30, P-31: the
workflow XML export, which on the existing instance is behind a prompt no
stored credential passes) and [BACKLOG-0002-probe-write-phases.md](BACKLOG-0002-probe-write-phases.md)
(Phase H: P-50, Cloud's workflow calls).

**Unblocks:** [M16](BACKLOG-0007-workflows-on-data-center.md).

## What it would be

`admin/workflows/` under the workspace: `scheme.toml` (issue type → workflow)
and one file per workflow — statuses, transitions, their screens, properties,
rules — in **one format for both deployments**, pulled with the project.

- **Cloud**: read with `readWorkflows`; push validates with the server's own
  validation call, sends `updateWorkflows` with the version it read (a stale
  version is refused), and maps the statuses of issues it would strand.
- **Data Center**: read only in this milestone. A changed workflow file is
  reported and refused until M16. Reading comes first because it is useful
  alone — a workflow in git, diffable — and because it proves the format
  before anything writes it.

Outline: [PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md) §5 (the file
sketch) and §6.

## What is known

On a Data Center 10.7.4, with a personal access token and no elevation: the
workflow designer's read gives every status and transition with ids, layout
and a last-updated time; the project settings endpoints give the scheme and
which projects share a workflow. **Rules are not in it** — only how many of
each kind a transition has.

## What is not known — and why the format cannot be fixed yet

- How a rule is spelled in the XML export, and whether everything in the XML
  is also reachable piece by piece (P-30, P-31). The file format has to carry
  rules "as the server spells them", for two servers; one of the two
  spellings has not been seen.
- Cloud's workflow payload, its capabilities call, and what a stale update
  answers (P-50).

A partial milestone — workflows *without* rules, from what a token can read —
is possible but not planned: a workflow file that silently lacks its rules is
worse than none. If it is wanted anyway, say so and it gets its own file.

## Ready when

P-30, P-31 and P-50 have answers. Then the format is decided once, for both
deployments, and the milestone file is written.
