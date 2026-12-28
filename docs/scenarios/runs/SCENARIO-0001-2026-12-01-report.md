# Cloud live test — report

## 1. Build, site, inputs

| | |
|---|---|
| jired | 0.41.1, commit `f0d5f22c3ffd86ff63d1e3f7e98e2bea3635bce1` (clean), release build, aarch64 |
| Date | 2026-12-01, run `20261201T1027Z` |
| Site | `<site>`, `deploymentType: Cloud`, `version 1001.0.0-SNAPSHOT`, `buildNumber 100297` |
| Bot | site admin + Jira admin, classic API token, profile tz in a UTC+1 zone, locale en_US, `emailAddress` present |
| Peer | **none**. One account only, so every **[peer]** test is BLOCKED (H1) |
| H-steps | none done. H3 couldn't be done through the API (see F-010). mitmproxy was installed with `uv` for L-05b |
| `make ci` | fmt, clippy and 1,188 tests green; `cargo deny` red on a yanked `sha2 0.11.2` (F-001). Run continued |

**Provisioning (B).** PROJ was created as company-managed Scrum (board 2, plus "LT board 2", id 5). OPS was created as team-managed Kanban (board 3), and LOAD as company-managed Kanban (board 4). All three templates were accepted by `POST /project`. Further setup:

- 14 `LT *` custom fields with their options, placed on PROJ's three screens. *Story Points* (`customfield_10043`), *Affects versions* and *Environment* had to be added to the screens by hand.
- The OPS template has no story-point field on its screens.
- The bot was granted `DELETE_ISSUES` in *Default software scheme*, because it lacked it. The grant was kept.

**Side effects left on the site:**

- Closed sprints `LT Y …` and `LT A …`.
- Versions `lt2-…`, `lt-arch-…`, `lt-ship-…` and `lt-ship2-…`: `DELETE /version` answered 401 "user … does not have permission".
- `/myself.timeZone` now reports `GMT` after a `PUT /mypreferences?key=jira.user.timezone` probe. JQL and rendered times still use the UTC+1 zone. **Check Personal settings → Time zone** on the bot.

## 2. Totals

| Phase | PASS | FAIL | OBS | BLOCKED | SKIP |
|---|---|---|---|---|---|
| A | 5 | 1 | 0 | 0 | 0 |
| B | 7 | 0 | 0 | 1 | 0 |
| C | 3 | 0 | 1 | 0 | 0 |
| D | 12 | 1 | 2 | 1 | 1 |
| E | 16 | 3 | 0 | 1 | 0 |
| F | 1 | 1 | 2 | 2 | 1 |
| G | 17 | 7 | 3 | 2 | 0 |
| H | 7 | 3 | 0 | 0 | 0 |
| I | 16 | 1 | 1 | 1 | 0 |
| J | 11 | 5 | 0 | 1 | 0 |
| K | 4 | 3 | 0 | 1 | 2 |
| L | 9 | 1 | 1 | 0 | 0 |
| M | 7 | 1 | 1 | 2 | 0 |
| N | 6 | 0 | 0 | 0 | 0 |
| O | 3 | 0 | 2 | 0 | 0 |
| P | 2 | 1 | 1 | 0 | 0 |
| Q | 3 | 2 | 0 | 0 | 2 |
| R | 3 | 0 | 2 | 0 | 0 |
| **all** | **132** | **30** | **16** | **12** | **6** |

Every runbook id is in `results.tsv` exactly once (196 lines).

## 3. Findings by severity (details in [2026-12-01-findings.md](SCENARIO-0001-2026-12-01-findings.md))

