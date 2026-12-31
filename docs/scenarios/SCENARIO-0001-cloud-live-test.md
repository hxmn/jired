# Cloud live test campaign — runbook

A hands-on test of jired against a real Jira Cloud site: every command that
talks to the server, driven by hand against a sandbox and checked by reading the
server back. It is written to be handed to an agent with a shell, this
repository and the sandbox's credentials. That agent should be able to run it
end to end and return a results matrix and a findings list. Nothing in this
file assumes earlier context.

**Why this exists.** Every Cloud test replays `tests/fixtures/cloud/`, which
was written by hand from Atlassian's documentation, so it proves only that
jired agrees with itself. This runbook was run once, on 2026-12-01 against
0.41.1 ([report](runs/SCENARIO-0001-2026-12-01-report.md),
[findings](runs/SCENARIO-0001-2026-12-01-findings.md)); the corrections that
run's finding F-005 asked of it are made below, and the behaviour its other
findings changed (0.42.1–0.43.1) is what the expectations now describe
([M7](../plans/PLAN-0007-cloud-verification.md), *Status*). M7 plans the permanent
machinery: an OpenAPI contract test, recorded fixtures, `tests/live_cloud.rs`
and a weekly job. This runbook comes before that machinery. It produces the
live observations M7's tasks are waiting on (M7.1, M7.3, M7.5–M7.11), and it
finds the bugs first, while they are still cheap.

