# jired — Implementation Plan

**jired** is an offline-first Rust CLI/TUI for working with Jira from the filesystem:
issues become Markdown files, and a git-like `fetch`/`pull`/`push`/`diff` cycle syncs
them with Jira Cloud (REST v3, ADF) or Jira Data Center (REST v2, wiki markup).

## Plan layout

| Doc | Contents |
|---|---|
| [architecture.md](architecture.md) | Components, data flows, SQLite schemas, frontmatter schema, JSON versioning |
| [commands.md](commands.md) | Every command: flags, behavior, exit codes, JSON shapes |
| [format-conversion.md](format-conversion.md) | Markdown file format, ADF/wiki ⇄ MD conversion, lossy-region mechanism |
| [sync-algorithm.md](sync-algorithm.md) | Three-way merge, conflict model, push concurrency protocol |
| [security-testing.md](security-testing.md) | Secret storage, threat model, redaction, testing strategy, the `make ci` gate |
| [cloud-live-test.md](cloud-live-test.md) | Runbook for a by-hand test campaign against a live Cloud sandbox: provisioning, every command, verification by independent re-read, findings format (feeds M7) |
| [instance-admin.md](instance-admin.md) | Administering an instance — users, groups, roles, permission schemes, workflows, screens: what each deployment's API can do, how the gaps are reached (REST, the admin screens' forms, a browser), the doubts, the design, and milestones M10–M17 |
| [admin-probe.md](admin-probe.md) | Runbook for the experiments behind it: sessions and WebSudo, every admin read, captures of the admin screens' forms, and the writes, against a live instance (feeds M10) |
| [admin-handoff.md](admin-handoff.md) | **Start here for the administration work**: what is built, the one task still buildable (M10.6), what waits on what, the exact commands that resume the probe, and when to stop and ask |
| [../backlog/](../backlog/README.md) | Work that is waiting on something a person has to provide — a browser sign-in, a throwaway Data Center, a Cloud sandbox — one file per item, with what each waits for |
| [open-items.md](open-items.md) | What finished milestones and the Cloud campaign left undone, that nothing blocks |
| [milestones/](milestones/) | Phased delivery — one file per milestone with task checklists |
| [archive/](archive/README.md) | Finished milestones, the results of the 2026-12-01 Cloud campaign and the August usability review: records of what was decided and built, no longer kept up to date |

## Milestones