**S1**
- F-002: `story_points` is bound to the wrong field (`10016` vs the board's `10043`). An edit cleared Story Points on the server, and phantom edits appear after a state rebuild.
- F-011: `fetch --updated-since` tombstones every issue outside its result; `clean` then offers to delete the files.
- F-021: a create interrupted after the POST (kill -9, or disk full) leaves a file that doctor + pull turn into a duplicate create.
- F-010: the watermark is a UTC literal, but JQL is read in the profile tz. The server half is confirmed; lost updates west of UTC.

**S2**
- F-003: an init URL with a path is not cut, and host case is not normalised.
- F-004: an `http://` URL sends the credential in clear, and the hint blames the token.
- F-012: `--updated-since` is passed into JQL verbatim, and Cloud silently matches nothing.
- F-015: `set` doesn't split comma lists for custom multi/checkbox/labels (labels accepts `"x,y"`), and rich text is sent as a string.
- F-016: `--verify` false mismatches for datetime and cascade values.
- F-017: `--verify` flags `epic` after a correct parent change; the `epic:` edit hint is confusing on Cloud.
- F-019: a new `## Children` line is silently dropped (the text is lost).
- F-022: `create --epic` sets no parent on Cloud.
- F-024: named-key fetch/pull goes through eventually-consistent JQL. A new or missing key gives fetched 0, exit 0, and no warning.
- F-029: a `key:` edit is not an error, and doctor would rename the file and repoint the db row.

**S3:** F-001, F-006, F-007, F-008, F-009, F-013, F-014, F-018, F-020, F-023, F-025, F-026, F-027, F-028, F-030, F-031, F-032, F-033, F-034, F-035, F-036, F-037, F-038. **DOC:** F-005.

## 4. Observations M7 asked for

**`myself` shape (D-02, M7.1).** Keys: `self, accountId, accountType, emailAddress, avatarUrls{48x48,24x24,16x16,32x32}, displayName, active, timeZone, locale, groups{size,items}, applicationRoles{size,items}, expand`. These are all strings except `active` (boolean) and the sizes (numbers). `emailAddress` is present for the bot; the hidden-email case is BLOCKED (H2).

**Scoped token (D-14, M7.9).** BLOCKED (H5). `GET https://<site>/_edge/tenant_info` answers unauthenticated with `{"cloudId": "<uuid>"}`, which is the input the gateway option needs.

**Timezone probe (F-02, M7.3).** Profile UTC+1, issue updated at U:

| literal | `updated >= U−30m` | `updated >= U+30m` |
|---|---|---|
| UTC wall time | 1 | **1** |
| profile-local wall time | 1 | 0 |

Jira reads the literal in the profile zone, so the UTC watermark is read as one hour earlier here. At UTC−8 it would be read as 8 hours later, which is a silent miss.

- `PUT /rest/api/3/mypreferences?key=jira.user.timezone` answers 2xx without changing the effective zone. Afterwards `/myself.timeZone` said `GMT` while JQL still used +01:00, so don't trust `/myself.timeZone` for this.
- F-03/F-04 need the human step H3.

**Attachment redirect chain (L-05, M7.7/M7.10).**

- `GET /rest/api/3/attachment/content/{id}` (with auth) → **303** → `https://api.media.atlassian.com/file/{uuid}/binary`.
- Under mitmproxy, the media request carried **no** `Authorization` and no `Cookie`, and the bytes' sha256 matched.
- Uploads with `X-Atlassian-Token: no-check` work, including a 5 MiB file and a Cyrillic filename.

**429 headers (M-04, M7.10).** 40 parallel `GET /myself` gave 1,001 of 3,000 answers as 429. Headers seen:

- On every response: `x-ratelimit-limit: 350`, `ratelimit-policy: "jira-burst-based";q=100;w=1`, `ratelimit: "jira-burst-based";r=<remaining>;t=<n>`.
- On 429 responses: `retry-after: 1`, `ratelimit-reason: jira-burst-based`, `x-ratelimit-reset: <ISO minute>`.

`fetch --full` and `pull --full` run during a burst (including one against `remotelink`) **got no 429**, so jired's backoff was not exercised live.

**Scale (O, M7.11).** LOAD has 1,000 issues; every tenth has 3 comments and 2 worklogs.

| | wall | requests | other |
|---|---|---|---|
| init (cold pull) | 2:07 | ~1,020 (1,000 are per-issue `remotelink`, F-036) | peak RSS 276 MB; state.db 22.9 MB |
| no-op pull | 4.1 s | 11 | touched 0 (re-read 352 because of F-010) |
| 20 oob edits → pull | 4.8 s | 30 | changed 20, renamed 20 |
| `fetch --full` | ~6 s | 10 search pages | |
| killed full fetch → fetch | — | — | `resumed: true`, 1,000 rows |

The fixture scale suite runs cold pull at 0.7 ms/issue with 2.3 KiB/issue of state. Live is ~127 ms/issue (network plus remotelink N+1) and 22.9 KB/issue (real `*all` payloads).

**Recorder (P, M7.4).** It wrote 7 files (serverInfo, myself, projects, versions, fields, issues, transitions) out of the ~30 FixtureClient reads; the missing list is in F-037. Identity scrubbing held: host, email, account id, display name, cloudId, media host and ADF mentions are all clean. The scrubber over-scrubs the project key and name into person tokens.

**Custom-field types (E-02, G-08).** The read shapes:

- select → `Platform`; multi/checkbox → YAML list; radio → value; number → float; date → `YYYY-MM-DD`.
- datetime → the server string in profile tz (F-006); user → `@[Name](id)`; users → list of mentions; labels → list; url/text → string.
- paragraph → raw ADF; cascade → raw incl. `self` URLs.

Editing the file and clearing the field worked for all 14 types. `set` failures are covered in F-015, and verify false positives in F-016.

| field | file edit | `set` | clear |
|---|---|---|---|
| select, radio, number, date, user, users, url, text | ok | ok | ok |
| multi, checkboxes | ok | 400 (F-015) | ok |
| labels | ok | wrong value `["x,y"]` (F-015) | ok |
| datetime | ok, verify exit 10 (F-016) | ok | ok |
| cascade | ok, verify exit 10 (F-016) | — | ok |
| paragraph | ok (raw ADF) | 400 (F-015) | ok |

**Editmeta/createmeta (M7.8).**

- A sub-task's editmeta carries `parent` with `required: true, operations: ["set"], schema issuelink`, and Cloud **does** apply a re-parent through a field update (G-15 passed: re-read moved, both parents' `## Children` rewritten).
- PROJ Story editmeta has 34 fields, including `customfield_10043` and not `10016`.
- The team-managed OPS Story editmeta has 18 fields: no priority, no story points, `parent` optional.
- The two styles describe fields the same way (`required`, `operations`, `schema`).
- Saved as `api/editmeta-{subtask,proj-story,ops-story}.json` and `api/createmeta-{proj,ops}-story.json`.

