# BACKLOG-0017: The Cloud campaign's minor findings

The campaign ([SCENARIO-0001-2026-12-01-findings.md](../scenarios/runs/SCENARIO-0001-2026-12-01-findings.md))
graded these S3. No commit since names them; F-020 and F-035 are confirmed
still present in 0.45.2, the rest are unchecked since the run. (Its runbook
finding, F-005, is answered in [SCENARIO-0001-cloud-live-test.md](../scenarios/SCENARIO-0001-cloud-live-test.md).)

| Finding | What |
|---|---|
| F-006 | A custom datetime is written in the profile's zone while `created`/`updated` are UTC |
| F-007 | `boards/<board>/` lists every workspace issue, whatever the board's filter |
| F-008 | `list` sorts keys as text: PROJ-1, PROJ-10, PROJ-2 |
| F-009 | Empty service-desk custom fields on every issue; deleting the line sends a clear |
| F-013 | An unknown priority is not checked at plan time (exit 1 generic); an unknown component is created by Cloud |
| F-018 | `sprint add` on a sub-task stages a change push then silently plans nothing for |
| F-020 | Staging commands with `--dry-run` report `"pushed": true` (`src/cli/cmd/stage.rs`) |
| F-023 | A nested bullet list comes back loose (blank lines between levels) |
| F-025 | A filter share Cloud drops or refuses is not reported as such |
| F-027 | `clean --dry-run --force` still keeps dirty orphans |
| F-028 | Pushing to an issue deleted on the server: exit 2 `usage`, a query string in the message, a pending op that `--resume` retries forever |
| F-030 | Read-only regions that hide their content: decisions, complex tables, emoji, dates, smart links, marked text |
| F-031 | Editing one paragraph rewrites the whole description (table `colwidth`, mark order) |
| F-032 | An exit-6 push result drops the `regions`/`node_types` details; `--allow-lossy` pushes jired's own label into Jira |
| F-033 | Files the lazy pull downloads get no sha256, so `attachments prune` keeps them as unverified |
| F-034 | After `reset` of an attachment-only change, `status` still lists the issue dirty |
| F-035 | The network-error hint promises a connectivity check `doctor` does not make (`src/api/http.rs`) |
| F-036 | A full pull asks for each issue's remote links one request at a time |
| F-037 | `jired-record` writes 7 of the ~30 files the fixture client reads, and scrubs the project key as a person (M7.4 needs it fixed) |
| F-038 | Cancelling `create -i` or `sprint create -i` exits 1 `generic` |
