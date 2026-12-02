# Instance administration — where it stands, and what to do next

Written 2026-12-02 for whoever picks this work up, person or agent. It is the
**entry point**: read this first, then only the file of the task in hand.

**In one line:** nothing is built yet; the next task is **M11.1** in
[milestones/m11-users-groups.md](milestones/m11-users-groups.md), and §2 is
the queue after it. The plan was checked against the code as of 0.43.1; where
a name it gives has since moved, `grep` for it before concluding it is gone.

| File | What it is |
|---|---|
| [instance-admin.md](instance-admin.md) | The investigation: what each deployment's API can and cannot do, the design, the doubts (§4) and what the probe has answered so far |
| [admin-probe.md](admin-probe.md) | The runbook of experiments against a live Jira |
| [milestones/m10-admin-foundation.md](milestones/m10-admin-foundation.md) … [m14-screens.md](milestones/m14-screens.md) | One file per milestone, each a list of tasks, one commit per task |

## 1. The rules that hold for every task

1. **One task, one commit**, building and passing `cargo test`, `cargo fmt
   --check` and `cargo clippy --all-targets` on its own. Commit locally.
   **Do not push, do not bump the version, do not write a changelog section**
   until the user asks for a release (every push to `main` is one — see
   `CLAUDE.md`).
2. **A milestone file's design is decided.** Do not redesign a format, a
   command or a rule in it. If something cannot be built as written, stop,
   say which sentence and why, and wait.
3. **No real names, ever**: no real host, person, project key, group, scheme,
   screen or workflow name in the repository, in a commit message, or in a
   fixture. Use `jira.corp.example`, `Jane D`, `Ilya A`, `DC`, `OPS`, `PROJ`,
   `dc-ops`, `qa`. Fixtures are written by hand from the shapes the plan
   gives; nothing is copied out of `~/jired-admin-probe`.
4. **The existing Jira instance is read-only.** Nothing in a code milestone
   talks to it at all: every test runs against the fixture client. Only the
   probe touches it, and only as §4 below says.
5. **A bug fix or behaviour change gets a test that fails without it** —
   check that it does.
6. When a milestone is finished: run `make ci`, set its Status to **built,
   not released**, and update its rows in [README.md](README.md) and
   [instance-admin.md](instance-admin.md) §6.

### What the test harness does, which the milestone files lean on

- `tests/e2e.rs`: `journaled(ws, args)` runs a command that **must succeed**
  and returns its `--json` document and the calls it sent;
  `journaled_code(ws, args, code)` is the same for a command expected to exit
  with `code`. `validate_against(name, &doc)` checks a document against
  `schemas/<name>.json`. `ws.json`, `ws.json_err` when the calls do not
  matter.
- Every command a test runs gets the same fixed environment (`Ws::std_cmd`):
  a helper cannot leave an environment variable set for later commands. A
  setting a whole test needs goes into the workspace with `jired config set`
  or `config add`; one command's override goes on that command (`.env(…)`).
- `faults.json` and `ignored.json` in the fixture directory are keyed by the
  method, a space, and the **full recorded path with its query string** —
  copy the key from a journal line. A fault can carry `"after": N` to let `N`
  matching calls through first. `ignored.json` drops a whole call (the server
  "accepts and ignores"); it cannot drop part of a body.
- The fixture client hands out new ids from a counter seeded from the issues
  and filters on record, per process: do not write a test that needs two
  created objects from two separate commands to have different ids without
  also seeding the counter from that kind of object.
- `make lint` is `clippy -D warnings`: a private function nothing but a test
  calls yet is a failed commit. Introduce a helper in the commit that first
  uses it.
- Every `out.emit("name", …)` needs `schemas/name.json` registered in
  `SCHEMAS` **in the same commit** (`tests/schema_contract.rs`). A new field
  on an existing document needs its schema updated too, and no test will say
  so if it is forgotten.

## 2. What to build, in this order

Everything in this table is fully specified and needs nothing from the probe.
Do them top to bottom; each row is a milestone file's whole task list unless a
task is named.