**Other Cloud facts.**

- Links: `POST /issueLink {inwardIssue: A, outwardIssue: B}` with Blocks means "A blocks B". jired gets the direction right.
- An unknown component is auto-created for an admin.
- Adding an `authenticated` filter share drops narrower shares, and public sharing is refused.
- `/search/jql` answers a nonexistent key with an empty page.
- Simplified workflows let every status reach every other.

## 5. M7 tick map (the run ticks nothing)

| M7 box | Tests | Enough to tick? |
|---|---|---|
| M7.9 classic token: init, whoami, wrong token exit 3 | D-01–D-05, D-09, D-11 | yes for these; "revoked mid-push" is BLOCKED (H8) |
| M7.9 scoped token answer | D-14 | no (H5) |
| M7.9 URL with a path is cut to the site | D-06 | **no: fails (F-003)** |
| M7.9 custom domain / deployment guess | D-07, D-15 | partial: `--deployment datacenter` on Cloud is corrected to cloud and keeps api-token; custom domain SKIP |
| M7.9 hidden email | E-15, K-08 | no (H1/H2) |
| M7.9 token reaches no log/trace/journal/recording | N-01, N-02, N-06, P-04 | yes |
| M7.3 incremental fetch timezone | F-02, E-04 | server half yes; fix needed (F-010) |
| M7.5 read path matches server | E-01–E-20 | mostly; blocked on F-002/F-006/F-007 |
| M7.6 ADF corpus round-trips | K-01–K-09 | no: corpus is API-authored (H4); raw regions byte-identical, see F-030–F-032 |
| M7.7 sub-task re-parent on Cloud | G-15 | **yes** (applied and re-read) |
| M7.7 concurrency / crash recovery | J-01–J-16 | no: F-021, F-028 |
| M7.7 attachment content via media redirect | L-01–L-05 | yes |
| M7.8 Cloud screen gate | editmeta observations above | evidence collected; decision pending |
| M7.10 rate limits / backoff | M-04 | headers recorded; backoff not exercised |
| M7.10 media host gets no credential | L-05b | yes |
| M7.11 scale | O-02–O-05 | numbers recorded (F-036) |
| M7.4 recorder | P-01–P-04 | no: 7/30 files, project over-scrubbed |

Evidence (steps, server reads, workspaces) stayed in the run directory outside the repository, as the runbook requires; paths in `findings.md` are relative to it.
