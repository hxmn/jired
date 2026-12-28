# Cloud live test — findings

Run `20261201T1027Z`, jired 0.41.1 (`f0d5f22`), Jira Cloud build 100297 on `<site>`.
Scrubbed for the repository: `<site>` for the host, "bot" for the one account.
No peer account existed, so the bot stands in wherever a second user was optional.
Evidence paths are relative to `$LT_ROOT` (outside the repository).
They are listed in severity order. Ids are the ones `results.tsv` cites.

Severity counts: **S1 4 · S2 10 · S3 23 · DOC 1**.

---

## S1

## F-002 — `story_points` is bound to the wrong field; edits clear the board's estimate   [S1] [BUG]

- Tests: E-02, G-07, G-24, H-02, J-15
- Setup: the instance has two story-point fields, as every Cloud site with both project styles does. `customfield_10043` *Story Points* (float) is the field the company-managed Scrum board estimates with (`board/2/configuration` → `estimation.field`) and the only one on PROJ's screens (`api/editmeta-proj-story.json`). `customfield_10016` *Story point estimate* (jsw-story-points) is the team-managed one.
- `FieldMap::from_meta` (`src/api/normalize.rs:80`) takes the **first** field named either way (`get_or_insert`), so the binding depends on list order. In this workspace it resolved to `10016`.
- Actual:
  1. Pull: C_FULL has `10043 = 5` and the file shows `custom.customfield_10043: 5.0` with **no** `story_points:` (E-02).
  2. `set --field story_points --value 8` writes `10016`. The board still shows no estimate (G-07a, `api/G-07a-after.json`).
  3. Fresh repro on PROJ-39: add `story_points: 3` to a file whose issue has `10043 = 5`, and `push --dry-run` plans `PUT {"fields":{"customfield_10016":3.0}}`.
  4. On PROJ-38, after both fields held 8, the file showed `story_points: 8.0` **and** `custom.customfield_10016: 8.0` (the same field twice). Editing `story_points: 3` sent an update to `customfield_10016, customfield_10043`. The server ended with `10043: 8 → null` (**cleared**) and `10016` still 8. `--verify` caught it: exit 10, `story_points expected 3 actual null` (G-07d).
  5. After `rm state.db; fetch; pull` (J-15), two untouched files (PROJ-38, PROJ-75) came back as conflicts. Under `--strategy ours` they became dirty with phantom edits (`customfield_10016: null`, `customfield_10016: 3.0`): the file and the rebuilt base disagree about which field `story_points` is.
  6. `config add ignored_custom_fields "LT Text"` rewrote PROJ-38 with "dropping customfield_10016", a field that is not LT Text (G-24).
  7. `create … --set customfield_10043=3 --verify`: the server holds 3, yet verify reports `custom.customfield_10043 expected 3 actual null` (H-02).
- Expected: `story_points` is the field the project's board/screens use (per project: the board's `estimation.field`, or whichever story-point field editmeta offers). It is never also listed under `custom:`, and it doesn't flip between runs.
- Evidence: steps/G-07*.{out,err}, steps/J-15*, api/editmeta-proj-story.json, api/board-P_BOARD-config.json
- Repro: in a PROJ workspace, an issue with Story Points = 5 → `jired pull` → no `story_points:`. Add `story_points: 3` → `jired push --dry-run --json` shows `customfield_10016`.
- Suspected area: `src/api/normalize.rs` FieldMap (first match wins); the `is_home` exclusion in custom rendering. (A guess.)
- M7 task: M7.5 / M7.8

## F-011 — `fetch --updated-since` marks every issue outside its result as deleted   [S1] [BUG]

