# M10 — Administration: the probe and the ground under it (size: M)

**Goal:** every doubt in [PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md) §4 has an
answer a real Jira gave, and jired has the three things every later admin
milestone stands on: REST calls that survive secure administrator sessions, a
driver for the admin screens' forms, and a plain statement of what the signed-in
account may administer.

Depends on: an administrator's credentials for the existing instance, and a
write target (see [SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md), rule 1). No code
milestone before it.

## Status

**In progress.** M10.1 is run as far as stored credentials go: Phases A–C
with a personal access token and then with the password, 2026-12-02, answers
in [PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md#answers-so-far). What it could not
read — the XML export, the screen scheme pages — is behind a WebSudo this
instance grants only to a browser session. All of M10.2 is open. Of the code
tasks: **M10.4 is struck; M10.5 and M10.7 are done** (released in 0.45.0);
M10.6 is specified below from what was seen, and can be built and
tested against `loopback`, but its success path has not been seen on a live
server.

## How to use this document

M10.1–M10.3 are experiments and writing; they produce no code. M10.4–M10.7 are
code, **one commit each**, building and passing `cargo test`, `cargo fmt
--check` and `cargo clippy --all-targets` on its own. M10.4 exists only if the
probe contradicts what is expected, and M10.6 is written as the probe is
*expected* to answer; M10.3 rewrites either before it is started. Nothing is pushed until the user
asks for a release.

Read first: `CLAUDE.md`; [PLAN-0019-instance-administration.md](PLAN-0019-instance-administration.md) §3 and §5;
`src/api/http.rs` (`HttpClient::new`, `get_page`, `post_form`);
`src/api/datacenter/wizard.rs` (the whole file: it is the pattern);
`src/api/mod.rs` (`AuthKind::opens_web_session`); `src/api/loopback.rs`;
`src/cli/cmd/doctor.rs` and `whoami.rs`.

## Acceptance criteria

- [ ] `results.tsv` has an answer, or a reasoned `BLOCKED`, for every probe id.
- [ ] §4 of `PLAN-0019-instance-administration.md` has its Answer column and §2 has no `?` left.
- [ ] M9's *What could not be verified from here* is closed, either way.
- [ ] A grant pushed to a Data Center with WebSudo on succeeds, with a basic
      credential and with a PAT, on the second request of a run as on the
      first (B-11). *Reads behave so (P-01); the write is still to be sent.*
- [x] The Move wizard still works, through the shared driver (M10.5, 0.45.0).
- [x] `jired doctor` says whether the account administers Jira, and whether its
      credential can reach the admin screens (M10.7, 0.45.0).

## Tasks

### M10.0 Commit this plan

`docs(plan): instance administration — investigation, probe and M10`.
`PLAN-0019-instance-administration.md`, `SCENARIO-0002-admin-probe.md`, this file, and the rows in
`docs/plans/README.md`.

### M10.1 Probe: read phases on the existing instance

Phases A, B (without B-10 and B-11) and C of the runbook. Changes nothing on
the server — rule 9 of the runbook is the one way a read could, and it is
there for that reason. Done when: P-01…P-06, P-20, P-30, P-31 (as far as
reading goes), P-41 and P-42 have answers, and the saved responses are in
`$AP_HOME`.

If no stored credential opens the admin screens — basic auth is switched off
and the PAT is bounced — say so and carry on with what does not need them:
Phase I (P-60, P-61) runs next, and M17 is planned before M14's Data Center
half.

### M10.2 Probe: write phases

The write target, then Phases D, E, F, G and Z; Phase H on the Cloud sandbox;
Phase I. Done when: every remaining probe id has an answer and Phase Z's list
of leftovers is empty or explained.

### M10.3 Write the answers back

Commit: `docs(plan): what the admin probe found`.

- `PLAN-0019-instance-administration.md` §4 gains the Answer column; §2's `?` marks are resolved;
  §6 is re-ordered if M17 moved; §7's decisions that the probe settled are
  struck.
- Scrubbed responses go to `tests/fixtures/admin/<deployment>/`, and saved
  pages to `tests/fixtures/web/<version>/` — invented hosts, people, keys and
  names only, checked by eye before the commit.
- `PLAN-0009-permission-scheme.md`: *What could not be verified from here* is replaced
  by what was seen. A wire detail M9 had wrong is a fix of its own
  (`fix(push): …`, a patch release, a test that fails without it).
- The milestone files that waited on an answer are written or completed, in
  M9's form: M14's part two, M15, M16, M17. (M11–M13 and M14's part one
  needed none and exist already.) Each *What could not be verified from here*
  in M12–M14 is replaced by what was seen.

### M10.4 REST calls carry no session cookie — struck

**Not to be built.** P-01: with a PAT and with basic auth, an admin REST call
that carries the session cookie passes exactly as one without. What follows is
kept for the record of what was considered.

Commit: `fix(api): a REST call does not send the session cookie`

**Only if P-01 says a cookie turns a passing call into a WebSudo refusal.** The
REST plugin's source says it does not — the check reads the `Authorization`
header — in which case this task is struck and the cookie jar stays as it is.

`HttpClient` builds two `reqwest` clients where it builds one: the one every
JSON call uses has no cookie store, and `get_page`, `post_form` keep the one
that has. The comment on `.cookie_store(true)` already says only the Move
wizard needs it; this makes the code agree.

Test (in `http.rs`, with `loopback`): a server that hands out a session cookie
on the first reply and answers `401 This resource requires WebSudo` to any
request that brings it back. Two `get_json` calls both succeed; a `get_page`
after them still sends the cookie it was given. Check that the first assertion
fails without the change.

A patch release on its own if M9's push is broken on a live server without it.

### M10.5 The form driver, out of the wizard

Commit: `refactor(api): the page-and-form driver the Move wizard uses is its own module`

`src/api/datacenter/web/mod.rs`: `Form` (`find`, `submission`), `complaint`,
the small helpers they stand on (`controls`, `attr`, `unescape`,
`strip_tags`, `next_control` — `pub(super)`, since M14's page reader uses
`attr`, `unescape` and `strip_tags`), and the three rules — the form is read rather than assumed, a page that is not
the expected form is an error naming where the request landed, a step that
answers with itself is a refusal carrying the page's own complaint.
`wizard.rs` keeps what is the Move wizard's and uses the rest. No behaviour
changes; the wizard's tests pass untouched.

### M10.6 WebSudo

Commit: `feat(api): raise a secure administrator session when an admin page asks for one`

`src/api/datacenter/web/websudo.rs`. A page fetched through the driver that
turns out to be the WebSudo prompt (recognised by its form, as P-03 recorded
it: expected `WebSudoAuthenticate.jspa` with `webSudoPassword`) is answered
once: every field the form declared goes back, `webSudoIsPost=false`, the
password from the credential in the password field, and the original request
is repeated. As seen on a 10.7.4 (P-03): a correct answer is a `302` to
`webSudoDestination` with the header `X-Atlassian-WebSudo: Has-Authentication`
and a new `JSESSIONID`, which the cookie jar has to follow.

**The repeat can meet the prompt again even though the answer was accepted** —
that is what the probed instance does: it keeps no session for a credential
sent in a header, so the elevation is gone with the request that earned it.
That is not a wrong password and must not be reported as one. After a `302`,
a second prompt is exit 3: *"this server keeps no session for a stored
credential, so it cannot hold secure administrator access (two-step
verification may be on)"*, hint *"sign in through a browser: `jired init
--auth browser`"* — the message M17 answers. The prompt is never answered a
second time in one run.

- A **basic** credential has the password: it is used, never logged (the form
  body at `-vv` shows field names only for this action), never stored anywhere
  it was not already.
- A **cookie** credential has none: exit 3, "this session has no secure
  administrator access — raise it in the browser the session came from, or
  sign in again", so M17 has the message it needs.
- A **PAT** has none either. On 10.7.4 it reaches the prompt (P-02), so the
  comment on `opens_web_session` — which describes a bounce to the
  session-timeout page — is rewritten to say what stops a PAT now, and the
  hint names WebSudo. The project settings pages, which ask for no WebSudo,
  are fetched without this check.
- An answer that is **not** a redirect — the prompt page again, `200`, with
  its complaint — is a wrong password or an account without the right: exit 3
  with the page's complaint. It is **not** retried — repeated wrong passwords
  are how an account gets a CAPTCHA.

Tests against `loopback`: the handshake's requests in order; a server that
keeps the session (the page arrives on the repeat); a server that accepts the
answer and forgets it (the exit 3 above, and exactly one `POST`); a refused
answer; the refusal for each credential kind; no password in the trace log
(the pattern is `the_trace_log_holds_no_token`).

Nothing will call this but its tests until M14's part two; M10.7 was built
without it, and only reports what the prompt does.

### M10.7 What the account may administer

Commit: `feat(doctor): whether this account administers Jira`

- Route `getPermissions` (`GET mypermissions`, in the WADL; Cloud's also takes
  a `permissions` query, which its description calls required). `Users::my_global_permissions()`
  answers `{administer, system_admin}`; the fixture reads `mypermissions.json`
  and answers neither when it is missing, so every existing test is unchanged.
- `jired whoami` gains a line and `--json` gains `administers: "system" |
  "jira" | "none"`. *As built:* the question is asked only with `--refresh`,
  and without it `administers` is `null` — `whoami` otherwise makes no request.
- `jired doctor` gains an *administration* check: the global permission; on
  Data Center, whether the credential opens a web session (`pat`: no, and what
  that leaves out), and — only for an account that administers — whether an
  admin page answers, asks for WebSudo, or bounces. And **whether the server
  keeps a session for this credential**: two `get_page` requests of a cheap
  page, the second sending the first's cookie — if the second answer sets a
  new `JSESSIONID`, it does not, and the check says what that costs (the Move
  wizard behind a sub-task's parent, and every admin form). The probed
  instance does not, for a PAT or a password. It reports and repairs nothing.
- `schemas/whoami.json`, `schemas/doctor.json`; `README.md`; `SPEC-0001-commands.md`;
  the generated agent docs if they describe `whoami`.

Tests: both fixture deployments; an account that administers nothing sees one
quiet line, not a warning.

### M10.8 Release

Commit: `release: <version>` (`CLAUDE.md`). New `--json` fields and a new
doctor check are a minor bump. *Done for M10.5 and M10.7: 0.45.0.* M10.6, when
built, is a patch: it adds no surface.

## Traps

- **Phases A–C only on the existing instance** unless its owner has said
  otherwise in so many words. A probe that "only creates a group" is a write.
- **Captures hold live session cookies.** They stay in `$AP_HOME` and are
  deleted in Phase Z; nothing derived from them is committed unscrubbed.
- **M10.4 must not take the cookie away from the wizard**, which needs it
  twice over (its state between steps, and the XSRF pair).
- **The password answers one prompt, once.** No retry loop, no cache beyond
  the credential that already held it.
- **No task list for anything that waits on an answer** — M14's part two,
  M15, M16, M17 — before M10.3 has that answer. [../../backlog/](../backlog/README.md)
  lists what waits on what.