| # | What | File | Needs |
|---|---|---|---|
| 1 | Users and groups, as commands | [m11-users-groups.md](milestones/m11-users-groups.md) | — |
| 2 | Roles: commands and `admin/roles.toml` | [m12-roles.md](milestones/m12-roles.md) | 1 (for `cmd/session.rs`) |
| 3 | Permission schemes as objects | [m13-permission-schemes.md](milestones/m13-permission-schemes.md) | 1 |
| 4 | The form driver out of the Move wizard — task **M10.5** only | [m10-admin-foundation.md](milestones/m10-admin-foundation.md) | — |
| 5 | What the account may administer, in `doctor` and `whoami` — task **M10.7** only | same | — |
| 6 | Screens as files — **part one** only | [m14-screens.md](milestones/m14-screens.md) | 2, 4 |
| 7 | The WebSudo handshake — task **M10.6**, against `loopback` only | [m10-admin-foundation.md](milestones/m10-admin-foundation.md) | 4. Optional before M17: on the probed instance it can only refuse (§3) |

Rows 1–3 are three releases when the user asks for them (a minor bump each);
rows 4–6 likewise. Ask before releasing; do not batch silently.

None of rows 1–6 needs a web session or a secure administrator session, so
none is touched by what the probe found about them (§4).

## 3. What is **not** ready — do not start, do not design

Each of these waits on an answer only a live Jira can give. The right move
when the queue in §2 is empty is to **stop and say so**, naming the gate — not
to guess the missing answer and build on the guess.

| What | Waits on (doubt → probe step) | Who can unblock it |
|---|---|---|
| **M10.6** the WebSudo handshake | Specified from what was seen (P-03) and buildable against `loopback`; but on the probed instance it can only ever end in its "no session is kept" refusal, so its success path waits on an instance that keeps a session — or on M17 | A throwaway Data Center (§5), or M17 |
| **M17** a session from a browser window — **now the gate for everything below that needs an admin form on the existing instance** | P-60, P-61 (Phase I): a person signs in, second factor and all, in a window jired opens; the cookies are taken over the DevTools protocol; WebSudo is raised in that session | The user, at a desktop |
| **M14 part two** creating screens and schemes, changing the wiring | P-40, P-42's write side: the admin forms' fields (D-00, F-01, F-03…F-05). On the existing instance, also M17 | A throwaway Data Center (§5) |
| **M15** workflows as files; written on Cloud | P-30: the XML export (C-05) — the only place a Data Center workflow's rules can be read — which is behind a WebSudo no stored credential can hold here: **M17 first**. P-31. P-50: Cloud's workflow calls (Phase H) | The user at a desktop for C-05; a Cloud sandbox for H |
| **M16** workflows written on Data Center | P-05's write side, P-32…P-37 (Phases D and G) | A throwaway Data Center (§5) |

(M10.4 is no longer in this table: it is struck. A session cookie breaks
neither a PAT's nor a password's admin REST calls.)

For M15–M17 there is an outline in [instance-admin.md](instance-admin.md) §6
and **no task list**. A task list is written — in the form of M11's — only
after the probe steps in the middle column have answers in §4 of that file,
and by whoever has those answers in front of them. Writing one before is how
a plan ends up describing a server that does not exist.

## 4. The password half of the probe — done, 2026-12-02