- Tests: F-06 (repro in `ws/fresh/d12`, steps F-06x-*)
- Command: `jired fetch --updated-since "2026-12-01 11:48" --json`
- Expected: a partial read. It neither moves `last_fetch` nor marks issues outside the result deleted (SPEC-0001-commands.md §fetch: `--updated-since` "read part of it"; sprint/board fetches "no longer mark the issues outside it deleted").
- Actual: `"fetched":0,"deleted":31`. `state.db` sets `deleted_remote=1` on every issue. `status`/`clean --dry-run` list them all as "(gone from the server)". `pull` reports 27 in `deleted[]`, and `clean` offers to remove the files. An incremental fetch doesn't heal it; only `fetch --full` does.
- Evidence: steps/F-06c.out (29 deleted in ws/main), steps/F-06x-fetch.out, F-06x-pull2.out
- Repro: any workspace → `jired fetch --updated-since "<a minute ago>"` → `jired clean --dry-run`.
- Suspected area: `src/sync/fetch.rs`, the deletion sweep applied to every non-named fetch scope.

## F-021 — an interrupted create leaves a file that the next push creates a second time   [S1] [BUG]

- Tests: H-10 (disk full → `database error: disk I/O error` right after `POST /issue` succeeded), J-10 (`kill -9` right after the first `create_issue` was journaled `done`)
- Actual (J-10, PROJ-171):
  - The file is renamed to `PROJ-0171. lt j10 create 1.md`, but its frontmatter still says `key: NEW-3010cc` with an empty `id`/base.
  - The journal row stays `done` and the issue row has `file_path` = the NEW name.
  - `status`: no pending ops, no new issue. `push --resume`: nothing.
  - `jired doctor` (fix mode) renames the file back to `NEW-3010cc. lt j10 create 1.md`. `pull` then writes the real `PROJ-0171…` beside it, and `status` now lists `NEW-3010cc` as a new issue.
  - `push --dry-run` plans `create_issue` → a **duplicate** issue on the next push.
  - (H-10 went the same way via a disk error.)
- Expected: SPEC-0001-commands.md §push, pending create: a create that reached the server is never sent twice. Recovery is resolved by the journal and the summary search.
- Evidence: steps/J-10*, steps/H-10*, the `sqlite3 pending_op` dumps in the run log
- Repro: stage 10 `create`s, `push -y &`, `kill -9` as soon as one `PROJ-` file appears; then `doctor`, `pull`, `push --dry-run`.
- Suspected area: the rename after create happens before the frontmatter identity is written and the journal is cleared in one transaction. `doctor`'s filename rule trusts the frontmatter key.

## F-010 — the incremental watermark is a UTC literal, but Jira reads JQL dates in the profile timezone   [S1] [BUG] (server half confirmed)

- Tests: F-02 (decisive probe), E-04 / O-03 (over-fetch observed); F-03/F-04 BLOCKED (H3)
- Observation, profile in a UTC+1 zone, issue updated at U:
  - `updated >= "<U−30m in UTC>"` → 1 and `updated >= "<U−30m local>"` → 1.
  - `updated >= "<U+30m in UTC>"` → **1**, but `updated >= "<U+30m local>"` → 0.
  - So Jira read the UTC literal as local time.
- Consequence: east of UTC, every incremental fetch re-reads the last offset hours (O-03 re-read 352 of 1,000 issues). West of UTC the window starts *after* the real watermark, so updates inside the offset are never fetched: an S1 for every user in the Americas. The end-to-end proof (F-03) needs a human timezone change.
- Note for the fix: `PUT /rest/api/3/mypreferences?key=jira.user.timezone` answers 2xx but doesn't change the effective timezone. Afterwards `/myself.timeZone` reported `GMT` while JQL and rendered timestamps still used `+0100`. So `/myself.timeZone` is not a reliable source for the JQL zone. Deriving the offset from a server-rendered timestamp (e.g. an issue's `updated` string) or using an epoch-millis JQL literal would avoid that.
- Suspected area: `value::jql_timestamp`, the fetch watermark
- M7 task: M7.3

---

## S2

## F-003 — `init --url` with a path isn't cut to the site; host case isn't normalised   [S2] [BUG]