**What the campaign does not do.** It does not change jired's code during the
run. The binary is pinned at the start, so every observation is about one build.
Fixing what it finds comes afterwards, under the rules in
[After the run](#after-the-run-turning-findings-into-work).

## Contents

1. [Ground rules](#1-ground-rules)
2. [Inputs and human-only steps](#2-inputs-and-human-only-steps)
3. [Run layout and the helper library](#3-run-layout-and-the-helper-library)
4. Phases (the order to run them in is under *Order* below):
   [A Preflight](#phase-a--preflight) ·
   [B Sandbox](#phase-b--sandbox-provisioning) ·
   [C Seed corpus](#phase-c--seed-corpus) ·
   [D Auth and init](#phase-d--auth-init-identity) ·
   [E Read path](#phase-e--read-path) ·
   [F Incremental fetch and timezone](#phase-f--incremental-fetch-and-the-timezone-question) ·
   [G Writes](#phase-g--every-write-one-at-a-time) ·
   [H Create](#phase-h--creating-issues) ·
   [I Agile and admin writes](#phase-i--sprints-versions-filters-watchers) ·
   [J Concurrency and recovery](#phase-j--concurrency-conflicts-recovery) ·
   [K Rich text](#phase-k--rich-text-adf) ·
   [L Attachments](#phase-l--attachments) ·
   [M Paging, limits, failures](#phase-m--paging-limits-failures) ·
   [N Secrets](#phase-n--secrets-and-leaks) ·
   [O Scale](#phase-o--scale) ·
   [P Recorder](#phase-p--recorder-dry-run) ·
   [Q Interactive screens](#phase-q--interactive-screens-optional) ·
   [R Cleanup](#phase-r--cleanup)
5. [Reporting](#5-reporting)
6. [After the run](#after-the-run-turning-findings-into-work)

**Order.** A → B → C → D → E → F → G → H → I → J (except J-08 and J-11) → K →
L → O → M → J-08, J-11 → P → Q → N → R. Phase O seeds the 1,000-issue project
that M and those two J tests need. M-04, the rate-limit burst, goes late
because it can slow everything after it. N scans everything the run produced,
so it comes last before cleanup.

---

## 1. Ground rules

1. **The sandbox only.** Every request goes to the one dedicated test site. The
   user has said it is for testing and that nothing on it needs protecting, so
   any write, delete, burst or admin change on it is allowed. No other Jira is
   touched, including any other site the same credentials can reach.
2. **The site is a secret.** Its hostname, the account emails, account ids and
   display names never go into a commit, an issue on GitHub, a fixture or a
   message outside the run directory. Everything the run produces lives under
   `$LT_HOME` (outside the repository). When an observation is written back into
   `docs/` afterwards, it is written with `<site>`, `bot` and `peer` in place
   of the real values.
3. **Tokens never go on a command line.** A token on argv shows up in `ps`, in
   shell history and in the step logs this runbook keeps. curl reads credentials
   from a `0600` netrc file. jired reads the token from `JIRED_TOKEN`, set only
   for the one `init`/`doctor` invocation that needs it.
4. **Never believe jired's own report.** Every write is verified by an
   independent re-read through the REST API (the `api`/`iget` helpers below),
   comparing the server's JSON with what was asked for. `push --verify` is also
   tested, as a feature, and its answer is compared with the independent read.
   It is never the evidence.
5. **The spec is the oracle.** Expected behaviour comes from
   [SPEC-0001-commands.md](../specs/SPEC-0001-commands.md), [sync-algorithm.md](../sync-algorithm.md),
   [SPEC-0002-markdown-format.md](../specs/SPEC-0002-markdown-format.md) and the README. Each test cites
   the section it relies on. Where this runbook and `SPEC-0001-commands.md` disagree,
   `SPEC-0001-commands.md` is the contract. Record the disagreement as a `DOC` finding.
6. **One build, pinned.** Build once in Phase A, copy the binaries into the run
   directory, and use only those. Record `jired --version`. If a fix becomes
   necessary to continue, stop the phase, record it as a blocker, and carry on
   with the phases that do not depend on it.
7. **Record everything, judge afterwards.** Each step's argv, stdout, stderr and
   exit code are kept (the `jr` helper does this). An unexpected result is
   recorded with its evidence even when its cause is unclear. "Couldn't tell" is
   a valid outcome; a guess is not.
8. **Tests own their issues.** Read-path tests use the persistent seed corpus
   (Phase C, label `jired-corpus`) and never change it. Every write test creates
   its own issues through the API, labelled `jired-live` and `lt-$LT_RUN`, so a
   failed test cannot poison the next one and Phase R can sweep up.
9. **Wait for the index, not the clock.** Cloud's search index trails writes by
   seconds. A JQL-based check polls (`wait_jql`). An issue `GET` by key is
   consistent at once and needs no wait.
10. **A human step that has not been done means BLOCKED, not FAIL.** Mark the
    test `BLOCKED` with the missing step's id (H1…H9) and continue.

## 2. Inputs and human-only steps

### What the agent is given

| Input | Required | Notes |
|---|---|---|
| `JIRED_CLOUD_URL` | yes | `https://<site>.atlassian.net`, no path |
| `JIRED_CLOUD_EMAIL`, `JIRED_CLOUD_TOKEN` | yes | The **bot** account and a *classic* API token (id.atlassian.com → Security → API tokens). The bot should be a site admin and a Jira admin, so Phase B can create projects and fields. Without admin rights, Phase B becomes a list of things to ask for |
| `PEER_EMAIL`, `PEER_TOKEN` | strongly recommended | A second account (**peer**) with its own classic token. It is the "someone else": concurrent edits, assignee, mention, watcher and filter-owner targets. Without it, tests marked **[peer]** are `BLOCKED` |
| Admin access to the site in a browser | for H-steps | Only for the human-only steps below |

### Human-only steps (do these before the handoff when possible)

Some things have no REST API, or need an inbox or a browser. Do them up front
and tell the agent which ones were done. The agent records the answer in
`sandbox.env` as `H1=done`, `H2=skipped` and so on.

| Id | Step | Unblocks |
|---|---|---|
| H1 | Invite the peer account (it needs an inbox), make it a member of every test project, and mint its classic token | every **[peer]** test |
| H2 | In the **peer's** Atlassian profile, set email visibility to *Only you* | the hidden-email path (D-02, E-15, G-10, K-10) |
| H3 | Be ready to change the **bot's** Jira timezone (Personal settings → General → Time zone) when Phase F asks: first `America/Los_Angeles`, then `Europe/Moscow` (UTC+3), then back. The agent will pause and ask | F-03…F-05 |
| H4 | Author the ADF corpus issues **in Cloud's editor** (list in K-00). The editor's ADF carries `localId`s, mark order and empty paragraphs that the API never produces | K-01…K-04 at full strength. Without it they run on API-authored ADF and say so |
| H5 | Mint a **scoped** API token for the bot (id.atlassian.com → Create API token *with scopes*; tick read and write for Jira) | D-14 |
| H6 | Install *Smart Checklist for Jira* (free tier) from the Marketplace and enable it for the company-managed project | G-23, H-07's checklist part |
| H7 | Company-managed project: give the `Done` transition a screen that requires *Resolution*, and add an optional *Comment* | G-11c |
| H8 | During J-09b, revoke a second classic bot token while a long push runs (the agent will say when) | J-09b |
| H9 | Optional: start a Standard or Premium trial, for an issue-security level the bot cannot see (the "restricted issue") and project archiving | M-06b, M-06c |

## 3. Run layout and the helper library

```
$LT_HOME = ~/jired-live                 (chmod 700, outside the repository)
├── secrets/                            (chmod 700)
│   ├── creds.env                       JIRED_CLOUD_URL/EMAIL/TOKEN, PEER_EMAIL/TOKEN
│   ├── netrc.bot  netrc.peer           (chmod 600) curl credentials
│   └── secret-key                      JIRED_SECRET_KEY for local_db credentials
├── sandbox.env                         ids that outlive a run: projects, fields, boards, corpus keys, H-step status
└── runs/$LT_RUN/                       one directory per run, LT_RUN=$(date -u +%Y%m%dT%H%MZ)
    ├── lt.sh                           the helper library below
    ├── bin/jired  bin/jired-record     the pinned build
    ├── steps/<ID>.{cmd,out,err,rc}     every jired invocation
    ├── api/                            saved server reads used as evidence
    ├── ws/<name>/                      workspaces (main = PROJ, ops = OPS, load = LOAD, …)
    ├── results.tsv                     ID ⇥ STATUS ⇥ FINDINGS ⇥ NOTE
    ├── findings.md                     one entry per finding (format in §5)
    └── report.md                       the summary handed back
```

Write `lt.sh` exactly like this, then `source` it from **bash** (not zsh: the
helpers rely on bash's temporary-assignment and `printf %q` behaviour).

```bash
# lt.sh — helper library for the Cloud live test campaign. Source from bash.
set -o pipefail
: "${LT_HOME:?}" "${LT_RUN:?}"
LT_ROOT="$LT_HOME/runs/$LT_RUN"
source "$LT_HOME/secrets/creds.env"
[[ -f $LT_HOME/sandbox.env ]] && source "$LT_HOME/sandbox.env"

# Credentials go to .jired/session.db, encrypted with a per-machine passphrase.
# No keychain: a test run must not write into the user's real one.
export JIRED_NO_KEYRING=1 JIRED_CREDS_STORAGE=local_db NO_COLOR=1
export JIRED_SECRET_KEY="$(cat "$LT_HOME/secrets/secret-key")"
J="$LT_ROOT/bin/jired"
BASE="${JIRED_CLOUD_URL%/}"
mkdir -p "$LT_ROOT"/{steps,api,ws,schemas}

# jr ID ARGV… — run jired as step ID; keep argv, stdout, stderr, exit code.
jr() {
  local id=$1; shift
  local d="$LT_ROOT/steps"
  printf '%q ' "$@" > "$d/$id.cmd"; echo >> "$d/$id.cmd"
  "$J" "$@" > "$d/$id.out" 2> "$d/$id.err"
  local code=$?; echo "$code" > "$d/$id.rc"
  printf '[%s] exit %s\n' "$id" "$code"
}
rc()  { cat "$LT_ROOT/steps/$1.rc"; }
out() { cat "$LT_ROOT/steps/$1.out"; }
err() { cat "$LT_ROOT/steps/$1.err"; }
expect_rc() { [[ $(rc "$1") == "$2" ]] || { echo "[$1] expected exit $2, got $(rc "$1")" >&2; return 1; }; }

# api_as WHO METHOD PATH [curl args…] — independent REST call; body on stdout,
# non-2xx returns 1 with the status on stderr.
api_as() {
  local who=$1 method=$2 path=$3; shift 3
  local body code; body=$(mktemp)
  code=$(curl -sS --netrc-file "$LT_HOME/secrets/netrc.$who" -X "$method" \
           -H 'Accept: application/json' -H 'Content-Type: application/json' \
           -o "$body" -w '%{http_code}' "$BASE$path" "$@")
  cat "$body"; rm -f "$body"
  [[ $code == 2* ]] || { echo "HTTP $code $method $path" >&2; return 1; }
}
api()  { api_as bot  "$@"; }
peer() { api_as peer "$@"; }
iget() { api GET "/rest/api/3/issue/$1?fields=${2:-*all}&expand=${3:-names}"; }
# Save a server read as evidence: save NAME < json
save() { cat > "$LT_ROOT/api/$1.json"; }

# Multipart upload: the JSON Content-Type above would break it.
api_upload() {  # KEY FILE [who]
  curl -sS --netrc-file "$LT_HOME/secrets/netrc.${3:-bot}" -X POST \
       -H 'X-Atlassian-Token: no-check' -F "file=@$2" \
       "$BASE/rest/api/3/issue/$1/attachments"
}

adf_text() { jq -cn --arg t "$1" '{type:"doc",version:1,content:[{type:"paragraph",content:[{type:"text",text:$t}]}]}'; }

# mkissue PROJECT TYPE SUMMARY [EXTRA_FIELDS_JSON] — create a run-owned issue, print its key.
mkissue() {
  local extra=${4:-'{}'}
  local f; f=$(jq -cn --arg p "$1" --arg t "$2" --arg s "$3" --arg run "lt-$LT_RUN" \
        --argjson x "$extra" \
        '{project:{key:$p},issuetype:{name:$t},summary:$s,labels:["jired-live",$run]} + $x')
  api POST /rest/api/3/issue -d "{\"fields\":$f}" | jq -r .key
}

# search_keys JQL — up to 100 keys, straight from the server.
search_keys() {
  api POST /rest/api/3/search/jql \
    -d "$(jq -cn --arg q "$1" '{jql:$q,maxResults:100,fields:["key"]}')" | jq -r '.issues[].key'
}
# wait_jql JQL N — poll until the index returns exactly N issues (N ≤ 100).
wait_jql() {
  local i n
  for i in $(seq 1 30); do
    n=$(search_keys "$1" | wc -l)
    [[ $n -eq $2 ]] && return 0
    sleep $(( i < 6 ? 2 : 10 ))
  done
  echo "wait_jql: '$1' gave $n, wanted $2" >&2; return 1
}

# Files a command touched: mark before, touched WS after.
mark_time() { touch "$LT_ROOT/.mark"; }
touched()   { find "$1" -path "$1/.jired" -prune -o -newer "$LT_ROOT/.mark" -print | grep -v "^$1\$"; }
# Content manifest of a workspace, symlinks included, .jired excluded.
manifest() {
  (cd "$1" && { find . -path ./.jired -prune -o -type f -print0 | sort -z | xargs -0 -r sha256sum
               find . -path ./.jired -prune -o -type l -printf '%p -> %l\n' | sort; })
}

# validate STEP SCHEMA — check a --json stdout against `jired schema SCHEMA`.
validate() {
  "$J" schema "$2" > "$LT_ROOT/schemas/$2.json" || return 1
  check-jsonschema --default-filetype json --schemafile "$LT_ROOT/schemas/$2.json" "$LT_ROOT/steps/$1.out"
}

# leakscan PATH… — any file holding the token or the Basic header built from it.
leakscan() {
  local b64; b64=$(printf '%s:%s' "$JIRED_CLOUD_EMAIL" "$JIRED_CLOUD_TOKEN" | base64 -w0)
  grep -rlaF -e "$JIRED_CLOUD_TOKEN" -e "$b64" "$@" 2>/dev/null
  [[ -n ${PEER_TOKEN:-} ]] && grep -rlaF -e "$PEER_TOKEN" "$@" 2>/dev/null
  return 0
}

# Results and persistent sandbox ids.
mark()    { printf '%s\t%s\t%s\t%s\n' "$1" "$2" "${3:-}" "${4:-}" >> "$LT_ROOT/results.tsv"; }  # ID STATUS [FINDINGS] [NOTE]
sbx_set() { touch "$LT_HOME/sandbox.env"; sed -i "/^export $1=/d" "$LT_HOME/sandbox.env"; echo "export $1=$(printf %q "$2")" >> "$LT_HOME/sandbox.env"; export "$1=$2"; }
ws()      { echo "$LT_ROOT/ws/$1"; }
```

Commands in the phase tables are written without `--dir`. Run them from inside
the workspace the phase names (`cd "$(ws main)"`), or add `--dir`: `jr` runs the
pinned binary in the current directory.

Statuses for `mark`: `PASS`, `FAIL` (with a finding id), `OBS` (an observation
M7 needs; no expectation to fail), `BLOCKED` (with the H-step or the failed
prerequisite), `SKIP` (not applicable here, with the reason).

If your harness refuses a foreground `sleep`, run anything that uses `wait_jql`
inside one larger script, or in the background, rather than dropping the wait.
A check that does not wait for the index will report false failures.

---

## Phase A — Preflight

| Id | Do | Expect |
|---|---|---|
| A-01 | Check the tools: `curl jq sqlite3 git base64 sha256sum`, and `check-jsonschema` (`pipx install check-jsonschema` or `uv tool install check-jsonschema`). Optional: `tmux` (Phase Q), `mitmproxy` (L-05b), `/usr/bin/time` (Phase O) | All present. A missing optional tool turns its tests into `SKIP` |
| A-02 | Create `$LT_HOME` and `secrets/` (`chmod 700`), write `creds.env`, then the netrc files: `machine <host> login <email> password <token>`, `chmod 600`. Generate `secret-key` with `head -c 32 /dev/urandom \| base64` | `stat -c %a` gives 700 for the dirs and 600 for the files |
| A-03 | In the repo, at `main`: `git status --porcelain` (empty), `make pre-release`, then `cargo build --release --locked --bins`. Copy `target/release/jired` and `jired-record` into `$LT_ROOT/bin/`. Write `lt.sh` and source it | `make pre-release` green. If it is red, stop: the campaign tests a known-good build |
| A-04 | `jr A-04 --version`; `git rev-parse HEAD` | Record both at the top of `report.md`. The commit must not end in `-dirty` |
| A-05 | `api GET /rest/api/3/serverInfo \| save serverInfo`; `api GET /rest/api/3/myself \| save myself-bot`; the same with `peer` | 200 from both. Record `deploymentType` (`Cloud`), `version`, `buildNumber`, and the bot's `timeZone`, `accountId`, `locale`, and whether `emailAddress` is present. `sbx_set BOT_ID …`, `sbx_set PEER_ID …` |
| A-06 | `api GET /rest/api/3/mypermissions?permissions=ADMINISTER,CREATE_PROJECT` | Say in `report.md` whether the bot can provision (Phase B) or only use what exists |

## Phase B — Sandbox provisioning

Idempotent: each step looks first and creates only what is missing, so a
re-run of a later campaign starts here and changes nothing. Every id goes into
`sandbox.env` with `sbx_set`. Project keys default to the ones M7 uses. If a
key is taken by something that is not a test project, pick another and set
`P`, `K`, `L` accordingly.

| Var | Default | What |
|---|---|---|
| `P` | `PROJ` | Company-managed **Scrum** project. Epics as parents, sprints, sub-tasks, components, versions, custom fields |
| `K` | `OPS` | Team-managed **Kanban** project. Per-project field ids, a board with no sprints |
| `L` | `LOAD` | Company-managed project holding the 1,000 bulk issues for paging and scale (Phases M, O), so the other workspaces stay quick |

**B-01 Projects.** `api GET /rest/api/3/project/$P`. If it answers 404, create
the project with `POST /rest/api/3/project`:

```json
{"key":"PROJ","name":"jired live PROJ","projectTypeKey":"software",
 "projectTemplateKey":"com.pyxis.greenhopper.jira:gh-simplified-scrum-classic",
 "leadAccountId":"<BOT_ID>","assigneeType":"UNASSIGNED"}
```

`OPS` uses template `com.pyxis.greenhopper.jira:gh-simplified-agility-kanban`
(team-managed). `LOAD` uses `com.pyxis.greenhopper.jira:gh-simplified-kanban-classic`.
If the API refuses a template, create that project in the UI and record which
one in `report.md`. Then record `P_ID`, `K_ID`, `L_ID`, the issue type ids per
project (`GET /rest/api/3/issue/createmeta/{key}/issuetypes`), and the board
ids (`GET /rest/agile/1.0/board?projectKeyOrId=…`) as `P_BOARD`, `K_BOARD`,
`L_BOARD`. Add the peer to each project's members
(`POST /rest/api/3/project/{key}/role/{roleId}` with `{"user":["<PEER_ID>"]}`,
role *Member* or *Developers*) **[peer]**.

**B-02 Custom fields on PROJ.** For each row, find it first
(`GET /rest/api/3/field/search?query=<name>&type=custom`). If it is missing,
create it with `POST /rest/api/3/field`
`{"name","type":"com.atlassian.jira.plugin.system.customfieldtypes:<type>","searcherKey":"com.atlassian.jira.plugin.system.customfieldtypes:<searcher>"}`.
For option fields, add options to the field's default context:
`GET /rest/api/3/field/{id}/context` (if it lists none, create a global one with
`POST /rest/api/3/field/{id}/context` `{"name":"LT default","projectIds":[]}`), then
`POST /rest/api/3/field/{id}/context/{ctx}/option` `{"options":[{"value":"Platform"},…]}`.
For a cascade's children, the same call with `"optionId":"<parent option id>"`.

| Var | Name | type / searcher | Options |
|---|---|---|---|
| `CF_SELECT` | LT Select | `select` / `multiselectsearcher` | Platform, Engineering, Ops |
| `CF_MULTI` | LT Multi | `multiselect` / `multiselectsearcher` | red, green, blue |
| `CF_CHECK` | LT Checkboxes | `multicheckboxes` / `multiselectsearcher` | a, b, c |
| `CF_RADIO` | LT Radio | `radiobuttons` / `multiselectsearcher` | yes, no |
| `CF_CASCADE` | LT Cascade | `cascadingselect` / `cascadingselectsearcher` | EU → Berlin, Paris; US → NYC |
| `CF_NUMBER` | LT Number | `float` / `exactnumber` | |
| `CF_DATE` | LT Date | `datepicker` / `daterange` | |
| `CF_DATETIME` | LT DateTime | `datetime` / `datetimerange` | |
| `CF_USER` | LT User | `userpicker` / `userpickergroupsearcher` | |
| `CF_USERS` | LT Users | `multiuserpicker` / `userpickergroupsearcher` | |
| `CF_LABELS` | LT Labels | `labels` / `labelsearcher` | |
| `CF_URL` | LT URL | `url` / `exacttextsearcher` | |
| `CF_TEXT` | LT Text | `textfield` / `textsearcher` | |
| `CF_PARA` | LT Paragraph | `textarea` / `textsearcher` | (rich text: ADF on Cloud) |

Then add every field to each of `$P`'s screens. List them with
`GET /rest/api/3/screens?queryString=$P`; for each screen, take the first tab
from `GET /rest/api/3/screens/{id}/tabs` and
`POST /rest/api/3/screens/{id}/tabs/{tab}/fields` `{"fieldId":"…"}`. A 400
"already on screen" is fine. Record the ids of the well-known fields too:
Sprint, Story Points (company-managed), Story point estimate (team-managed),
Epic Link if it exists, Rank, Start date, Flagged
(`GET /rest/api/3/field`). Save the whole field list as `api/fields.json`: it
is what `jired fields` is compared with.

**B-03 Components and versions on PROJ.** Components `web`, `api`, `infra`
(`POST /rest/api/3/component`). Versions (`POST /rest/api/3/version`,
`projectId`): `1.0` released, `1.1` unreleased with dates, `2.0` unreleased with
no dates, `0.9` archived.

**B-04 Sprints on PROJ's board.** Create `LT Sprint 1`, `LT Sprint 2` and
`LT Sprint 3` (`POST /rest/agile/1.0/sprint`, `originBoardId`). Sprint 1 gets
dates and is started, and is closed in C-01 after issues have passed through
it. Sprint 2 is started after that. Sprint 3 stays future. Record `SPRINT1..3`.

Then a **second Scrum board** on PROJ, for the sprint-start tests (I-04): Sprint
2 stays active on the first board for the whole campaign, and a board runs one
sprint at a time. Save a filter `project = PROJ AND labels = lt-b2`
(`POST /rest/api/3/filter`), then
`POST /rest/agile/1.0/board` `{"name":"LT board 2","type":"scrum","filterId":…}`.
Record `P_BOARD2`. With two boards, PROJ is also the case `sprints` has to walk
(SPEC-0001-commands.md §sprints).

**B-05 Link types.** `GET /rest/api/3/issueLinkType | save linkTypes`. Expect
`Blocks`, `Cloners`, `Duplicate`, `Relates`. Record their inward and outward
spellings: the link tests use them.

**B-06 Board columns.** `GET /rest/agile/1.0/board/{id}/configuration` for
`P_BOARD` and `K_BOARD` → `api/board-*-config.json`. Record the column names and
their status ids; G-12 drags cards between them.

**B-07 Restricted issue (H9 only).** With an issue-security scheme, create
`$P` issue `LT restricted` at a level the bot is not in. Record `C_RESTRICTED`.
Without H9, mark `B-07 BLOCKED`; the permission tests use substitutes.

**B-08 Provisioning notes.** Append the provisioning outcome to
`report.md`: what was created, what the API refused, and which H-steps are
done.

## Phase C — Seed corpus

Persistent, read-only for every later test, labelled `jired-corpus`. Create it
once with the bot (unless a row says peer), through the API, and record each key
in `sandbox.env`. A later campaign reuses it.

| Var | Project / type | Content |
|---|---|---|
| `C_EPIC` | P / Epic | Summary `LT epic` |
| `C_FULL` | P / Story | Every field set: priority High, labels `[auth, backend]`, components `[web, api]`, fix `1.1`, affects `1.0`, story points 5, every `CF_*` set, assignee **peer**, parent `C_EPIC`, a description with headings, lists, a code block and a table, 3 comments (one by peer, one with a mention of peer), 3 worklogs (one by peer), 2 issue links, 1 remote link, a small attachment |
| `C_EMPTY` | P / Task | Summary only: no description, no assignee, no labels |
| `C_BUG` | P / Bug | Status moved to *In Progress* |
| `C_DONE` | P / Task | Transitioned to *Done* (resolution set) |
| `C_SUB1`, `C_SUB2` | P / Sub-task | Under `C_FULL`. `C_SUB2` is *Done* |
| `C_PARENT2` | P / Story | No children: the re-parent target |
| `C_C120` | P / Task | 120 comments (40 by peer), for comment paging |
| `C_W120` | P / Task | 120 worklogs, for worklog paging |
| `C_ATT` | P / Task | Attachments: `small.png` (~10 KiB, real PNG), `big.bin` (~1 MiB random), `Отчёт 2026 (final).txt` (Unicode name with spaces), `zero.txt` (0 bytes) |
| `C_PEER` | P / Task | Created **by peer**, assigned to peer, reporter peer **[peer]** |
| `C_NAMES` | P / Task | Summary `Ünïcødé / slash: colon* "quotes" <angle> \| pipe?` plus 40 more characters, then a 250-character summary on a sibling (`C_LONG`) |
| `C_RTL` | P / Task | Summary and description in Cyrillic, CJK and Arabic, and emoji ZWJ sequences (👩‍💻, 🏳️‍🌈) |
| `O_EPIC`, `O_STORY`, `O_TASK` | K / Epic, Story, Task | `O_STORY`'s parent is `O_EPIC`. Each is in a different board column |
| `L_*` | L | Created in Phase O (1,000 issues) |

**C-01 Sprint history.** Move `C_FULL`, `C_BUG` and `C_EMPTY` into Sprint 1
(`POST /rest/agile/1.0/sprint/{id}/issue`). Close Sprint 1 with
`{"state":"closed"}` (unfinished issues stay with it), start Sprint 2, then
move `C_FULL` and `C_BUG` into Sprint 2. `C_FULL`'s Sprint field now holds two
sprints, one closed and one active. That is the case `sprint:`'s list form
exists for. Put `C_DONE` in Sprint 3 (future).

**C-02 Comments and worklogs in bulk.** Loop `POST …/comment` with
`adf_text "comment $i"` for `C_C120`, alternating bot and peer. Loop
`POST …/worklog` `{"timeSpent":"15m","started":"<ISO, .000+0000>","comment":<adf>}`
for `C_W120`, the `started` values spread over the last 30 days. Keep to
about 5 requests a second, so the seed does not throttle the site before the
tests begin.

**C-03 ADF corpus (H4).** One issue per family in K-00, summary `ADF: <family>`,
label `jired-corpus` and `adf`. With H4 done they were authored in the editor;
record their keys as `ADF_HEADINGS`, `ADF_LISTS` and so on. Without H4, create
them through the API with ADF written to the
[ADF structure reference](https://developer.atlassian.com/cloud/jira/platform/apis/document/structure/),
and set `ADF_SOURCE=api`.

**C-04 Snapshot the corpus.** `iget <key> '*all' 'names,changelog,renderedFields'`
for each corpus issue, into `api/corpus/<key>.json`. Every E-test compares
against these files.

---

## Phase D — Auth, init, identity

Feeds M7.1 and M7.9. Every `init` is non-interactive (`--no-input --json`) and
gets its token only through a temporary `JIRED_TOKEN=…` on the one call.

| Id | Do | Expect (source) | Verify |
|---|---|---|---|
| D-01 | `JIRED_TOKEN="$JIRED_CLOUD_TOKEN" jr D-01 init --dir "$(ws main)" --url "$BASE" --email "$JIRED_CLOUD_EMAIL" --project "$P" --no-input --json` | Exit 0; `jired/init/1`; account deployment `cloud`, auth `api-token`; `.jired/`, `config.toml` with every setting documented, a `.gitignore` entry, `CLAUDE.md`, `AGENTS.md`, `.claude/settings.json`, `.codex/rules/default.rules`; `state.clean: true` (SPEC-0001-commands.md §init) | `validate D-01 init`. Issue file count = `search_keys "project = $P"` count (beyond 100, use the approximate count). `.jired/session.db` mode 600 |
| D-02 | `jr D-02 whoami --json --dir …`, then `whoami --refresh --json` | Account id = `BOT_ID`; display name right; the email shown or absent consistently with `myself`. **OBS:** paste the scrubbed shape of `myself` (keys and types) into `report.md`: M7.1 asks for it | `validate D-02 whoami` |
| D-03 | `init` into a fresh dir with `JIRED_TOKEN=wrong` | Exit 3; stderr holds one `jired/error/1` document with `kind` auth; **the directory does not exist afterwards** (SPEC-0001-commands.md §init, "removes what it made") | `test ! -e` on the dir |
| D-04 | Correct token, wrong email | Exit 3, same shape | |
| D-05 | No token at all, `--no-input` | Exit 7 naming `auth.token` | |
| D-06 | URL variants, one fresh dir each: trailing `/`; `$BASE/jira/software/projects/$P/boards/1`; `$BASE/browse/$P-1`; upper-case host; `http://` scheme | **OBS + expectation:** M7.9 says a path is cut to the site. Record what `server.url` ends up as, and whether `http://` is upgraded, refused or followed. Each one that works must give a workspace whose `whoami` succeeds | `jired config get server.url` |
| D-07 | `--deployment datacenter` on the Cloud URL | **OBS:** does `serverInfo.deploymentType` correct it to Cloud, as the spec says it corrects the guess? Is the credential still email + token? Record the exit code and the stored `server.deployment` | |
| D-08 | `init` with no `--project` under `--no-input` | **OBS:** exit 7 naming `workspace.project`, or a workspace over every project? The interactive picker takes an empty answer as "every project"; record which applies non-interactively | |
| D-09 | `init --dir "$(ws ops)" --project "$K" --no-input --json`, run **without** `--url`/`--email` (beside `ws/main`) | `server.url`, `auth.kind` and `auth.email` taken from the sibling workspace (SPEC-0001-commands.md §init). The token is still needed with `local_db`, so this exits 7 naming the token; repeat with `JIRED_TOKEN` set and expect 0. Record both | |
| D-10 | `unset JIRED_CREDS_STORAGE` for this test (the environment above would override the setting), `jired config set creds.storage user_config --global`, then `init` two fresh dirs, giving the token only to the first | The second reuses the stored credential without a token (SPEC-0001-commands.md §init). Then `jired config unset creds.storage --global` | `ls -l ~/.config/jired/credentials.toml` mode 600. Checked again in N-03 |
| D-11 | `init --force` on `ws/main` with the token | Exit 0, re-authenticated, issue files untouched | `manifest` before and after are equal |
| D-12 | `init --no-pull` → `pull` | No issue files after init; the pull brings them | |
| D-13 | `init --no-agents` | No `CLAUDE.md`, `AGENTS.md` or permission files | |
| D-14 | **H5:** `init` with the **scoped** token on the site URL | **OBS (M7.9):** record the HTTP status and message Cloud sends to `<site>.atlassian.net` with a scoped token, plus jired's exit code and hint. Expected today: exit 3, since the gateway (`api.atlassian.com/ex/jira/{cloudId}`) is not supported. Also record `GET $BASE/_edge/tenant_info` (unauthenticated) → `cloudId`, for the decision M7.9 has to make. A misleading hint is a finding | |
| D-15 | Custom domain | `SKIP` unless the site has one (it needs a paid plan and DNS). M7.9 covers it with a loopback test | |
| D-16 | `jr D-16 doctor --json --dir "$(ws main)"` | Exit 0; every check `ok`. `doctor` checks the workspace, not connectivity — a dead proxy is not caught here (open F-035) | `validate D-16 doctor` |
| D-17 | `jr D-17 --insecure status --dir "$(ws main)"` | A warning on stderr on every run (README §TLS); the command works | |

## Phase E — Read path

Workspace `ws/main` (PROJ) and `ws/ops` (OPS), pulled in Phase D. The question
throughout: is what jired wrote what the server holds? Compare with
`api/corpus/*.json`. Feeds M7.5.

| Id | Do | Expect (source) |
|---|---|---|
| E-01 | Inventory `ws/main`: issue files, `by-parent/`, `sprints/`, `boards/<board>/<column>/` | One file per issue, named `PROJ-0001. Summary.md` with the number zero-padded to four digits (SPEC-0002-markdown-format.md §File naming). `sprints/` holds the active and future sprints, not the closed one (README §Grouping folders). Board columns as B-06 recorded, each issue in its status's column. Sub-tasks under `by-parent/<parent>/` |
| E-02 | For `C_FULL`, compare every frontmatter field with the server: `type`, `status`, `priority`, `summary`, `labels`, `components`, `assignee`/`reporter` as `@[Name](accountId)`, `created`/`updated` in UTC `Z`, `sprint: [LT Sprint 1, LT Sprint 2]` oldest first, `parent: C_EPIC`, `epic`, `fix_versions`, `affects_versions`, `links` with the right direction words, `url` = `$BASE/browse/KEY`, `story_points: 5` (architecture.md §Frontmatter). Cloud names its story-point field differently by project style and site age (*Story Points*, *Story point estimate*): record which one PROJ's screens carry, and which one jired reads | Each matches. `custom:` holds every `CF_*` in its editable form: select as `Platform`, multi as a YAML list, user as a mention, cascade raw, date as a date, datetime UTC, paragraph as whatever `custom.rs` does with ADF (SPEC-0001-commands.md §pull, custom fields). Write one row per field into `report.md`: field, server value, file value, verdict |
| E-03 | `jired.lossy`, `## Description`, `## Children` (`C_FULL` lists `C_SUB1` unticked and `C_SUB2` ticked), `## Comments` (`### [c-ID] Author — timestamp`), `## Worklogs` (`### [w-ID] 15m — Author — timestamp`), `## Attachments` lines (SPEC-0002-markdown-format.md) | As specified, sections in the fixed order |
| E-04 | `mark_time; jr E-04 pull --json` with nothing changed on the server | Exit 0; **`touched ws/main` prints nothing**: M1's "second pull touches zero files", never met against real data. `state.clean: true` |
| E-05 | `jr E-05 status --json`; `diff --exit-code`; `diff --stat` | Clean; `diff --exit-code` exit 0 |
| E-06 | `show C_FULL --json`, `show C_FULL --raw --json`, `show C_FULL --section description,comments`, `show C_FULL --path`, `show c_full-in-lower-case` | `--raw` equals the server's `fields` (compare `jq -S` of the two, minus volatile keys); `--path` relative and zero-padded; a lower-case key works |
| E-07 | `fields --json`, `fields --custom --json`, `fields "LT Select"` | Every field in `api/fields.json` present with the right name and `custom` flag |
| E-08 | `users --json` | The bot and the peer, each `account_id` right; a hidden-email peer still has a name and a mention |
| E-09 | `list` with each filter: `--status "In Progress"`, `--category done`, `--sprint "LT Sprint 2"`, `--assignee <peer name part>`, `--issue-type Sub-task`, `--label auth`, `--summary-contains LT`, `--columns key,type,status,assignee,sprint,parent,epic,fix_versions`, `--keys` | Each set equals the server's JQL equivalent (`search_keys`), within the workspace's project |
| E-10 | `search "project = $P ORDER BY key" --json`, plus `--columns …`, `--keys`, `--count` | Rows carry `type parent epic sprint fix_versions labels priority components created updated`, and `assignee_id` in the JSON (SPEC-0001-commands.md §search). `--count` gives `jired/search-count/1`. Compare with `search_keys`. `validate` both |
| E-11 | `log --json`, `log C_FULL --json`, `log --field Sprint --json`, `log --field status --reverse`, `log --limit 2w`, `log C_FULL --refresh` | Entries match `GET /rest/api/3/issue/{k}/changelog` plus comments and worklogs. A second `log` sends no requests (`-v` shows no `/changelog` line) |
| E-12 | `report issues --by sprint,type --json`, and the same `--jql "project = $P"` | The workspace and server answers agree for issues in the workspace |
| E-13 | `report time --days 30 --json --show-issues` | Totals per person equal the sum of `timeSpentSeconds` from the server's worklogs in the window; bot and peer grouped by account id |
| E-14 | `projects --json`, `boards --json`, `boards --for-project $P --json`, `sprints --board <name> --json`, `sprints --board $P_BOARD --all --json`, `sprints --json` with no board, `releases --json`, `releases --all --json`, `filters --json` | Each matches the server. Boards: `project_key` filled for every board (SPEC-0001-commands.md §boards). PROJ has two boards with different sprints, so a bare `sprints` ends its walk with an error listing both boards (SPEC-0001-commands.md §sprints): the expected answer, not a failure. `releases` hides `1.0` and `0.9` without `--all`. `validate` each |
| E-15 | **[peer] H2:** `C_PEER`'s assignee, reporter, comment headings, mentions | `@[Peer Name](accountId)` everywhere; no empty `<>` and no `null` in place of an email (M7.9) |
| E-16 | Timestamps: compare `created`, `updated` and comment times with the server's `+0000` strings | Same instant, written with `Z` (M7.5) |
| E-17 | `ws/ops` (team-managed): `O_STORY`'s `parent`/`epic`, board columns, `sprints/` absent or empty | `parent: O_EPIC` (Cloud reads the epic from `parent` on both project styles, architecture.md). The story points field id differs from PROJ's: record which one jired reads. Board columns from `K_BOARD` |
| E-18 | `C_NAMES`, `C_LONG`, `C_RTL` file names | Forbidden characters stripped, whitespace collapsed, capped at 120 characters with `…` (SPEC-0002-markdown-format.md §File naming). Non-Latin kept |
| E-19 | `C_EMPTY` | No `## Description` body, no `assignee`, renders and re-pulls cleanly |
| E-20 | `C_C120`, `C_W120` | All 120 comments and all 120 worklogs in the file (`complete_comments`, `complete_worklogs`). Count the headings |

## Phase F — Incremental fetch and the timezone question

M7.3, now a regression check. Jira reads a JQL date in the **searching user's
profile timezone**; up to 0.42.3 `fetch` wrote its watermark from the UTC
instant, and the 2026-12-01 run confirmed that west of UTC an update inside
the offset window was never fetched (F-010). Since 0.42.4 the watermark is
written in the zone Jira renders timestamps in. F-01 and F-02 still record the
server's half; F-03 and F-04 check the fix.

| Id | Do | Expect |
|---|---|---|
| F-01 | `api GET /rest/api/3/myself \| jq -r .timeZone` | Record it. If it is UTC or east of UTC, F-02 can show only the harmless direction. Ask for H3 (`America/Los_Angeles`) and repeat F-01 when it is done |
| F-02 | JQL probe. Create `X=$(mkissue $P Task "tz probe")`, read its `updated` (instant U). Format `T = U − 30 min` **in UTC** as `YYYY-MM-DD HH:MM` and run `search_keys "key = $X AND updated >= \"T\""`. Then format the same instant in the profile timezone and run it again | **OBS, decisive.** Profile at UTC−8: the UTC literal misses X (Jira read it as 8 hours later) and the local literal finds it. That confirms the bug exists on the server side. Profile at UTC or east: both find X. Record the four results (tz × literal) in `report.md` |
| F-03 | **H3, profile at UTC−8.** End to end in `ws/main`. First create a run issue `Y=$(mkissue $P Task "tz target")` and `pull` it. Then `jr F-03a fetch --json` (sets the watermark), and edit Y through the API: `PUT …/issue/$Y` `{"fields":{"summary":"tz edited"}}`. Wait 6 minutes, more than the 5-minute skew buffer. Then `jr F-03b fetch --json` and `jr F-03c pull --json` | Y arrives: `changed` is 1 and the file has the new summary. If it does not, the 0.42.4 fix has regressed — **S1: an update silently never arrives**; `fetch --full` is the recovery. Capture `-v` for F-03b to show the JQL actually sent |
| F-04 | **H3, profile at UTC+3.** Repeat F-03 | Y arrives (over-fetch direction, harmless). Record how many unchanged issues came back with it |
| F-05 | **H3:** set the profile timezone back to what F-01 found | `myself.timeZone` is back |
| F-06 | Scope rules, any timezone: `fetch $Y` after an oob edit older than the watermark; `fetch --jql "key = $Y"`; `fetch --updated-since <ts>` | A named fetch reads the issue whatever its `updated`, and none of these moves `last_fetch` (SPEC-0001-commands.md §fetch). Check with `sqlite3 .jired/state.db "select * from workspace"` before and after |
| F-07 | Make a run story `PX=$(mkissue $P Story "lt parent")` and pull it. Create a sub-task under PX through the API, then `fetch` and `status` | `PX` is reported *behind* although its own `updated` did not move, and the next `pull` adds the child to `## Children` (SPEC-0001-commands.md §fetch, sub-task list) |

---

## Phase G — Every write, one at a time

Workspace `ws/main` unless stated. Pattern for each test:

1. Create fresh targets with `mkissue`, `wait_jql`, then `jr <id>-pull pull <keys>`.
2. Make the change the test names (by editing the file, or with the staging command).
3. `jr <id>-dry push <keys> --dry-run --json` (plan saved, nothing sent: `-v`
   shows only GETs). Then `jr <id> push <keys> -y --json --verify`.
4. **Verify independently** with `iget`, saved under `api/<id>-after.json`, and
   compare with the field the test names. Then `status --json` must be clean.

"Edit the file" means a scripted edit of the frontmatter or a section: `sed`,
or a small Python script run with `python3 -I` for YAML lists. Afterwards
`jired status` must show the issue dirty before the push, which proves the edit
parsed.

| Id | Change | Expect (source) | Independent check |
|---|---|---|---|
| G-01 | `summary:` edited | The file is renamed to the new summary after the confirmed push, the old name is gone (ADR-0007) | `.fields.summary` |
| G-02 | Summary to `C_NAMES`'s nasty string, then to 300 characters | Sanitised filename. Jira's 255-character limit: record the error and exit code for 300; the file is not renamed, and base does not advance | |
| G-03 | `label add x`, `label remove auth`, `label set a,b`, each `--push`; `label add "two words"` | Each applied; the space form exits 2 (SPEC-0001-commands.md §label). An issue already holding the label is reported and not staged | `.fields.labels` as a set |
| G-04 | `set --field priority --value Low --push`; then the value `Nonexistent` | Low applied. **OBS:** for the unknown name, record whether it fails at plan time or as a server 400 | `.fields.priority.name` |
| G-05 | `components: [web]` → `[api, infra]` → `[]`; then an unknown component | Applied and cleared. **OBS:** how the unknown one fails | `.fields.components[].name` |
| G-06 | `fix_versions` add `1.1`; add `9.9` (unknown); `affects_versions` add `1.0` | `9.9` exits 2 at plan time, its hint listing versions and `jired release create` (SPEC-0001-commands.md §push, versions) | `.fields.fixVersions[].name` |
| G-07 | `set --field story_points --value 8 --push`; then `--value ""` | Set, then cleared (sent as `null`) | Story Points field id from B-02 |
| G-08 | **Each `CF_*`**, two ways: edit `custom:` in the file, and `set --field customfield_… --value …`. Then clear each by deleting the entry. Values: select `Engineering`; multi `[red, blue]`; checkboxes `[a, c]`; radio `no`; cascade (the raw shape the pull wrote, with child `Paris`); number `3.5`; date `2026-12-24`; datetime `2026-12-24T10:00:00Z`; user peer mention; users bot and peer; labels `[x, y]`; URL; text; paragraph (raw ADF as pulled) | Each applied with the Jira wrapper rebuilt from the server's last shape (SPEC-0001-commands.md §pull, custom fields); clearing sends `null`; `--verify` reports `[]` | Compare each field's raw value with what was intended, e.g. `{"value":"Engineering"}`, `[{"value":"red"},{"value":"blue"}]`, `{"accountId":PEER_ID}`. One row per type in `report.md` |
| G-09 | Description: edit one paragraph; add a description to an issue that had none; clear a description entirely | ADF updated; clearing gives `null` or an empty doc (record which) | `.fields.description` |
| G-10 | `assign --me --push`; `assign --user <first 3 letters of peer's name> --push` **[peer]**; `assign --none --push`; `assign --user zzzz`; a query matching two people | Applied through `PUT /issue/{k}/assignee` (check `-v`: no `assignee` inside a fields `PUT`). An ambiguous query exits 2 listing the candidates (SPEC-0001-commands.md §assign) | `.fields.assignee.accountId` |
| G-11a | `status: In Progress` in the file → push | A staged transition is applied | `.fields.status.name` |
| G-11b | `transition KEY --list --json`; `transition K1 K2 --to Done --push` where K2 cannot reach Done | `--list` matches `GET …/transitions`. K1 moves; K2 is a warning, not a failure of the whole command (SPEC-0001-commands.md §transition) | |
| G-11c | **H7:** `transition KEY --to Done` with no fields; then `--field resolution=Done --field comment="closing"` | Without fields: exit 2 with a machine-readable list of what is required. With fields: applied, resolution set, and the comment posted | `.fields.resolution.name`, comments |
| G-12 | Board move: in `ws/main/boards/<board>/`, `mv` an issue's link from the *To Do* column to *In Progress*; `status --json`; `diff --json`; push | `staged_transitions` lists it; `diff` shows a `status` row with `origin: board-move`; push applies it; `groups` reported (README §Grouping folders, ADR-0004). Then move a link to the column it is already in: nothing staged | `.fields.status.name` |
| G-13 | `type: Bug` on a Task; `type: Sub-task` on a Task | **OBS:** Task→Bug applied or refused (record the server's words); the Sub-task conversion is refused somehow, with nothing half-applied | `.fields.issuetype.name` |
| G-14 | `parent:` set to the epic on a PROJ story; the same in `ws/ops`; parent cleared; then `epic:` edited instead | Parent applied and cleared on both project styles. An `epic:` edit is warned about, not sent (SPEC-0001-commands.md §push, "epic remains the one editable field with no call behind it"). **Finding** if that warning is confusing on Cloud, where epic *is* parent | `.fields.parent.key` |
| G-15 | **Sub-task re-parent** (M7.7's unverified path): `parent SUB --to OTHER --push`, where SUB is a run sub-task and OTHER a run story | Cloud sends the `parent` field update (SPEC-0001-commands.md §push). It must re-read as moved. Both parents' files are rewritten (`## Children` updated) before push returns. If Cloud ignores it, push should fail with exit 10, **not** report success: the verification on re-read is the whole point | `.fields.parent.key` of SUB; `.fields.subtasks` of both parents |
| G-16 | `sprint add K --sprint "LT Sprint 2" --push`; `--sprint "LT Sprint 3"`; `sprint remove K --push`; `sprint add SUB …`; `--sprint "No Such"`; `--sprint <bare id>` | Board calls `POST /rest/agile/1.0/sprint/{id}/issue` and `/backlog/issue` (check `-v`). A sub-task exits 2 naming the parent; an unknown sprint exits 2 listing the open ones (SPEC-0001-commands.md §sprint add) | `GET /rest/agile/1.0/issue/{k}?fields=sprint` and the Sprint field |
| G-17 | `link A blocks B --push`; `link A is blocked by C --push`; `link A relates to B`; `unlink A blocks B --push`; `link A frobs B`; `link A blocks A` | Direction correct: `A blocks B` → `GET /issueLink` shows A as outward and B as inward per the type's descriptions. The other end's file takes in the inverse line without a pull. Unknown direction and self-link exit 2 (SPEC-0001-commands.md §link, §push links) | `.fields.issuelinks` of both ends |
| G-18 | `link A --web https://example.org/x --title "X page" --push`; the same URL with a new title; `unlink A --web https://example.org/x --push` | Created, title replaced (delete and create), removed | `GET …/remotelink` |
| G-19 | `comment K -m "Plain **bold** and @[Peer](PEER_ID)" --push` **[peer]**; then edit that comment's body in the file and push; then delete its section and push without, then with, `--allow-comment-delete`; `echo body \| comment K` (stdin) | Created with a `mention` node whose `attrs.id` = `PEER_ID`; the heading becomes `### [c-ID]`; the edit updates it; deletion is refused without the flag (warned, and restored on pull) and done with it (SPEC-0002-markdown-format.md §Comments) | `GET …/comment`, ADF body |
| G-20 | `logwork K "2h 30m" -m note --push`; `logwork K 1d --started "2026-11-30T09:00:00+03:00" --push`; `logwork K 45m --started "2026-11-30 09:00" --push`; `logwork K 90` | Created; `timeSpent` sent as written; `started` is the named instant, and the zone-less one is read in the machine's zone; the bare number is refused (SPEC-0001-commands.md §logwork). Edit a heading's duration → updated. Delete → needs `--allow-worklog-delete` | `GET …/worklog`: `timeSpent`, `started` as an instant |
| G-21 | Remove the bot as watcher (the bot can remove itself; no peer needed) of three run issues (`DELETE …/watchers?accountId=BOT_ID`), then `watch --all --json` | The three are watched again; issues already watched are not sent (`-v`) (SPEC-0001-commands.md §watch) | `GET …/watchers` |
| G-22 | `jired config set children.done_transition Done`; tick a sub-task's box in a parent's `## Children`; push. Add a new unprefixed line `- [ ] brand new child` | The sub-task is transitioned to Done. **OBS:** whether the new line creates a sub-task, as SPEC-0002-markdown-format.md's table says, or is refused or ignored | Sub-task status; parent's `subtasks` |
| G-23 | **H6:** edit `## Checklist` on an issue with a Smart Checklist; push | Sent as a field update on Cloud (SPEC-0001-commands.md §push checklist); re-reads as sent. Also a checklist item starting with `[03.11]` → sent escaped | The checklist text field |
| G-24 | `config add ignored_custom_fields "LT Text"`; push an issue whose file still had it; `config remove …` | Removed from every file (`rewritten`); push skips and reports the field; removal restores it from the snapshot (SPEC-0001-commands.md §pull, ignored fields) | Server value unchanged throughout |
| G-25 | `set --field priority --value High --push` across 6 issues at once | One push, six applied, `summary.failed: 0` | |
| G-26 | `push --dry-run --show-body` on a description and a comment change | The ADF to be sent is printed; `-v` shows no request except GETs | |
| G-27 | Each staging command with `--dry-run` and no `--push` (`label`, `link`, `comment`, `logwork`, `transition`, `attach`, `set`, `sprint add`) | Every file exactly as before afterwards: `manifest` equal (SPEC-0001-commands.md §sprint add, last paragraph) | |

For every G-test: run `validate <id> push` on the push output, and record
whether `--verify` agreed with the independent check. A `--verify: []` next to
a server that does not hold the value is an S1 finding.

## Phase H — Creating issues

| Id | Do | Expect (source) | Independent check |
|---|---|---|---|
| H-01 | `create --type Task --summary "lt create plain" --push --verify --json` | `NEW-xxxxxx` staged, then created; the file renamed to the real key; JSON maps NEW → real; `verify: []` (SPEC-0001-commands.md §create) | `iget` |
| H-02 | `create --type Story -s "lt full" --labels a,b --priority High --component web --component api --assignee $PEER_ID --sprint "LT Sprint 2" --set story_points=3 --set customfield_<CF_SELECT>=Platform --epic C_EPIC --push --verify` | Every field set. Sprint as a follow-up after the create. **OBS:** what `--epic` does on Cloud (`parent`?) | All fields |
| H-03 | `create --type Sub-task --parent <run story> -s "lt sub" --push` | Created under the parent; the parent's file gains it under `## Children` | `.fields.parent.key` |
| H-04 | `create --project $K --type Task -s "lt ops" --push` in `ws/ops` | Created in the team-managed project with its own types | |
| H-05 | `create … ` without `--push`, then `push`; `create … --push --dry-run` | Staged path works; the dry run leaves **no** `NEW-*` file and creates nothing (`staged: false`) | `search_keys "summary ~ \"…\""` is empty |
| H-06 | A NEW file whose frontmatter has `status: In Progress`, a sprint, `links: - blocks: <key>` and, with H6, a checklist | Follow-ups planned in the dry run and sent in ADR-0023 order after the create: sprint, then status, then links and checklist (`-v` order) | All applied |
| H-07 | A follow-up that fails: `links: - blocks: $P-999999` | `ok: false` with `new_key` set and the error kind; the file renamed to the real key with the link line kept; `pending_ops` carries it; `push --resume` re-plans it (SPEC-0001-commands.md §push, follow-ups) | The issue exists once |
| H-08 | `create --template <name>` from `.jired/templates/`; `create --like C_FULL -s "lt like"` | Template, then flags, then `--set`, in that precedence | |
| H-09 | Create with a description using every construct SPEC-0002-markdown-format.md lists as bidirectional (paragraphs, h1–h6, bold, italic, strike, code, links, nested lists, a task list, a fenced code block with a language, a blockquote, a GFM table, a rule, a mention, a bare issue key) | Pushed as ADF; then `pull` it back: **the file is byte-identical** to what was pushed, except `jired:` and identity fields (the idempotence guard), and `push --dry-run` plans nothing | ADF node types present, saved |
| H-10 | Create an Epic and a Bug | Created with the right types | |

## Phase I — Sprints, versions, filters, watchers

These write directly; there is no push. Each has a `-n` dry run first: the dry
run prints the call, and the server is unchanged.

| Id | Do | Expect (source) | Independent check |
|---|---|---|---|
| I-01 | `sprint create "LT run $LT_RUN" --board $P_BOARD --start "2026-12-01 09:00" --end "2026-12-14 18:00" --goal g -n`, then without `-n` | Created `future`; dates sent as UTC from local time (SPEC-0001-commands.md §sprint create) | `GET /rest/agile/1.0/sprint/{id}` |
| I-02 | `sprint create X --end …` alone; end before start | Both refused, exit 2 | |
| I-03 | `sprint create Y --issues K1,K2 --push` | Created, and K1, K2 moved into it | Agile issue sprint |
| I-04 | On `P_BOARD2`: `sprint create A --board $P_BOARD2`, then `sprint start A` (no dates); then `sprint start A --start … --end …`; then create B and `sprint start B --start … --end …` | Without dates: exit 2 naming the missing half. With dates: started in the one call. B while A is active: exit 2 naming A (SPEC-0001-commands.md §sprint start). Close A afterwards (`sprint close A`) | Sprint state |
| I-05 | `sprint edit S --goal new`, `--goal ''`, `--name renamed`, no flags | Merged edits; `''` clears; the rename hints at `pull`; no flags exits 7 (SPEC-0001-commands.md §sprint edit) | |
| I-06 | Close the run sprint holding K1 (not done) and K2 (done): `sprint close S --move-incomplete-to "LT Sprint 3" --json` | Lists K1 as not done, moves it first, then closes. A `future` or closed target exits 2 (SPEC-0001-commands.md §sprint close) | K1 in Sprint 3; S closed |
| I-07 | `release create "lt-$LT_RUN" --start 2026-12-01 --release-date 2026-12-31 --description d --issues K1 --push`; then the same name again; a release date before the start | Created by `projectId`; K1's `fix_versions` appended and pushed; a duplicate and backwards dates exit 2 (SPEC-0001-commands.md §release create) | `GET /rest/api/3/version/{id}`; K1 fixVersions |
| I-08 | `release edit … --name lt2-$LT_RUN`, `--description ''`, no flags; `release archive`; archive again | Merged; the rename hints at `fetch --full`; no flags exits 7; the second archive says so | |
| I-09 | `release ship <v> --move-unfixed-to <other unreleased> --json` with one done and one not-done issue in it | The not-done one moved first, then released; the date defaults correctly (SPEC-0001-commands.md §release ship) | |
| I-10 | `filter create "lt-$LT_RUN" --jql "project = $P AND labels = jired-live" --description d --share project:$P --share authenticated`; and **[peer]** `--share user:<peer>` | The JQL is checked first; `matches` reported; starred with `PUT …/favourite` after the create (Cloud), each share a `POST …/permission` (SPEC-0001-commands.md §filter create) | `GET /rest/api/3/filter/{id}?expand=sharePermissions` |
| I-11 | `filter create bad --jql "project = $P AND nonsense ~"` | Exit 2 with the server's message, before anything is written, in a dry run too | No filter exists |
| I-12 | `filter edit … --name …`, `--jql …`, `--no-favourite`, `--favourite` alone (no filter `PUT`), no flags | As specified; no flags exits 7 | |
| I-13 | `filter share … --remove authenticated`, `--add global` | Removed; adding global warns that Jira drops other shares | |
| I-14 | `filter show`, `filter run --json`, a bare-number name, `id:NNN`, a name matched only partially | `run` emits `jired/search/1`; names match whole and ignore case, though Cloud's `filterName` matches a part (SPEC-0001-commands.md §filter show) | |
| I-15 | **[peer]** The peer creates a filter with the same name as one of the bot's. `filter show <name>`; `filter delete <peer's id>` | The ambiguous name exits 2 with `details.ids`; deleting the peer's filter exits 3 before sending | Peer's filter intact |
| I-16 | `filter delete …` non-interactive without `--yes`, then with `-y` | Exit 7, then deleted | 404 afterwards |
| I-17 | `fetch-spec -o $LT_ROOT/spec` | Exit 10, with a hint naming Atlassian's published OpenAPI URL (SPEC-0001-commands.md §fetch-spec); nothing sent to `developer.atlassian.com` | |
| I-18 | `open C_FULL --print`; `open C_FULL --json` | `$BASE/browse/KEY` | |
| I-19 | `doctor --regroup --json` after G-12 | Every card back in its status's column | |

## Phase J — Concurrency, conflicts, recovery

Feeds M7.7's concurrency bullets. "oob" means an edit made with the API, as
**peer** where marked (realistic) or as bot otherwise (enough to move `updated`).

| Id | Do | Expect (source) |
|---|---|---|
| J-01 | Three run issues A, B, C pulled. oob: change B's summary. Locally: add a label to all three. `push A B C --json` | A and C applied; B fails as stale (exit 5, "pull first"); base advances for A and C only (sync-algorithm.md §Push) |
| J-02 | `push --refresh-stale` on J-01's state | B re-fetched and merged (different field), then pushed. Label on the server, oob summary kept |
| J-03 | oob: priority → Low; locally: priority → Highest; `push` | Stale, exit 5. `--refresh-stale` keeps it refused and names it in warnings. `pull` → exit 5, **nothing written** (`manifest` unchanged), conflict listed. `pull --strategy merge` → exit 5 with `field: {ours, theirs} # jired-conflict` in the file; `resolve --list --json`; `resolve --ours`; push → Highest on the server |
| J-04 | Description: oob edits paragraph 1, local edits paragraph 3 → `pull` | Merged cleanly (non-overlapping hunks). Then overlapping edits → conflict markers under `--strategy merge`; `resolve --done` refuses while markers remain (exit 5) and accepts once they are fixed |
| J-05 | `pull --strategy theirs` and `--force` with local edits, non-interactive with and without `-y` | Lists what would be lost; proceeds only with `-y`/non-interactive as specified (SPEC-0001-commands.md §pull) |
| J-06 | oob: delete issue D after `fetch`; local edit to D; push | Record the error kind and exit code (M7.7: "the error the spec names"). Then `pull`: D reported deleted. `clean --dry-run` must not offer D's file for removal, since it holds an edit, unless `--force` is given (SPEC-0001-commands.md §clean) |
| J-07 | Partial failure: push A, D (deleted oob), C | A and C applied, D failed; exit code = D's kind; the journal holds D; the next `push` reports or retries D, never A and C again (sync-algorithm.md). With H9, use `C_RESTRICTED`-style permission refusal as well |
| J-08 | **Kill mid-push, labels.** 60 issues in `ws/load` (needs Phase O seeding, or 60 run issues in `ws/main`): `label add lt-kill-$LT_RUN …`, `push -y &`, poll `sqlite3 .jired/state.db "select count(*) from pending_op where status='done'"` until it is ≥ 10, `kill -9`. Then `status --json` (journal listed), `push --resume -y`, then a plain `push -y` for the issues the killed run never reached (`--resume` replays only the journal) | Every issue ends with the label exactly once, and nothing errors. `pending_op` is empty afterwards (sync-algorithm.md, crash recovery) |
| J-09a | **Kill mid-push, comments.** Stage `comment -m "kill-$LT_RUN-$k"` on 20 issues, push, kill after about 5 are done, resume | **Each issue has exactly one such comment** (no duplicate from the retry). Headings rewritten to `[c-ID]` |
| J-09b | **H8:** a long push running with a second bot token; the human revokes that token mid-push | The rest fail with exit 3; the journal intact; after `init --force` with a good token, `push --resume` replays the journal and a plain `push` sends the rest |
| J-10 | **Kill mid-create.** Stage 10 `create`s, push, kill after the first create row is `done` (or `pending`), resume | Exactly 10 issues with those summaries (`search_keys`); a `pending` create row is resolved by the summary search, not by creating again (SPEC-0001-commands.md §push, pending create) |
| J-11 | Lock: start `pull --full` in `ws/load` in the background, then immediately `pull` again | The second exits 8, naming the pid and start time |
| J-12 | oob summary change → `pull` | The file renamed; a local body edit in the same file survives (rename detection by key prefix) |
| J-13 | **[peer]** The peer adds a comment oob while the bot stages a new comment on the same issue; pull, then push | Both comments end up on the server once each; the file shows both |
| J-14 | `reset K --dry-run`, `reset K -y`, `reset --include-new -y` (with a staged NEW file) | Back to byte-identical base; the NEW file only goes with `--include-new` (SPEC-0001-commands.md §reset) |
| J-15 | `rm .jired/state.db && jired fetch && jired pull` with one file edited | Edited file → conflict; the others rewritten as usual; `--strategy ours` keeps the edit (README §The databases) |
| J-16 | Edit a `jired:` sync block field and `key:` in a file; `status` | The sync block edit is warned about and ignored; the `key` edit is a hard error naming the file (architecture.md) |

## Phase K — Rich text (ADF)

Feeds M7.6. `SPEC-0002-markdown-format.md` is the oracle for what each node becomes.

**K-00 The corpus families** (C-03 makes one issue each):
headings 1–6, paragraphs, hard breaks, rules · bullet and ordered lists nested
three deep, an ordered list starting at 3 · task lists (both states) and
decision lists · code blocks with and without a language, blockquotes · panels
(info, note, warning, success, error, custom) · expand and nested expand ·
tables: header row, header column, merged cells, column widths, a table inside a
panel · mentions, emoji, dates, status lozenges, `inlineCard`, `blockCard`,
`embedCard` · media: `mediaSingle` of an attached image, `mediaGroup` of a file,
inline media · marks: strong, em, code, strike, underline, link, `textColor`,
`backgroundColor`, sub and sup, overlapping marks · an extension node an app
left behind (`SKIP` if none can be produced) · non-Latin text, emoji ZWJ, very
long lines · a description whose own text has a level-2 heading named
`Comments`.

| Id | Do | Expect |
|---|---|---|
| K-01 | Pull the corpus; for each family, record how it rendered: converted, or a `<!--jired:raw:ID-->` region with its label | Each matches SPEC-0002-markdown-format.md: converted nodes as listed; panels, expands, media, emoji, merged or coloured tables and unknown nodes as read-only regions; `jired.lossy: true` on any file with a region. The `## Comments` heading inside a description is written `## Comments ##`. Anything else is a finding |
| K-02 | Untouched: `push --dry-run --json` over the corpus; `diff --exit-code` | Zero ops; exit 0 |
| K-03 | For each corpus issue: edit a plain paragraph next to a raw region (add one word), push, then `iget` and diff the new ADF against `api/corpus/<key>.json` | Only the edited paragraph differs. Every raw-region node is **byte-identical** (`jq -S` of the node). `localId`, table layout and column widths may reset only on nodes the edit touched (SPEC-0002-markdown-format.md) |
| K-04 | Edit text **inside** a raw region; push | Exit 6 with `details.issue`, `region`, `node_type`. Then `--allow-lossy`: best-effort, region dropped, the loss shown in `--dry-run`. Delete a marker pair: also gated (SPEC-0002-markdown-format.md §Lossy) |
| K-05 | Ten cycles: pull → no-op push → pull on the panel issue | The panel's ADF is identical after ten cycles |
| K-06 | **Human, optional:** open each K-03 issue in the browser | It renders and the editor opens it. A panel the editor refuses is a bug even if the JSON looks fine |
| K-07 | Comments and worklog notes containing a panel and a table | Same rules inside `### [c-ID]` bodies; untouched comments send nothing |
| K-08 | **[peer] H2:** a mention of the hidden-email peer, pulled and pushed back unchanged | `@[Name](id)` both ways; the ADF `mention.attrs.id` intact |
| K-09 | A Markdown task list added to a description (`- [ ] a`, `- [x] b`) | ADF `taskList` with generated `localId`s; it pulls back as the same Markdown |

## Phase L — Attachments

| Id | Do | Expect (source) | Independent check |
|---|---|---|---|
| L-01 | Default `lazy` pull of `C_ATT` | `small.png`, `zero.txt` and the Unicode-named file downloaded (≤ 256 KiB); `big.bin` a `.jiredstub`; sha256 recorded (SPEC-0002-markdown-format.md §Attachments) | `curl -L` each attachment's `content` URL with the netrc and compare the sha256 with the local file |
| L-02 | `attachments list --json`; `attachments pull C_ATT --name big.bin`; `attachments pull C_ATT --dry-run`; `--max-size 1000`; `--name nope` | List fields as specified; the named file fetched and the stub replaced; `--name nope` exits 2 listing the names (SPEC-0001-commands.md §attachments) | sha256 equal |
| L-03 | `attach K small.png "5mb.bin" "Пример файла.pdf" --push` | Uploaded with `X-Atlassian-Token: no-check`; sizes right; the hash recorded | `GET …/issue/K?fields=attachment`; download back and compare sha256 |
| L-04 | `config set attachments.max_upload 1048576`, then attach a 2 MiB file | Refused before sending; then unset | |
| L-05a | `-v attachments pull …` | **OBS:** record the request chain: `/rest/api/3/attachment/content/{id}` → 30x → the media host. The bytes arrive and the hash matches (M7.7) | |
| L-05b | **mitmproxy, optional:** `mitmdump -w $LT_ROOT/flows` on :8080; run `HTTPS_PROXY=http://127.0.0.1:8080 jired --ca-cert ~/.mitmproxy/mitmproxy-ca-cert.pem attachments pull C_ATT --name big.bin` | The request to the media host carries **no** `Authorization` header (M7.10). A forwarded credential is S1. Delete the flow file afterwards: it holds the token |
| L-06 | oob delete an attachment jired had downloaded; `fetch`; `status`; `push --dry-run`; then `pull` | Between fetch and pull, the copy is **not** offered for upload; the pull removes it (tombstone). Repeat with the local copy modified first: kept and offered as a staged upload (SPEC-0001-commands.md §attach) | |
| L-07 | `attachments prune C_ATT -y --json`; then a pull | Downloaded files removed, stubs left; anything staged or changed is kept with a reason; the next pull re-downloads only what is ≤ `auto_download_max` | |
| L-08 | `init --attachless` in `ws/attachless` for `$P`; `-vv pull` | No stubs and no dot-folders (`find . -name '*.jiredstub' -o -type d -name '.[A-Z]*-*'` gives 0); no `attachment/content` request in the log; the issue files byte-identical to `ws/main`'s; a bare `attachments pull` exits 2 (ADR-0028) | |
| L-09 | Switch modes: `config set attachments.mode attachless` in `ws/main`, `doctor`; back to lazy, `doctor` | As SPEC-0001-commands.md §doctor says, content never touched | |
| L-10 | An image pasted into a description (C-03's `mediaSingle`) | A read-only region with a media label; the attachment line points into the dot-folder | |

## Phase M — Paging, limits, failures

Needs Phase O's 1,000 `LOAD` issues. Run M-01…M-03 after O-01's seeding, and
M-04 (the rate-limit burst) near the end, because it can slow everything after
it.

| Id | Do | Expect (source) |
|---|---|---|
| M-01 | `search "project = $L ORDER BY key" --limit 250 --json`; `--limit 1000`; `--limit 5000`; `--count` | 250 rows across `nextPageToken` pages; `total` = issues read plus one while a page follows, exact on the last (SPEC-0001-commands.md §search). Stops at 1000 and says so. `--count` (approximate) close to the true 1,000; record the value |
| M-02 | In `ws/load` (made by O-02): `fetch --full` in the background, `kill -9` after about 3 seconds, then `fetch` again | The second fetch finishes and the final count = 1,000 (SPEC-0001-commands.md §fetch, "resumable") |
| M-03 | Covered by E-20; re-check after an oob comment is added to `C_C120` and fetched incrementally | 121 comments in the file |
| M-04 | **Rate limits, sandbox only.** `seq 3000 \| xargs -P 40 -I{} curl -s -o /dev/null -D - --netrc-file … $BASE/rest/api/3/myself \| grep -iE '^(HTTP\|retry-after\|x-ratelimit\|ratelimit\|beta-retry-after)'` saved to `api/ratelimit-headers.txt`; while it is throttled, `jr M-04 -v fetch --full` in `ws/load` | **OBS (M7.10):** whether 429s appeared, and the exact headers. jired backs off per `Retry-After` and finishes, exit 0 (ADR-0026), with the retry lines on stderr. If no 429 appears at that rate, record "no 429 at 40 parallel", not a failure |
| M-05 | `HTTPS_PROXY=http://127.0.0.1:9 jired fetch` | Exit 4, a network cause, a hint pointing at `doctor` (README) |
| M-06a | `fetch $P-999999`; `show $P-999999`; `push $P-999999` | Record the exit codes and messages. `push` of a key not in the workspace is exit 2 (SPEC-0001-commands.md §push) |
| M-06b | **H9:** `fetch` and `push` against `C_RESTRICTED` | Cloud answers 404 where Data Center answers 403; the exit code and hint should still make sense (M7.10) |
| M-06c | **H9:** an archived project | Record |
| M-07 | `-v` on any command | REST paths visible; no secret (checked in N-01) |
| M-08 | `--json` on a failing command (bad key, offline) | stdout holds nothing, or one document; stderr holds exactly one `jired/error/1` and nothing else (SPEC-0001-commands.md §`--json` mode) |
| M-09 | `--silent` on a successful and a failing command; `--silent -v` | Nothing on success; the error and the exit code on failure; `--silent -v` refused (SPEC-0001-commands.md §Global contract) |

## Phase N — Secrets and leaks

Run at the very end, over everything the campaign produced.

| Id | Do | Expect |
|---|---|---|
| N-01 | `leakscan "$LT_ROOT/steps" "$LT_ROOT/ws" "$LT_ROOT/api" ~/.config/jired` | No file. The `.jired/*.db` files are scanned as binary on purpose. Any hit is S1 |
| N-02 | Repeat one push, one pull and one failed `init` with `-vv`, stderr to `steps/`, and scan again | No token, and no `Authorization:` header line |
| N-03 | `stat -c '%a %n'` on each workspace's `.jired`, `session.db`, `config.toml`, and `~/.config/jired/credentials.toml` from D-10 | `session.db` and `credentials.toml` are 600; `.jired` as documented in docs/security.md |
| N-04 | `jired config set auth.token x` | Refused, pointing at `init` (SPEC-0001-commands.md §config) |
| N-05 | Generated `CLAUDE.md`, `AGENTS.md`, `.claude/settings.json` | No site host, email or token in them |
| N-06 | `sqlite3 .jired/session.db .dump \| grep -c "$JIRED_CLOUD_TOKEN"` | 0: the token is stored encrypted |

## Phase O — Scale

Feeds M7.11.

| Id | Do | Expect / record |
|---|---|---|
| O-01 | Seed 1,000 issues into `$L` with `POST /rest/api/3/issue/bulk` (50 per call, 20 calls), with varied types, labels, priorities, descriptions of 1–20 paragraphs, and every tenth issue with 3 comments and 2 worklogs. Label `jired-corpus` and `load` | `wait_jql "project = $L"` reaches 1000 (use the approximate count beyond 100) |
| O-02 | `JIRED_TOKEN="$JIRED_CLOUD_TOKEN" /usr/bin/time -v "$J" -v init --dir "$(ws load)" --project $L --no-input --json > steps/O-02.out 2> steps/O-02.err` | Record the wall time, peak RSS, request count (`grep -cE ' (GET\|POST\|PUT\|DELETE) /rest' steps/O-02.err`), peak requests per second (bucket the log's timestamps by second) and `.jired/state.db` size |
| O-03 | No-op `pull` | `touched` empty; record the requests and time |
| O-04 | 20 oob edits, then `pull` | `changed: 20` exactly; record the requests and time |
| O-05 | `cargo test --release --test e2e large_workspace -- --ignored --nocapture` in the repo | Compare its numbers with O-02…O-04. A gap of more than 2× gets an explanation, or a finding |

## Phase P — Recorder dry run

Input for M7.4. Nothing produced here is committed.

| Id | Do | Expect |
|---|---|---|
| P-01 | `JIRED_URL="$BASE" JIRED_EMAIL="$JIRED_CLOUD_EMAIL" JIRED_TOKEN="$JIRED_CLOUD_TOKEN" "$LT_ROOT/bin/jired-record" --project $P --out "$LT_ROOT/record/proj" --limit 5`: the environment is set for this one call, by variable, never typed literally | It runs. List the files it wrote |
| P-02 | Compare those with the files `src/api/fixture.rs` reads (`grep -o '"[a-z{}A-Z-]*\.json"' src/api/fixture.rs`, plus the `format!` patterns) | Today about 7 of about 28 (M7 *Status*). Record the exact list of missing ones |
| P-03 | Scrub check: grep the recording for the site host, both emails, both account ids, both display names, the site title, the media host and the `cloudId` | **Every hit is a finding for M7.4**: something the scrubber must learn. Expected weak spots: `accountId` inside ADF `mention.attrs.id`, `avatarUrls`, display names inside comment text |
| P-04 | `leakscan $LT_ROOT/record` | No file |

## Phase Q — Interactive screens (optional)

Only if `tmux` is available. Drive each screen with `tmux new-session -d -x 160
-y 48 'jired …'`, `tmux send-keys` and `tmux capture-pane -p`. Each is a smoke
test: it opens, does the one thing, and leaves cleanly.

| Id | Screen | Check |
|---|---|---|
| Q-01 | `jired edit` (picker, then form): change priority, save, `--push` | Applied (independent check) |
| Q-02 | `jired create -i` | The form offers types and labels from the workspace; created on push |
| Q-03 | `jired watch`: `a`, `⏎` | Watchers set on the server |
| Q-04 | `jired logwork -i` | Worklog staged with the chosen start time |
| Q-05 | `jired report time` | Opens; `<` `>` `+` `-` `q` |
| Q-06 | `jired sprint create -i` | Name prefilled as the next number |
| Q-07 | `jired init` interactive wizard into a fresh dir | Three questions; the token prompt links to the token page |

## Phase R — Cleanup

| Id | Do |
|---|---|
| R-01 | Delete every issue labelled `lt-$LT_RUN`: `search_keys "labels = lt-$LT_RUN"` in pages of 100, `DELETE /rest/api/3/issue/{k}?deleteSubtasks=true`, until it returns nothing |
| R-02 | Delete the run's filters, the versions it created (`DELETE /rest/api/3/version/{id}`) and the future sprints it created (`DELETE /rest/agile/1.0/sprint/{id}`). Closed sprints cannot be deleted; list them in `report.md` |
| R-03 | Revert any setting the run changed: the bot's timezone (F-05), global jired config (`cat "$(jired config path --global)"` shows nothing the run set), and the custom field contexts if they were edited |
| R-04 | Keep the corpus (`jired-corpus`) and `LOAD` for the next campaign. Delete issues labelled `jired-live` that are older than 7 days, whichever run made them |
| R-05 | Workspaces stay under `$LT_ROOT` for the report. If L-05b made a mitmproxy flow file, delete it: it holds the token |

---

## 5. Reporting

### `results.tsv`

One line per test id, in run order: `ID ⇥ STATUS ⇥ FINDINGS ⇥ NOTE`. Every id
in this runbook appears exactly once. A test run twice keeps its last result,
and the note says why it was re-run.

### `findings.md`

One entry per distinct problem, numbered `F-001`…:

```markdown
## F-007 — Sub-task re-parent reported as success but not applied   [S1] [BUG]

- Tests: G-15
- Command: `jired parent PROJ-412 --to PROJ-409 --push --json`   (steps/G-15.cmd)
- Expected: parent re-reads as PROJ-409, or push fails with exit 10
  (SPEC-0001-commands.md §push, "A 2xx is not evidence")
- Actual: exit 0, `ok: true`; server still has parent PROJ-401 (api/G-15-after.json)
- Evidence: steps/G-15.{out,err}, api/G-15-after.json, -v log lines 40–52
- Repro from scratch: (the shortest sequence of commands that shows it)
- Suspected area: src/sync/push.rs move_subtask_parent (a guess, so say so)
- M7 task: M7.7
```

Severity:

| | Meaning |
|---|---|
| **S1** | Wrong data on the server or on disk, an update silently lost, a write reported as done that was not, a secret leaked |
| **S2** | A command fails or misbehaves on Cloud where the spec says it works, and there is a workaround |
| **S3** | A wrong or misleading message, exit code or hint, or cosmetic output |
| **DOC** | The code is right and the spec, README or generated agent docs say otherwise, or the reverse |
| **OBS** | Not a problem: a fact about Cloud that an M7 task asked to be observed (the `myself` shape, the 429 headers, the scoped-token answer, the timezone probe) |

Write each finding with the site host replaced by `<site>`, and with no emails,
account ids or display names, so it can be pasted into the repository
unchanged.

### `report.md`

1. The build (version, commit), the date, the site's `serverInfo` (scrubbed),
   and which H-steps were done.
2. A totals table: PASS / FAIL / OBS / BLOCKED / SKIP per phase.
3. Findings by severity, one line each, linking to `findings.md`.
4. The observations M7 asked for, ready to paste: the `myself` shape (D-02),
   the scoped-token answer (D-14), the timezone probe matrix (F-02…F-04), the
   attachment redirect chain (L-05), the 429 headers (M-04), the scale numbers
   (O-02…O-05), the recorder gap list and scrub misses (P-02, P-03), the
   custom-field type table (E-02, G-08), and the Cloud editmeta/createmeta
   observations: does `parent` appear on a sub-task's edit screen? Do the
   team-managed screens describe fields the same way? (Read them with
   `GET …/issue/{k}/editmeta` and `…/createmeta/{p}/issuetypes/{t}`, saved to
   `api/`.) M7.8 needs these to decide on the Cloud screen gate.
5. **The M7 tick map.** For each M7 checkbox this run gives evidence for: the
   box, the test ids, and whether the evidence is enough to tick it. The run
   never ticks boxes itself.

Hand back `report.md` and `findings.md` in the conversation, plus the path to
`$LT_ROOT`. Never the secrets directory.

## After the run: turning findings into work

These are for whoever acts on the report, which may be the same agent in a
later session.

- **One finding, one fix commit, one patch release.** This follows the
  repository's `CLAUDE.md`: the fix comes with a test that fails without it
  (a loopback or fixture test reproducing what Cloud sent, built from the run's
  saved `api/` evidence with the values scrubbed), then a version bump, a dated
  CHANGELOG section and `Cargo.lock`. A new surface (scoped-token support, say)
  is a minor bump.
- **S1 first**, in the order the findings list gives, then S2. S3 and DOC can
  batch by theme, still one logical change per commit.
- **Observations go into M7's file**, each under the task that asked for it,
  scrubbed. Each runbook test that passes cleanly is evidence for the matching
  M7 box. The box is ticked in the commit that adds the permanent test (the
  contract, the recording or `live_cloud.rs`) that will keep it true, not
  before.
- **Re-run the affected tests** from this runbook against the fixed build
  before closing a finding: same test id, a new `LT_RUN`.
- **Update this runbook** when the run showed a step was wrong or impossible
  (a template key the API refused, a field type with a different searcher).
  The next campaign should not trip over the same thing.