**Nothing here is left to run on the existing instance.** What it found is in
[instance-admin.md](instance-admin.md#answers-so-far); in one paragraph:

Basic auth passes every admin REST read, with or without a cookie (M10.4
struck). But the server keeps **no session** for a credential sent in a
header — a PAT or a password: every answer sets a new `JSESSIONID`, and the
cookie alone is anonymous. `POST rest/auth/1/session` is refused outright
(*two-step verification being enabled on your instance*). The WebSudo prompt
*accepts* the password (`302`, `X-Atlassian-WebSudo: Has-Authentication`) and
the elevation is gone on the next request. So C-05 (the workflow XML) and
C-09 (the screen scheme pages) could not be read, and will not be until a
browser session exists (M17). No further sign-in was attempted, and none
should be: there is nothing a second try could learn that the first did not.

The rest of this section is **the procedure as it was run**, kept for the day
it is run against another instance (the throwaway Data Center of §5, where a
session may well persist and the last three steps then have something to
read). It needs the administrator's password, for three things:

- to see whether basic auth behaves as the token did on admin REST calls
  (B-01, B-02);
- to open a session and answer the secure-administrator prompt **once**
  (B-05, B-06, B-08);
- with that session, to read the workflow XML export and the screen scheme
  admin pages (C-05, C-09).

Every request is a `GET`, except: one sign-in, one answer to the WebSudo
prompt, and at the end two `DELETE`s that end the probe's own elevated session
and sign it out. Nothing on the instance is changed.

### What the user does first

In their own terminal, not through an agent — the password is never typed
into a chat, never put on a command line, and never read by the agent:

```bash
umask 077
read -rs 'PW?password: ' && printf %s "$PW" > ~/jired-admin-probe/secrets/password && unset PW   # zsh
# bash:  read -rsp 'password: ' PW && printf %s "$PW" > ~/jired-admin-probe/secrets/password && unset PW
```

A trailing newline is harmless — `ap_credentials` strips one — but nothing
else is: no quotes, no `password=`. Delete the file when the probe is done.

The name that signs in is already there: `secrets/account-name` holds the
`name` the server gave for the token's account (A-03), which on the probed
instance is **not** the e-mail-like line the credentials file had. If the
person signs in to Jira with something else, they overwrite that file.

### What the agent runs

```bash
export AP_HOME=~/jired-admin-probe AP_RUN=$(cat ~/jired-admin-probe/current-run)
source "$AP_HOME/runs/$AP_RUN/ap.sh"        # the helpers of admin-probe.md §3
ap_credentials                               # builds netrc.admin, login.json, password.form from secrets/{account-name,password}
G=(/rest/api/2/permissionscheme '/rest/api/2/screens?startAt=0&maxResults=1' /rest/api/2/workflow /rest/api/2/application-properties/advanced-settings)
```

Then, **in order, stopping at the first stop condition**:

| Step | Command | Expected | Stop if |
|---|---|---|---|
| B-01 | `i=0; for g in "${G[@]}"; do json B-01-$((++i)) basic - GET "$g"; done` | four `200` | `401`: the password or username is wrong — **stop, do not retry**, tell the user. `403` whose body says basic authentication is disabled: note it (P-04), skip to B-05's token-less branch below |
| B-02 | `for n in a b; do i=0; for g in "${G[@]}"; do json B-02-$((++i))-$n basic b02 GET "$g"; done; done` | eight `200`. A `401` on the `-b` round whose body names WebSudo is the finding that revives M10.4 | — |
| B-05 | `json B-05-login none b05 POST /rest/auth/1/session --data @"$AP_HOME/secrets/login.json"` then `i=0; for g in "${G[@]}"; do json B-05-$((++i)) none b05 GET "$g"; done` | sign-in `200`; the four `GET`s `401`/`403` naming WebSudo (a browser's view) | sign-in `401`/`403`: read the message, **do not try another sign-in endpoint**. The one fallback is the jar B-02 filled: `cp "$AP_ROOT/jars/b02" "$AP_ROOT/jars/b05"` and send the four `GET`s with it alone — `401` on all four means basic auth left no session (as on the probed instance), and the cookie-only steps below are skipped. A reply header `X-Authentication-Denied-Reason: CAPTCHA_CHALLENGE` anywhere: stop everything and tell the user |
| B-06 | `page B-06-basic-1 basic bw GET /secure/admin/ViewFieldScreens.jspa`, the same again as `B-06-basic-2`; `forms B-06-basic-2`. With a cookie session from B-05: `page B-06-cookie none b05 GET …` too | each lands on the WebSudo prompt (a form whose action ends `WebSudoAuthenticate.jspa`) or on the page itself. Note whether the second answer set a new `JSESSIONID` (`grep -ci '^set-cookie: *JSESSIONID=' "$AP_ROOT/api/B-06-basic-2.head"`): `1` means no session is kept | — |
| B-08 | `websudo b05 B-06-cookie` with a cookie session; without one, `websudo bw B-06-basic-2 basic` (the third argument is who sends it) — **once, one or the other** | `302`, `X-Atlassian-WebSudo: Has-Authentication` | `200` (the prompt came back: wrong password or no right): **stop, never a second attempt** |
| B-08′ | the admin page again with the same credential and jar as B-08 (`page B-08-page …`), and B-05's four `GET`s | the page is the screens list | the prompt again after a `302`: the server kept no session — record that, **skip C-05 and C-09**, go to *end* |
| C-05 | `page C-05s none b05 GET "/secure/admin/workflows/ViewWorkflowXml.jspa?workflowMode=live&workflowName=$(python3 -I -c 'import sys,urllib.parse;print(urllib.parse.quote(open(sys.argv[1]).read().strip()))' "$AP_ROOT/wfname")"` | `200`, XML | — |
| C-09 | `page C-09s-screens none b05 GET /secure/admin/ViewFieldScreens.jspa`; `…ViewFieldScreenSchemes.jspa`; `…ViewIssueTypeScreenSchemes.jspa`; and for one id taken from each list, `ConfigureFieldScreenScheme.jspa?id=…` and `ConfigureIssueTypeScreenScheme.jspa?id=…` | `200`, the pages | — |
| end | with a cookie session only: `req Z-01 none b05 DELETE /rest/auth/1/websudo; req Z-02 none b05 DELETE /rest/auth/1/session`. Always: `rm -f "$AP_HOME"/secrets/{netrc.admin,login.json,password.form}` — and the person deletes `secrets/password`, which is theirs | `204`, `204` | — |

Go slowly: one step, look, then the next. Never loop a step that sends the
password.

### What to look at, and what to write down

Print **shapes, not values** — the instance's names stay out of every
transcript and every file in the repository.

- C-05: the root element and the distinct element paths (`python3 -I` with
  `xml.etree`, printing tag paths and attribute *names* with counts): how
  conditions, validators and post functions are spelled (`<function
  type="class">` with `<arg name="class.name">`), whether screens are named by
  id (`<meta name="jira.fieldscreen.id">`), whether status ids are in it.
- C-09: `forms` on each page, and for the two list pages the classes and
  `data-` attributes of the rows (as [m14-screens.md](milestones/m14-screens.md)
  tables them for the project page).

Then, as one commit `docs(plan): what the admin probe found with a password`:
add the answers to *Answers so far* in [instance-admin.md](instance-admin.md)
§4 (P-01 for basic, P-03, P-04, P-30, P-41), strike or keep M10.4 in
[m10-admin-foundation.md](milestones/m10-admin-foundation.md), correct M10.6
where the handshake differed from what it expects, and update the table in §3
above. Run the leak check of §6 before committing.

## 5. The write phases (need a throwaway Jira)

Phases D, E, F, G of the runbook create users, groups, schemes, screens and
workflows. **They never run against the existing instance.** They need a Data
Center of the same version in Docker with a licence a person supplies
(runbook, H2), and for Phase H a Cloud sandbox. Until the user provides one of
those and says to go, there is nothing here for an agent to do.

When one exists: `ROLE=write` in a second `target.env`, a new `AP_RUN`, then
the runbook's phases in its order. What each unblocks is the middle column of
§3. E-05, E-06 and F-02 also close the *What could not be verified from here*
sections of M12, M13 and M14: if a wire detail there turns out wrong and the
milestone is already built, the correction is its own `fix(…)` commit with a
test that fails without it.

## 6. Before every commit that touches `docs/plan` or `tests/fixtures`

```bash
# The instance's own names must not be in what this commit adds or changes.
# Exact and case-sensitive; run from anywhere in the repository, before `git add`
# or after (it looks at everything that differs from HEAD, staged or not).
( cd "$(git rev-parse --show-toplevel)" && source ~/jired-admin-probe/secrets/target.env
  host=${BASE#*://}; host=${host%%/*}
  files=$( { git diff --name-only HEAD; git ls-files -o --exclude-standard; } | sort -u )
  [ -z "$files" ] && exit 0
  for needle in "$host" "$(cat ~/jired-admin-probe/secrets/username)" \
                "$(cat ~/jired-admin-probe/secrets/account-name)" "$PROJECT" \
                "$(cat ~/jired-admin-probe/runs/$(cat ~/jired-admin-probe/current-run)/wfname)"; do
    [ -n "$needle" ] && printf '%s\n' "$files" | tr '\n' '\0' | xargs -0 grep -nF -e "$needle" /dev/null 2>/dev/null
  done; true ) | sed -E 's/^([^:]*:[0-9]+):.*/\1: <match hidden>/'
```

No output is a pass. A line of output names a file and line to fix; the match
itself is hidden so that running the check does not spread what it found.

It looks only at files the commit changes, because the probed instance's
project key happens to be a word this repository already uses as an example
key of its own, in files that long predate the probe. For the same reason a
hit can be innocent: look at the line before deciding — and prefer `DC`,
`OPS` and `PROJ` in anything new, so the question does not come up.

## 7. When to stop and ask the user

- §2's queue is empty and the next thing is in §3.
- A milestone's design cannot be built as written.
- A probe step hits a stop condition.
- Anything would be pushed, released, or sent to the existing instance other
  than the requests of §4.
- One of the open decisions in [instance-admin.md](instance-admin.md) §7
  matters to the task in hand — notably which instance the write phases may
  use (1), and whether the Cloud OpenAPI contract test comes first (7).