- Tests: D-06, Q-07
- Actual:
  - `--url <site>/jira/software/projects/PROJ/boards/1` and `<site>/browse/PROJ-1` exit 3 with "answered with a web page, not the API".
  - An upper-case host is stored verbatim. The init wizard then offers it as a second Jira next to the lower-case one.
- Expected: M7.9: "A URL with a path … pasted into `init` is cut to the site".
- M7 task: M7.9

## F-004 — `init --url http://<site>` sends the Basic credential in clear, then blames the token   [S2] [BUG]

- Tests: D-06
- Actual: jired warns "plain http", then sends `GET /rest/api/3/myself` with `Authorization` over http. CloudFront answers 301 → https, the redirect drops the header, and the result is a 401. The message is "the credential was rejected — run `jired init --force`".
- Expected: for `*.atlassian.net`, upgrade to https or refuse before sending anything. At minimum, name the redirect instead of the credential.

## F-012 — `--updated-since` is pasted into JQL verbatim; Cloud silently matches nothing   [S2] [BUG]

- Tests: F-06
- Actual: `--updated-since 2026-12-01T00:00:00Z` → JQL `updated >= "2026-12-01T00:00:00Z"` → HTTP 200, 0 issues. `--updated-since 2h` likewise. With F-011, both tombstone the whole project.
- Expected: parse the value (ISO-8601, `-2h`, a date), refuse what can't be parsed, and emit `yyyy-MM-dd HH:mm` in the profile zone.

## F-015 — `set` on custom list fields doesn't split commas; on rich text it sends a bare string   [S2] [BUG]

- Tests: G-08 (`api/G-08-table.tsv`)
- Actual, on issues where the field is empty:
  - multiselect: `set --value red,blue` → `[{"value":"red,blue"}]` → 400.
  - checkboxes: the same.
  - custom labels: `["x,y"]`, which the server **accepts**, giving a label with a comma in it.
  - paragraph: `"g08 para"` → 400 "must be an Atlassian Document".
- Expected: `set --help` says "A list takes commas: a,b". Fall back to the field schema when there's no prior shape.
- Editing the file works for all 14 field types.

## F-016 — `--verify` reports false mismatches for raw-shaped custom values   [S2] [BUG]

- Tests: G-08
- Actual:
  - datetime: `2026-12-24T10:00:00Z` vs the server's `2026-12-24T11:00:00.000+0100` (same instant) → exit 10.
  - cascade: `{"value":"EU","child":{"value":"Paris"}}` vs the server's copy with `self`/`id` added → exit 10.
- Expected: compare instants as instants, and compare option values by value.

## F-017 — `--verify` flags `epic` after a correct parent change on Cloud   [S2] [BUG]

- Tests: G-14 (PROJ and team-managed OPS)
- Actual: setting `parent:` to an epic gives exit 10, `epic expected null actual PROJ-1`. On Cloud, `epic` is derived from `parent`.
- Also (S3): editing `epic:` warns "jired cannot send `epic` yet; set the epic in Jira and pull". On Cloud that's simply `parent:`, and the hint should say so.

## F-019 — a new line under `## Children` is silently dropped   [S2] [BUG]

- Tests: G-22
- Actual: `- [ ] brand new child` under `## Children` plus `push` → no sub-task is created and there's no warning. The line is gone from the file afterwards, so the user's text is lost. (Ticking an existing box with `children.done_transition` set did work.)
- Expected: SPEC-0002-markdown-format.md §Checklists (a): "new unprefixed lines create subtasks". Failing that, refuse and keep the line.

## F-022 — `create --epic KEY` sets no parent on Cloud   [S2] [BUG]

- Tests: H-02
- Actual: the create body has no `parent`, and the issue is created with `parent: null`. `--verify` exits 10 (`epic expected PROJ-1 actual null`).
- Expected: on Cloud, `--epic` sends `parent: {key}`, or it's refused at plan time.

## F-024 — fetching a named key goes through eventually-consistent search and fails silently   [S2] [BUG]

