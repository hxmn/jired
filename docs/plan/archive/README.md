# Archive

Plans whose work is finished, and records of runs that are over. They are
kept because they hold the reasoning behind what was built — why a route was
chosen, what a live server answered, which alternative was tried — and
commit messages point at their task IDs. They are **not** kept up to date:
a file name, flag or count in them describes the tree when the work was
done. For how jired works now, read the reference docs one level up and the
code; for what is left, [../README.md](../README.md).

| File | What it records | Finished |
|---|---|---|
| [m1-foundation.md](m1-foundation.md) | Skeleton, config, auth, API clients, `init`/`fetch`, read-only pull | 0.1.0 |
| [m2-sync-engine.md](m2-sync-engine.md) | Three-way merge, `diff`, MD→ADF/wiki, `push`, `status` | 0.1.0 |
| [m5-agent-json-polish.md](m5-agent-json-polish.md) | JSON schemas, agent docs, completion, hardening, packaging | 0.41.2 (packaging) |
| [m6-datacenter-spec-client.md](m6-datacenter-spec-client.md) | The Data Center client checked against the server's own 10.7.4 description | 0.6.0 |
| [m8-attachless.md](m8-attachless.md) | Attachless mode | 0.41.0 |
| [m9-permission-scheme.md](m9-permission-scheme.md) | The project's permission scheme as `permission-scheme.toml` | 0.42.0 |
| [m11-users-groups.md](m11-users-groups.md) | Users and groups, as commands | 0.44.0 |
| [m12-roles.md](m12-roles.md) | Roles, and `admin/roles.toml` | 0.44.0 |
| [m13-permission-schemes.md](m13-permission-schemes.md) | Permission schemes as objects | 0.44.0 |
| [m14-screens.md](m14-screens.md) | Screens as files, part one; part two is [../../backlog/m14-part-two-screen-objects.md](../../backlog/m14-part-two-screen-objects.md) | 0.45.0 |
| [m18-holding-directory.md](m18-holding-directory.md) | The directory that holds the workspaces: root agent docs, `--all-workspaces`, `doctor` across workspaces | 0.48.0 |
| [cloud-run-2026-12-01-report.md](cloud-run-2026-12-01-report.md), [cloud-run-2026-12-01-findings.md](cloud-run-2026-12-01-findings.md) | The one live Cloud campaign, against 0.41.1: totals, observations and findings. Its S1 and S2 findings were fixed in 0.42.1–0.43.1; the S3 ones still open are listed in [../open-items.md](../open-items.md) | 2026-12-01 |
| [usability-review-2026-08.md](usability-review-2026-08.md) | A review of the CLI's surface and errors, and the phases that answered it | 2026-08-21 |

Work a finished milestone left undone, and still wanted, is not left here:
it is in [../open-items.md](../open-items.md).
