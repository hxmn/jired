# Converting an issue to a sub-task, and back, on Data Center

**Status:** blocked; investigated, outline only. **Blocked on:** one write
on the existing instance (P-70 below): does the Convert wizard keep its
state between steps for a stored credential? If it does not, also on
[M17](BACKLOG-0003-browser-session.md).

**Asked for by:** a user, 2026-12-08, in TAU. They wanted TAU-993 and TAU-994
(type `Backend`) under the Story TAU-997, and today that cannot be done from
the working copy.

## What happens today

```sh
jired parent TAU-994 TAU-993 --to TAU-997     # stages parent: TAU-997
jired push TAU-994 TAU-993 --dry-run
# TAU-993: parent is not on the edit screen for this issue type
```

The refusal is true but it names the wrong problem. `Backend` is a standard
issue type, so this is not a parent change. It is a **conversion**: the issue
has to become a sub-task type (`Backend sub-task` here) and get a parent in
the same step. Changing `type:` alone plans a `PUT /issue` with a sub-task
`issuetype`, and Jira refuses that because no parent comes with it. Adding
`parent:` brings back the screen refusal above. The user is left with nothing
to try except the Jira UI.

## What was ruled out

- **REST.** The vendored 10.7.4 `api/2` WADL has no conversion route. The
  only `subtask` resource, `issue/{key}/subtask/move`, reorders the sub-tasks
  an issue already has. `PUT /issue` cannot set `parent` on Data Center at
  all ([JRASERVER-68763], already the reason for `wizard.rs`). A REST
  conversion has been a public suggestion for years with no route shipped.
  ScriptRunner and similar apps are not something jired can assume.
- **A single web request.** Conversion is a wizard with several steps: choose
  the parent and the sub-task type, then pick a status if the current one is
  not in the sub-task workflow, then fill the required fields the new type
  asks for, then confirm. Jira keeps the choices made so far in the HTTP
  session between steps. The step and action names have to be read from the
  live pages, the way `wizard.rs` reads the Move wizard's, and not taken
  from memory.

## Why this instance makes it hard

From [PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md) §4, 2026-12-02:
**this server keeps no session for a credential sent in a header.** Every
PAT or basic request gets a new `JSESSIONID`, and that cookie sent back on
its own is anonymous. A wizard that keeps state in the session should then
lose its state after the first step, whichever stored credential is used.
The same section already suspects that the Move wizard (`move_parent`) is
broken here with a basic credential.

There is also a contradiction for whoever builds this to settle.
`AuthKind::opens_web_session` (`src/api/mod.rs`) says a PAT is bounced to
`SessionTimeoutMessage.jspa` on any web action. P-02 found that a PAT opens
web pages on 10.7.4. Which one holds for a non-admin wizard on this server
is part of P-70.

## What has to be found out

| Id | Question | How |
|---|---|---|
| P-70 | With a PAT, and then with basic: does the Convert wizard reach its last step and convert the issue? | Drive it with HTTP form posts, as `wizard.rs` does. The test write can be the conversion the user actually wants (TAU-993 under TAU-997), **with their go-ahead**, so nothing throwaway is needed. Record each step's action, fields and `guid`/`atl_token` handling, and the point where the state is lost, if it is. |
| P-71 | With a browser session (M17, P-60): does the same wizard go through? | After probe-browser-session. Either with cookies taken out of the browser over plain HTTP, or by driving the page inside the browser. |
| P-72 | The way back: does "Convert to issue" (sub-task to standard type) behave the same? | Same as P-70, on the same issue, if the user wants it undone. |

## What it would be, by answer

**If P-70 passes with a stored credential:** add a `convert_to_subtask` op
next to `move_parent` in `src/api/datacenter/wizard.rs`. It reads every form,
sends back what the form declares, and lets `push` re-read the issue
afterwards. No browser is needed.

**If P-70 fails (expected here):** add a headless-browser path built on M17's
session. A person signs in once in a window jired opens, including the second
factor. After that, jired drives the Convert wizard in a headless browser
that holds that session, fills each step from what the file says, and
closes. Behind the `browser` cargo feature and in `src/browser/`, like M17.
The `api` layer is handed the op and never sees a page. If P-60 shows that
cookies work outside the browser, the HTTP form-post version above is used
with those cookies instead, and the browser only opens the session.

**Either way, the file side:**

- **Spelling.** The user writes `type: <sub-task type>` and `parent: KEY` on
  a standard issue, or runs `jired parent KEY --to PARENT --as "<sub-task
  type>"`. Push plans a single `convert_to_subtask` op instead of a field
  update and a refused parent. The way back is a standard `type:` with
  `parent:` removed, planned as `convert_to_issue`.
- **The plan says what the wizard will ask for.** A target status when the
  current one is not in the sub-task workflow, and required fields of the
  new type, are found at plan time and shown in `--dry-run`. A missing value
  is exit 2 naming it, taken with `--field K=V` as `transition` does. Never
  guess one.
- **The refusal in `src/sync/screen.rs`** should stop saying "parent is not on
  the edit screen" for a standard issue. It should say that this is a
  conversion and name the command, or name what is blocking it (credential,
  no browser session).
- **The checks that already apply:** the sub-task inherits the parent's
  sprint, so a `sprint:` on the converted issue is refused as it is for any
  sub-task. A parent in another project is exit 2. Links, comments, worklogs
  and attachments are kept by Jira and need no op. `push` re-reads the issue
  and fails the op if the type or parent did not change.
- **The file is renamed nowhere.** The key stays the same, so only
  `by-parent/` and the parent's `## Children` change, and they are rebuilt
  on push as for `move_parent`.

## Ready when

P-70 is answered in [PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md) §4.
If it passes, a milestone file is written and the item leaves this folder.
If it fails, this item waits for M17 and P-71 as well. It is tested against a
loopback server that serves recorded wizard pages, and by hand on a live
instance, never in `make pre-release` against a real Jira.

[JRASERVER-68763]: https://jira.atlassian.com/browse/JRASERVER-68763