- Tests: G-03/G-04/I-09 (first attempts), M-06a, separate probes
- Actual:
  - `pull PROJ-92` right after the create → `key in (PROJ-92)` → fetched 0, exit 0, nothing written, no warning. One case came back empty even after our own search had already seen the key.
  - `fetch PROJ-999999` → exit 0, fetched 0.
  - Cloud's `/search/jql` answers a nonexistent key with an empty page, not an error.
- Expected: SPEC-0001-commands.md §fetch: named issues "are read whatever their `updated`". Use `GET /issue/{key}` (consistent immediately), and report keys that aren't found (warning plus a non-zero exit when none were).

## F-029 — editing `key:` in a file isn't an error, and `doctor` acts on it   [S2] [BUG]

- Tests: J-16
- Actual:
  - Changing `key: PROJ-182` to `PROJ-999998` → `status` "nothing to push", and `push` plans nothing.
  - `doctor` (fix mode) would rename the file to `PROJ-999998. lt j16.md` and repoint PROJ-182's database row at it.
  - Editing `jired.base_updated` is silently ignored with no warning (S3).
- Expected: architecture.md: "edits to key/id: hard error". Sync block: "local edits ignored with a warning".

---

## S3

- **F-001** — `make ci` fails at `cargo deny`: `sha2 0.11.2` is yanked. Not Cloud-specific; fmt, clippy and all 1,188 tests are green.
- **F-006** — A custom datetime is written in the profile zone (`2026-11-20T15:30:00.000+0100`), while `created`/`updated` are UTC `Z`. A profile-zone change would rewrite it. The runbook expected UTC; SPEC-0001-commands.md is silent.
- **F-007** — `boards/<board>/` folders list every workspace issue, whatever the board's filter. *LT board 2* (filter `labels = lt-b2`, which matches nothing) held all 27, and a board move then shows up in both boards.
- **F-008** — `list` sorts keys as text: PROJ-1, PROJ-10…19, PROJ-2.
- **F-009** — `custom:` carries empty JSM/Statuspage fields on every issue (`customfield_10002` Organizations `[]`, `customfield_10038` Status pages `[]`). Deleting the line would send a clear.
- **F-013** — OBS-like:
  - An unknown priority isn't checked at plan time. Cloud's 400 ("Specify the Priority (name) in the string format") surfaces as exit 1 kind generic.
  - An unknown component name is **auto-created** by Cloud (admin bot) and the push reports ok.
- **F-014** — `set --field customfield_10043 --value ""` → "changed: true, differs: false", nothing is sent, and the server keeps 8. Probably the same root as F-002.
- **F-018** — `sprint add <sub-task>` stages a sprint change (exit 0, file dirty) that push then plans nothing for, silently. The runbook expected exit 2 naming the parent; SPEC-0001-commands.md doesn't say.
- **F-020** — Every staging command with `--dry-run` reports `"pushed": true` in its JSON (label, link, comment, logwork, transition, set, sprint add, attach), although `push.dry_run` is true and nothing was sent.
- **F-023** — Description round trip (H-09) isn't byte-identical: nested bullets come back with blank lines between levels (`- a\n\n  - b\n\n    - c`), which turns a tight list loose. It's stable afterwards. A bare issue key stays plain text.
- **F-025** — `filter create --share project:PROJ --share authenticated`: both `POST …/permission` succeed, but Cloud keeps only `loggedin`, and jired doesn't say the project share was dropped. `filter share --add global` is refused by Cloud ("cannot be shared with the public anymore") → exit 1 generic.
- **F-026** (DOC) — `pull --strategy merge` with a frontmatter conflict leaves `priority: Highest` in the file. There's no `field: {ours, theirs}  # jired-conflict` as sync-algorithm.md says; the conflict lives only in state.db. Body conflicts do get markers.
- **F-027** — `clean --dry-run --force` still keeps dirty orphans ("gone from the server", dirty). SPEC-0001-commands.md §clean: "never dirty files without `--force`".
- **F-028** — Pushing to an issue deleted on the server:
  - It exits 2 with kind `usage`, and the message leaks the query string ("PROJ-106?fields=updated: Issue does not exist…").
  - Incremental fetch/pull never notices the deletion; only `fetch --full` does.
  - The failed op stays `pending`, and `status` keeps recommending `push --resume`, which fails again.
