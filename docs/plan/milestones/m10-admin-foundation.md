# M10 — Administration: the probe and the ground under it (size: M)

**Goal:** every doubt in [instance-admin.md](../instance-admin.md) §4 has an
answer a real Jira gave, and jired has the three things every later admin
milestone stands on: REST calls that survive secure administrator sessions, a
driver for the admin screens' forms, and a plain statement of what the signed-in
account may administer.

Depends on: an administrator's credentials for the existing instance, and a
write target (see [admin-probe.md](../admin-probe.md), rule 1). No code
milestone before it.

## Status

**In progress.** M10.1 is half run: Phases A–C with a personal access token,
2026-12-02, answers in [instance-admin.md](../instance-admin.md#answers-so-far).
The password half of M10.1 (basic auth, WebSudo, the XML export, the screen
scheme pages) and all of M10.2 are open; the exact commands for the first are
in [admin-handoff.md](../admin-handoff.md) §4. Of the code tasks, **M10.5 and
M10.7 wait on nothing and can be built now**; M10.4 and M10.6 wait on the
password half.

## How to use this document

M10.1–M10.3 are experiments and writing; they produce no code. M10.4–M10.7 are
code, **one commit each**, building and passing `cargo test`, `cargo fmt
--check` and `cargo clippy --all-targets` on its own. M10.4 exists only if the
probe contradicts what is expected, and M10.6 is written as the probe is
*expected* to answer; M10.3 rewrites either before it is started. Nothing is pushed until the user
asks for a release.

Read first: `CLAUDE.md`; [instance-admin.md](../instance-admin.md) §3 and §5;
`src/api/http.rs` (`HttpClient::new`, `get_page`, `post_form`);
`src/api/datacenter/wizard.rs` (the whole file: it is the pattern);
`src/api/mod.rs` (`AuthKind::opens_web_session`); `src/api/loopback.rs`;
`src/cli/cmd/doctor.rs` and `whoami.rs`.

## Acceptance criteria

- [ ] `results.tsv` has an answer, or a reasoned `BLOCKED`, for every probe id.
- [ ] §4 of `instance-admin.md` has its Answer column and §2 has no `?` left.
- [ ] M9's *What could not be verified from here* is closed, either way.
- [ ] A grant pushed to a Data Center with WebSudo on succeeds, with a basic
      credential and with a PAT, on the second request of a run as on the
      first (B-11).
- [ ] The Move wizard still works, through the shared driver.
- [ ] `jired doctor` says whether the account administers Jira, and whether its
      credential can reach the admin screens.

## Tasks

### M10.0 Commit this plan

`docs(plan): instance administration — investigation, probe and M10`.
`instance-admin.md`, `admin-probe.md`, this file, and the rows in
`docs/plan/README.md`.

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

- `instance-admin.md` §4 gains the Answer column; §2's `?` marks are resolved;
  §6 is re-ordered if M17 moved; §7's decisions that the probe settled are
  struck.
- Scrubbed responses go to `tests/fixtures/admin/<deployment>/`, and saved
  pages to `tests/fixtures/web/<version>/` — invented hosts, people, keys and
  names only, checked by eye before the commit.
- `m9-permission-scheme.md`: *What could not be verified from here* is replaced
  by what was seen. A wire detail M9 had wrong is a fix of its own
  (`fix(push): …`, a patch release, a test that fails without it).
- The milestone files that waited on an answer are written or completed, in
  M9's form: M14's part two, M15, M16, M17. (M11–M13 and M14's part one
  needed none and exist already.) Each *What could not be verified from here*
  in M12–M14 is replaced by what was seen.

### M10.4 REST calls carry no session cookie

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
is repeated. The action is said to replace the session, which the cookie jar
has to follow.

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
- A prompt that comes back after the answer is a wrong password or an account
  without the right: exit 3 with the page's complaint. It is **not** retried —
  repeated wrong passwords are how an account gets a CAPTCHA.

Tests against `loopback`: the handshake's requests in order; the refusal for
each credential kind; no password in the trace log (the pattern is
`the_trace_log_holds_no_token`).

Nothing calls this yet but a test and M10.7's check; M14 is its first user.

### M10.7 What the account may administer

Commit: `feat(doctor): whether this account administers Jira`

- Route `getPermissions` (`GET mypermissions`, in the WADL; Cloud's also takes
  a `permissions` query, which its description calls required). `Users::my_global_permissions()`
  answers `{administer, system_admin}`; the fixture reads `mypermissions.json`
  and answers neither when it is missing, so every existing test is unchanged.
- `jired whoami` gains a line and `--json` gains `administers: "system" |
  "jira" | "none"`.
- `jired doctor` gains an *administration* check: the global permission; on
  Data Center, whether the credential opens a web session (`pat`: no, and what
  that leaves out), and — only for an account that administers — whether an
  admin page answers, asks for WebSudo, or bounces. It reports and repairs
  nothing.
- `schemas/whoami.json`, `schemas/doctor.json`; `README.md`; `commands.md`;
  the generated agent docs if they describe `whoami`.

Tests: both fixture deployments; an account that administers nothing sees one
quiet line, not a warning.

### M10.8 Release

Commit: `release: 0.43.0` — when the user asks. New `--json` fields and a new
doctor check are a minor bump; M10.4 alone would be a patch.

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
  M15, M16, M17 — before M10.3 has that answer. [admin-handoff.md](../admin-handoff.md)
  §3 lists what waits on what.
