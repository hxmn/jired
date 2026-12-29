# jired — Implementation Plan

**jired** is an offline-first Rust CLI/TUI for working with Jira from the filesystem:
issues become Markdown files, and a git-like `fetch`/`pull`/`push`/`diff` cycle syncs
them with Jira Cloud (REST v3, ADF) or Jira Data Center (REST v2, wiki markup).

## Plan layout

| Doc | Contents |
|---|---|
| [architecture.md](../architecture.md) | Components, data flows, SQLite schemas, frontmatter schema, JSON versioning |
| [SPEC-0001-commands.md](../specs/SPEC-0001-commands.md) | Every command: flags, behavior, exit codes, JSON shapes |
| [SPEC-0002-markdown-format.md](../specs/SPEC-0002-markdown-format.md) | Markdown file format, ADF/wiki ⇄ MD conversion, lossy-region mechanism |
| [sync-algorithm.md](../sync-algorithm.md) | Three-way merge, conflict model, push concurrency protocol |
| [security-testing.md](../security-testing.md) | Secret storage, threat model, redaction, testing strategy, the `make ci` gate |
| [SCENARIO-0001-cloud-live-test.md](../scenarios/SCENARIO-0001-cloud-live-test.md) | Runbook for a by-hand test campaign against a live Cloud sandbox: provisioning, every command, verification by independent re-read, findings format (feeds M7) |
| [PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md) | Administering an instance — users, groups, roles, permission schemes, workflows, screens: what each deployment's API can do, how the gaps are reached (REST, the admin screens' forms, a browser), the doubts, the design, and milestones M10–M17 |
| [SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md) | Runbook for the experiments behind it: sessions and WebSudo, every admin read, captures of the admin screens' forms, and the writes, against a live instance (feeds M10) |
| [PLAN-0021-administration-handoff.md](PLAN-0021-administration-handoff.md) | **Start here for the administration work**: what is built, the one task still buildable (M10.6), what waits on what, the exact commands that resume the probe, and when to stop and ask |
| [../backlog/](../backlog/README.md) | Work left undone that can be picked up today, and work that is waiting on something a person has to provide — a browser sign-in, a throwaway Data Center, a Cloud sandbox — one file per item, with what each waits for |
| [../adrs/](../adrs/README.md) | Technical decisions, one file each |
| [../scenarios/runs/](../scenarios/runs/) | Results of the 2026-12-01 Cloud campaign |
| [PLAN-0020-usability-review.md](PLAN-0020-usability-review.md) | The August usability review and the phases that answered it |

## Milestones

Milestone Mn is PLAN-000n; its tasks are Mn.1, Mn.2 and so on. A finished plan is
kept for the reasoning behind what was built and is not kept up to date: a file
name, flag or count in it describes the tree when the work was done. A plan whose
reasoning no longer holds moves to `obsolete/`. PLAN-0015 to
PLAN-0017 are taken by the planned milestones M15 to M17.