- **F-030** — Read-only regions that hide their content:
  - `decisionList` (no decision text); a table with a header column or merged cells (no cells); `emoji` (no character); `date` (epoch ms).
  - `inlineCard`/`blockCard`/`embedCard` (no URL).
  - Text with underline/colour/sub/sup: shown as "[jired: text — read-only]", and the words themselves vanish from the file.
  - The media label shows the media UUID, not the file name (SPEC-0002-markdown-format.md shows "media login-trace.png").
- **F-031** (DOC) — Editing one paragraph rewrites the whole description. An untouched converted table loses `colwidth`, and an untouched paragraph's marks are reordered. Raw regions stay byte-identical.
- **F-032** — An exit-6 push result has only `error`/`error_kind`/`hint`: the `issue`/`regions`/`node_types` details that `push.rs:606` attaches never reach the JSON. With `--allow-lossy`, jired's own label is pushed into Jira: the edited panel became a blockquote reading "⚠️ **[jired: Jira panel (info) — read-only]** info panel EDITED".
- **F-033** — Attachments the lazy pull downloads are recorded `downloaded=0` with no sha256. So `attachments list` says `downloaded:false`, and `attachments prune` keeps them as "unverified" (only explicitly pulled files are pruned).
- **F-034** — After `reset KEY`, where the only change was a locally modified attachment, `status` still lists the issue as dirty `[attachments]` while `diff` says "no differences".
- **F-035** — The network-error hint says "`jired doctor` verifies connectivity", but doctor has no connectivity check: behind a dead proxy every check is ok and it exits 0.
- **F-036** (perf) — A full pull/init does one `GET /issue/{key}/remotelink` per issue: 1,000 of ~1,020 requests and ~2 of the 2:07 minutes for LOAD. `fetch --full` alone took 6 s.
- **F-037** — `jired-record` (M7.4):
  - (a) It writes 7 of the ~30 files `FixtureClient` reads. Missing: `assignable-*`, `board-*-{columns,config,projects}`, `boards`, `changelog-*`, `comments-*`, `createmeta-*`, `editmeta-*`, `filters`, `linkTypes`, `search-page`, `sprints`, `sprints-*`, `transitions-{key}`, `users`, `worklogs-*`.
  - (b) The scrubber treats `fields.project {key,name}` as a person. Issues come out as project `person4`/`person5` with keys `person4-13`, while `projects.json` keeps `PROJ`.
  - (c) "5 issue(s) of 6 matched": Cloud search has no total.
  - (d) `--jql` without `--project` fails with `GET /project//versions` → "No project … 'versions'".
  - Identity scrubbing held: no host, email, account id, name, cloudId or media host; mention attrs scrubbed.
- **F-038** — Cancelling `create -i` / `sprint create -i` with Esc → "error: cancelled …", exit 1, kind generic.

## DOC (runbook)

- **F-005** — The runbook disagrees with the build:
  - `lt.sh` exports `JIRED_CREDS_STORAGE=local_db`, which overrides D-10's `config set creds.storage user_config --global`, so D-10 can't pass as written.
  - `jired config list --global` doesn't exist (R-03).
  - D-16 expects a connectivity check that doctor doesn't have.
  - E-10 lists `assignee_id` as a column (it's a JSON field).
  - H-06's follow-up order contradicts ADR-0023 (jired sends sprint before the transition, which is what ADR-0023 says).
  - J-08/J-09 expect `push --resume` to finish everything, but it only replays the journal; untouched dirty issues need a plain push.
  - G-21 doesn't need a peer (the bot can remove itself as watcher).
  - Template `gh-simplified-agility-kanban` made a team-managed project without any story-point field on its screens.