| ID | File | Scope | Status |
|---|---|---|---|
| M1 | [m1-foundation.md](archive/m1-foundation.md) | Skeleton, config, auth, API clients, `init`/`fetch`, read-only pull | done |
| M2 | [m2-sync-engine.md](archive/m2-sync-engine.md) | Three-way merge, `diff`, MD→ADF/wiki, `push`, `status` | done |
| M3 | [m3-collaboration.md](milestones/m3-collaboration.md) | Comments, attachments, checklists, `create`/`transition`/`assign`/`log`/`resolve`/`clean` | done but for per-field resolve, `$EDITOR` on a conflicted body, sub-task authoring under `## Children`, and `search --pull` (redundant with `pull --jql`) |
| M4 | [m4-grouping-tui.md](milestones/m4-grouping-tui.md) | Grouping folders, link fallback, board moves, TUI | grouping done; TUI screens for `create`, `edit`, the issue picker, `logwork`, `sprint create`, `watch` and `report`; **not built:** project/board/sprint pickers, full-screen pull/push previews, conflict resolver, diff pane |
| M5 | [m5-agent-json-polish.md](archive/m5-agent-json-polish.md) | JSON schemas, agent docs, completion, hardening, release | done — contract, security, the checklist adapter, progress display, and prebuilt binaries with a Homebrew formula (0.41.2); left over: a man page ([open-items.md](open-items.md)) |
| M6 | [m6-datacenter-spec-client.md](archive/m6-datacenter-spec-client.md) | Data Center client rewritten against the server's own API description (10.7.4 WADL): route table + contract test, assignable users, complete comments, assignee route, screen checks, floor 10.0 | done |
| M7 | [m7-cloud-verification.md](milestones/m7-cloud-verification.md) | Jira Cloud verified for real: OpenAPI route contract, fixtures recorded from a sandbox site, ADF corpus, live suite, weekly drift job | **in progress** — one by-hand live campaign (2026-12-01, against 0.41.1); its S1 and S2 findings fixed in 0.42.1–0.43.1, the S3 ones in [open-items.md](open-items.md); contract test, recorded fixtures, ADF corpus, live suite and scheduled job not built |
| M8 | [m8-attachless.md](archive/m8-attachless.md) | Attachless mode: a workspace that keeps attachment metadata only — `pull` fetches no content and writes no stubs or folders; content by issue or by file on request; `prune` to give it back; and a fix for deleted attachments being uploaded back | done (0.41.0); exercised on the live Cloud campaign, not yet by hand against a Data Center project |
| M9 | [m9-permission-scheme.md](archive/m9-permission-scheme.md) | The project's permission scheme as `permission-scheme.toml`: pulled with the project, validated and pushed as grants | done (0.42.0); a 10.7.4 server confirmed the shape of a grant it reads; no grant has yet been sent to a live Jira ([../backlog/unverified-wire-details.md](../backlog/unverified-wire-details.md)) |
| M10 | [m10-admin-foundation.md](milestones/m10-admin-foundation.md) | Administration, the ground under it: the probe run against a live instance, REST calls that survive secure administrator sessions, the form driver and WebSudo, what the account may administer in `doctor` | **in progress** — probe Phases A–C run as far as stored credentials go; M10.5 and M10.7 done (0.45.0); M10.4 struck; M10.6 buildable against `loopback`, seen live only via the backlog; M10.2 (the write phases) waits on the backlog |
| M11 | [m11-users-groups.md](archive/m11-users-groups.md) | Users and groups, as commands: `jired user show\|find\|create\|edit\|deactivate\|activate\|remove`, `jired groups`, `jired group show\|create\|delete\|add\|remove` | done (0.44.0) |
| M12 | [m12-roles.md](archive/m12-roles.md) | Roles: `jired roles`, `jired role create\|edit\|delete`, and `admin/roles.toml` — who holds each role in the project, pulled, merged as a set and pushed like grants | done (0.44.0) |
| M13 | [m13-permission-schemes.md](archive/m13-permission-schemes.md) | Permission schemes as objects: list, show, create (empty or a copy), rename, assign to a project, delete | done (0.44.0) |
| M14 | [m14-screens.md](archive/m14-screens.md) | Screens as files under `admin/screens/`: which screen each issue type uses (read-only), and each screen's tabs and fields, edited and pushed. Part two — creating screens and schemes — waits on the probe | part one done (0.45.0); part two blocked ([../backlog/m14-part-two-screen-objects.md](../backlog/m14-part-two-screen-objects.md)) |
| M15–M17 | [instance-admin.md §6](instance-admin.md#6-milestones) | Workflows read everywhere and written on Cloud (M15), workflows written on Data Center (M16), a session from a browser window (M17) | **planned** — outlined only; each waits on probe answers ([../backlog/](../backlog/README.md)) |
| M18 | [m18-holding-directory.md](milestones/m18-holding-directory.md) | The directory that holds a workspace per project (#66): its own agent instructions, `--all-workspaces` on `status`, `fetch`, `pull`, `doctor` and `init-agents`, and `doctor`'s checks across workspaces | **planned** — fully specified, nothing built; ships as 0.48.0 |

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
  is fully ticked. Once released, its file moves to [archive/](archive/README.md),
  and whatever it left undone and still wanted goes to [open-items.md](open-items.md).

## Key decisions (summary)

Full rationale lives with each decision ID in the reference docs. Every row
is what 0.45.2 does.

| ID | Decision |
|---|---|
| D1 | A workspace's machine state is in `.jired/` (`session.db`, `state.db`, `config.toml`, `logs/`, `lock`, `trusted-ca.pem`, `templates/`); the one exception is the shared credential file `creds.storage = user_config` keeps in the user's config directory |
| D2/D3 | Comments inline under `## Comments`; no truncation |
| D4 | Board symlink move = staged transition, applied on push; an explicit `status:` edit wins |
| D5 | Attachments lazy by default; auto-download ≤ 256 KiB |
| D6 | Frontmatter `summary` is source of truth over `#` heading |
| D7 | Summary change → jired renames file after confirmed push |
| D8 | Optimistic concurrency = GET `updated` → compare base → PUT (no server CAS exists); the remote is newer when its `updated` is later at whole-second precision |
| D9/D10 | `comrak` for Markdown AST; `serde-yaml-ng` instead of archived `serde_yaml` |
| D11 | Credentials go where `creds.storage` says: the keychain, `.jired/session.db` or the shared user file. The two file stores hold a scrypt(`JIRED_SECRET_KEY`) → XChaCha20-Poly1305 blob, plaintext only with `--insecure-store`; a store that cannot work here is an error, never a quiet downgrade |
| D12 | Checkbox→done-transition off until `children.done_transition` configured |
| D13 | Grouping roots: `by-parent/`, `sprints/`, `boards/` |
| D14 | Temp keys `NEW-<6 hex>` |
| D15 | Exit codes: 0 ok, 1 generic, 2 usage, 3 auth, 4 network, 5 conflict, 6 lossy-blocked, 7 missing value (non-interactive), 8 locked, 9 corrupt state, 10 unsupported server or a change it accepted and did not apply |
| D16 | tokio + async reqwest internally, sync command facade |
| D17 | Two DBs: `session.db` precious/0600, `state.db` deletable cache (+ push journal) |
| D18 | Change detection by content hash + parsed field compare; mtime is not consulted |
| D19 | JSON outputs carry `"schema": "jired/<name>/1"` |
| D20 | DC floor: Jira ≥ 10.0 — settled by M6, which checks every Data Center route against the server's own 10.7.4 description |
| D21 | Comments are versioned one by one (their own `updated`) and merge as fields |
| D22 | UTC RFC3339 in all serialized data; local TZ only for display |
| D23 | Push order per issue: create → fields → assignee → parent move → description → sprint move → transition → comments → worklogs → sub-task transitions → attachments → comment deletions; `NEW-` issues before existing ones |
| D24 | No hunk-merge editor: a conflict is settled with `resolve --ours`, `--theirs` or `--done` after editing the markers by hand |
| D25 | Hand-written wiki⇄AST converter sharing `JiredAst` with ADF |
| D26 | Client rate limiter (8 rps Cloud / 4 rps DC) + `Retry-After` backoff, 5 retries |
| D27 | Data Center routes come from a hand-written table (`src/api/datacenter/routes.rs`), named by the WADL's own method ids and checked against the vendored 10.7.4 description by a test (`tests/dc_spec_contract.rs`); no codegen, since the WADL carries no payload schema |
| D28 | Attachless mode (M8): `attachments.mode = attachless` keeps metadata only — no download, stub or dot-folder on pull; content only through `attachments pull`, where the bare form is refused. The default stays `lazy` (D5), and the issue file is the same bytes in both |

Decisions the code holds that predate the numbering, or came with later
milestones, and are recorded where they are made:

- **TLS without a C toolchain:** rustls with the `ring` provider, never
  aws-lc (`Cargo.toml`, `src/api/http.rs`); an untrusted certificate is
  pinned per workspace on first use, into `.jired/trusted-ca.pem`.
- **The fixture client is not in what users install:** the `fixtures`
  feature is off in `cargo install` builds and on only for the tests
  (`Cargo.toml`).
- **Administration files:** `permission-scheme.toml` at the workspace root,
  synced by default (`permissions.sync`); `admin/roles.toml` and
  `admin/screens/` only when `admin.sync` names them. Grants and role
  members merge as sets, not as fields ([sync-algorithm.md](sync-algorithm.md)).
- **No CI service:** `make ci` is the gate, and every push to `main` is a
  release (`CLAUDE.md`, `.github/workflows/release.yml`).

## Settled confirmations

The four items once marked `[NEEDS CONFIRMATION]` have shipped since 0.1.0
and are settled as built: D4 (a board move stages a transition), D11 (no
file store without `JIRED_SECRET_KEY` unless `--insecure-store`), D12 (no
checkbox transition until configured), and attachment dot-folders are
**not** gitignored — they are working-copy content, uploaded on push
(`docs/security.md`); attachless mode is the answer for keeping content out
of the tree.