| ID | File | Scope | Status |
|---|---|---|---|
| M1 | [PLAN-0001-foundation.md](PLAN-0001-foundation.md) | Skeleton, config, auth, API clients, `init`/`fetch`, read-only pull | done |
| M2 | [PLAN-0002-sync-engine.md](PLAN-0002-sync-engine.md) | Three-way merge, `diff`, MD→ADF/wiki, `push`, `status` | done |
| M3 | [PLAN-0003-collaboration.md](PLAN-0003-collaboration.md) | Comments, attachments, checklists, `create`/`transition`/`assign`/`log`/`resolve`/`clean` | done but for per-field resolve, `$EDITOR` on a conflicted body, sub-task authoring under `## Children`, and `search --pull` (redundant with `pull --jql`) |
| M4 | [PLAN-0004-grouping-tui.md](PLAN-0004-grouping-tui.md) | Grouping folders, link fallback, board moves, TUI | grouping done; TUI screens for `create`, `edit`, the issue picker, `logwork`, `sprint create`, `watch` and `report`; **not built:** project/board/sprint pickers, full-screen pull/push previews, conflict resolver, diff pane |
| M5 | [PLAN-0005-agent-json-polish.md](PLAN-0005-agent-json-polish.md) | JSON schemas, agent docs, completion, hardening, release | done — contract, security, the checklist adapter, progress display, and prebuilt binaries with a Homebrew formula (0.41.2); left over: a man page ([the backlog](../backlog/README.md)) |
| M6 | [PLAN-0006-datacenter-spec-client.md](PLAN-0006-datacenter-spec-client.md) | Data Center client rewritten against the server's own API description (10.7.4 WADL): route table + contract test, assignable users, complete comments, assignee route, screen checks, floor 10.0 | done |
| M7 | [PLAN-0007-cloud-verification.md](PLAN-0007-cloud-verification.md) | Jira Cloud verified for real: OpenAPI route contract, fixtures recorded from a sandbox site, ADF corpus, live suite, weekly drift job | **in progress** — one by-hand live campaign (2026-12-01, against 0.41.1); its S1 and S2 findings fixed in 0.42.1–0.43.1, the S3 ones in [the backlog](../backlog/README.md); contract test, recorded fixtures, ADF corpus, live suite and scheduled job not built |
| M8 | [PLAN-0008-attachless.md](PLAN-0008-attachless.md) | Attachless mode: a workspace that keeps attachment metadata only — `pull` fetches no content and writes no stubs or folders; content by issue or by file on request; `prune` to give it back; and a fix for deleted attachments being uploaded back | done (0.41.0); exercised on the live Cloud campaign, not yet by hand against a Data Center project |
| M9 | [PLAN-0009-permission-scheme.md](PLAN-0009-permission-scheme.md) | The project's permission scheme as `permission-scheme.toml`: pulled with the project, validated and pushed as grants | done (0.42.0); a 10.7.4 server confirmed the shape of a grant it reads; no grant has yet been sent to a live Jira ([BACKLOG-0009-unverified-wire-details.md](../backlog/BACKLOG-0009-unverified-wire-details.md)) |
| M10 | [PLAN-0010-admin-foundation.md](PLAN-0010-admin-foundation.md) | Administration, the ground under it: the probe run against a live instance, REST calls that survive secure administrator sessions, the form driver and WebSudo, what the account may administer in `doctor` | **in progress** — probe Phases A–C run as far as stored credentials go; M10.5 and M10.7 done (0.45.0); M10.4 struck; M10.6 buildable against `loopback`, seen live only via the backlog; M10.2 (the write phases) waits on the backlog |
| M11 | [PLAN-0011-users-groups.md](PLAN-0011-users-groups.md) | Users and groups, as commands: `jired user show\|find\|create\|edit\|deactivate\|activate\|remove`, `jired groups`, `jired group show\|create\|delete\|add\|remove` | done (0.44.0) |
| M12 | [PLAN-0012-roles.md](PLAN-0012-roles.md) | Roles: `jired roles`, `jired role create\|edit\|delete`, and `admin/roles.toml` — who holds each role in the project, pulled, merged as a set and pushed like grants | done (0.44.0) |
| M13 | [PLAN-0013-permission-schemes.md](PLAN-0013-permission-schemes.md) | Permission schemes as objects: list, show, create (empty or a copy), rename, assign to a project, delete | done (0.44.0) |
| M14 | [PLAN-0014-screens.md](PLAN-0014-screens.md) | Screens as files under `admin/screens/`: which screen each issue type uses (read-only), and each screen's tabs and fields, edited and pushed. Part two — creating screens and schemes — waits on the probe | part one done (0.45.0); part two blocked ([BACKLOG-0005-screen-objects.md](../backlog/BACKLOG-0005-screen-objects.md)) |
| M15–M17 | [PLAN-0019-instance-administration.md §6](PLAN-0019-instance-administration.md#6-milestones) | Workflows read everywhere and written on Cloud (M15), workflows written on Data Center (M16), a session from a browser window (M17) | **planned** — outlined only; each waits on probe answers ([../backlog/](../backlog/README.md)) |
| M18 | [PLAN-0018-holding-directory.md](PLAN-0018-holding-directory.md) | The directory that holds a workspace per project (#66): its own agent instructions, `--all-workspaces` on `status`, `fetch`, `pull`, `doctor` and `init-agents`, and `doctor`'s checks across workspaces | done (0.48.0) |

## Where the project stands

Working end to end against fixtures for **both Cloud and Data Center**. Data
Center's routes are also checked against a real server's own description and
have been used in the field. Cloud has been driven by hand through one live
campaign, whose serious findings are fixed; its tests still replay fixtures
written by hand (M7):

```
init → pull → edit → status/diff → push --dry-run → push
```

plus every command in the README's command table: staging commands
(`comment`, `transition`, `assign`, `label`, `link`, `parent`, `set`,
`attach`, `logwork`, `create`, `edit`), reads off the working copy (`list`,
`show`, `log`, `report`, `fields`, `users`), the server's objects (`sprint`,
`release`, `filter`, `watch`, `search`), administration (`user`, `group`,
`role`, `permission-scheme`, and the `permission-scheme.toml` and `admin/`
files), and upkeep (`resolve`, `reset`, `clean`, `doctor`, `config`,
`whoami`, `fetch-spec`, `completion`, `schema`, `init-agents`, `version`).

`init` is a line-based wizard rather than the planned TUI screen: it guesses the
deployment from the URL, the credential from the deployment, offers to pin an
untrusted TLS certificate after showing it, and writes a config file documenting
every setting — so no later command has to ask the user anything.

Guards that hold the design in place, each verified rather than asserted:

| Guard | What it prevents |
|---|---|
| Property suite on conversion idempotence | A pull that rewrites files it did not need to, or a push that reshapes an issue |
| Raw-block reassembly from stored originals | An untouched panel, macro or media node changing on push |
| Schema drift test | A command shipping a JSON document agents cannot validate |
| Agent-docs drift test | Docs that no longer describe the binary |
| Leak tests over output, config, logs, fixtures and specs | A credential reaching output, a fixture or a config file |
| Scale benchmark | Silent quadratic behaviour as a workspace grows |
| Data Center route contract | A route, method or parameter the server does not actually offer |

**Not built:** the rest of the TUI (M4), and fixtures recorded from real
instances (`jired-record` has run against Cloud but writes 7 of the ~30 files
the fixture client reads — M7.4). **Partly verified:** Jira Cloud — one
by-hand campaign, no contract test or repeatable live suite yet (M7).
**Unverified writes:** what the administration milestones send has not yet
been accepted by a live server ([../backlog/](../backlog/README.md)).
A workspace can hold attachment metadata only (`attachments.mode = attachless`,
M8), fetching content by issue or by file when asked.

## Tracking conventions

- Every task has an ID (`M1.3`) and a checkbox list. Tick boxes in the milestone file
  in the same commit that implements them; reference the ID in commit messages
  (`feat(config): resolver precedence chain [M1.3]`).
- A task is done only when its **Done when** line holds (tests included).
- A milestone is done when its *Acceptance criteria* checklist at the top of its file
  is fully ticked. Once released, its status
  here becomes done, and whatever it left undone and still wanted goes to [the backlog](../backlog/README.md).

## Key decisions

One file per decision in [../adrs/](../adrs/README.md). ADR-0001 to ADR-0028 are
the decisions once called D1 to D28; older commit messages use those names.

## Settled confirmations

The four items once marked `[NEEDS CONFIRMATION]` have shipped since 0.1.0
and are settled as built: ADR-0004 (a board move stages a transition), ADR-0011 (no
file store without `JIRED_SECRET_KEY` unless `--insecure-store`), ADR-0012 (no
checkbox transition until configured), and attachment dot-folders are
**not** gitignored — they are working-copy content, uploaded on push
(`docs/security.md`); attachless mode is the answer for keeping content out
of the tree.
