# Admin probe — runbook

The experiments behind [PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md): each doubt in
its §4 is a probe here, with the requests that settle it and what to write
down. It is written to be handed to an agent with a shell, `curl`, this
repository and an administrator's credentials. Phases A–C were run on
2026-12-02; M11–M14's part one were then built from the REST facts alone. What
is left — Phase B on a new target, D–I and Z — is what the items in
[../backlog/](../backlog/README.md) wait on. Nothing in this file assumes
earlier context.

**It uses no jired.** Every request is `curl`, on purpose: the question is what
the server does, and jired's own client (its cookie jar, its headers) is one of
the things under test. The one exception is Phase B's last step, which repeats
a failing case through jired to confirm it fails the same way.

## Contents

1. [Ground rules](#1-ground-rules)
2. [Inputs and human-only steps](#2-inputs-and-human-only-steps)
3. [Run layout and helpers](#3-run-layout-and-helpers)
4. Phases:
   [A Preflight](#phase-a--preflight) ·
   [B Sessions and WebSudo](#phase-b--sessions-and-websudo) ·
   [C Reads](#phase-c--reads) ·
   [D Captures](#phase-d--captures-from-the-admin-screens) ·
   [E Directory writes](#phase-e--users-groups-roles-grants) ·
   [F Screens](#phase-f--screens) ·
   [G Workflows](#phase-g--workflows) ·
   [H Cloud](#phase-h--cloud) ·
   [I Browser](#phase-i--a-session-from-a-browser) ·
   [Z Cleanup](#phase-z--cleanup)
5. [Reporting](#5-reporting)

**Order.** A → B → C on the existing instance: those three change nothing
on it. D → E → F → G → Z on the *write target* (rule 1). H on the Cloud
sandbox. I wherever a person can sit at the browser.

## 1. Ground rules

1. **Two targets.** The *existing instance* gets Phases A–C only, which send
   nothing but `GET`s, a sign-in, and one answer to the WebSudo prompt — typed
   once and not retried, because wrong passwords in a row are how an account
   earns a CAPTCHA. Everything that writes runs against the
   *write target*: a throwaway Data Center of the same major version (rule 2),
   or the existing instance only if its owner has said in so many words that
   probe objects may be created and deleted on it. Record which in
   `target.env`.
2. **A throwaway Data Center** is `docker run` of Atlassian's
   `atlassian/jira-software` image at the existing instance's version, with a
   licence a person supplies (H2). Leave *secure administrator sessions* on —
   it is the default, and the thing under test. The container is also where
   the server's own list of web actions is read from (D-00).
3. **Probe objects are named for the run**: `zz-jired-probe-$AP_RUN-…`, and a
   project with the key `ZZP`. A probe creates what it changes and never
   touches anything that was there before it. Phase Z deletes by that prefix
   and lists what it could not.
4. **The instance is a secret.** Hostnames, people, project keys and group
   names stay under `$AP_HOME`, outside the repository. What goes back into
   `docs/` or `tests/fixtures/` is scrubbed to the stand-ins the tree already
   uses (`jira.corp.example`, `jane`, `DC`). Captures (Phase D) hold session
   cookies: they never leave `$AP_HOME`, and Phase Z deletes them.
5. **Secrets never go on a command line.** `curl` reads the password from a
   `0600` netrc file and the token from a `0600` header file.
6. **Record, then judge.** Every response's status, headers and body are kept.
   "Could not tell" is an answer; a guess is not. A probe that cannot run is
   `BLOCKED` with the reason, not `FAIL`.
7. **A web action's path here is a candidate**, from documentation and other
   people's tools written against other versions. Phase D is the authority —
   the installation's own `actions.xml` and JSPs first, a capture of the real
   request second: where they and this file disagree, they are right and the
   difference is a finding.
8. **Slowly.** Data Center rate-limits basic and cookie requests when its
   administrator has said so. A `429` is an answer to record, not an error to
   hammer through.
9. **Reading must not write.** The workflow designer's read endpoint *creates
   a draft* when asked with `draft=true`. On the existing instance it is asked
   without that parameter, or not at all.

## 2. Inputs and human-only steps

| Input | For | Notes |
|---|---|---|
| `BASE`, and the deployment | everything | `https://host[/context]`, no trailing slash |
| An administrator's username and password | Phases B–G | *Jira Administrators* at least; *System Administrators* for XML import (P-32). Say which |
| A personal access token of the same account | Phase B | To compare with basic auth |
| A project key the account administers | Phase C | Read only |
| The Cloud sandbox's URL, email and classic API token | Phase H | The site [SCENARIO-0001-cloud-live-test.md](SCENARIO-0001-cloud-live-test.md) provisions |

| Id | A person does | Unblocks |
|---|---|---|
| H1 | Says whether signing in to the existing instance is SSO, whether its administrators have a password at all, and whether basic auth on API calls is allowed | P-04; whether B runs as written |
| H2 | Supplies a Data Center licence for the throwaway instance — an evaluation licence, or one of the short-lived licences Atlassian publishes for testing — and finishes its setup wizard | every write phase |
| H3 | Phase D: performs each listed action once in the admin screens with the browser's network recording on, and exports a HAR per action | P-32…P-36, P-40, P-41 at full strength |
| H4 | Phase I: signs in, in the window the probe opens | P-60, P-61 |
| H5 | Installs one free app that adds a workflow post function or condition, on the write target | the app half of P-34, and P-62 |

## 3. Run layout and helpers

```
$AP_HOME = ~/jired-admin-probe          (chmod 700, outside the repository)
├── secrets/                            (chmod 700)
│   ├── target.env                      BASE=… API=rest/api/2 PROJECT=… ROLE=existing|write
│   ├── account-name                    the `name` that `myself` answered — what signs in, which is not always what the person types
│   ├── password                        (chmod 600) written by a person, no trailing newline; deleted after the run
│   ├── netrc.admin, login.json, password.form   (chmod 600) built from those two by `ap_credentials`
│   └── pat.header                      (chmod 600) Authorization: Bearer <token>
└── runs/$AP_RUN/                       AP_RUN=$(date -u +%Y%m%dT%H%MZ)
    ├── ap.sh
    ├── jars/                           cookie jars, one per case
    ├── api/<ID>.{status,head,body}     every response
    ├── pages/<ID>.html                 admin pages as fetched
    ├── har/<action>.har                Phase D
    ├── results.tsv                     ID ⇥ ANSWER ⇥ EVIDENCE ⇥ NOTE
    └── findings.md
```

```bash
# ap.sh — helpers for the admin probe. Source from bash.
set -o pipefail
: "${AP_HOME:?}" "${AP_RUN:?}"
AP_ROOT="$AP_HOME/runs/$AP_RUN"
source "$AP_HOME/secrets/target.env"
mkdir -p "$AP_ROOT"/{jars,api,pages,har}

# req ID WHO JAR METHOD PATH [curl args…]
#   WHO: basic | pat | none      JAR: a name, or - for no cookies at all
# Keeps status, headers and body under api/ID.*, and prints the status.
req() {
  local id=$1 who=$2 jar=$3 method=$4 path=$5; shift 5
  local auth=() cj=()
  case $who in
    basic) auth=(--netrc-file "$AP_HOME/secrets/netrc.admin") ;;
    pat)   auth=(-H @"$AP_HOME/secrets/pat.header") ;;
  esac
  [[ $jar != - ]] && cj=(-b "$AP_ROOT/jars/$jar" -c "$AP_ROOT/jars/$jar")
  curl -sS "${auth[@]}" "${cj[@]}" -X "$method" \
       -H 'X-Atlassian-Token: no-check' \
       -D "$AP_ROOT/api/$id.head" -o "$AP_ROOT/api/$id.body" \
       -w '%{http_code}' "$BASE$path" "$@" > "$AP_ROOT/api/$id.status"
  printf '[%s] %s %s → %s\n' "$id" "$method" "$path" "$(cat "$AP_ROOT/api/$id.status")"
}
json() { req "$@" -H 'Accept: application/json' -H 'Content-Type: application/json'; }
page() { local id=$1; req "$@" -L -H 'Accept: text/html'; cp "$AP_ROOT/api/$id.body" "$AP_ROOT/pages/$id.html"; }
body() { cat "$AP_ROOT/api/$1.body"; }

# forms ID — every form on a saved page: its action, then each field's name
# and type. Values are not printed: one of them is the XSRF token.
forms() {
  python3 -I - "$AP_ROOT/pages/$1.html" <<'PY'
import sys
from html.parser import HTMLParser
class P(HTMLParser):
    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form":
            print(f"form action={a.get('action')} method={a.get('method')} id={a.get('id')}")
        elif tag in ("input", "select", "textarea") and a.get("name"):
            print(f"  {a.get('name')}  [{a.get('type', tag)}]")
P().feed(open(sys.argv[1], encoding="utf-8", errors="replace").read())
PY
}
# note ID ANSWER EVIDENCE NOTE
note() { printf '%s\t%s\t%s\t%s\n' "$@" >> "$AP_ROOT/results.tsv"; }

# ap_credentials — netrc.admin and login.json out of secrets/account-name (the
# `name` that `myself` answered; `username` if that file is absent) and
# secrets/password, so the password is typed once, by a person, into one file.
# Prints nothing.
ap_credentials() {
  ( umask 077; python3 -I - "$BASE" "$AP_HOME/secrets" <<'PY'
import json, pathlib, sys, urllib.parse
base, d = sys.argv[1], pathlib.Path(sys.argv[2])
who = d / "account-name"
user = (who if who.exists() else d / "username").read_text().strip()
pw = (d / "password").read_text().rstrip("\r\n")   # an editor's newline is not part of it
(d / "password.form").write_text(pw)                 # the same, for --data-urlencode name@file
host = urllib.parse.urlsplit(base).hostname
q = lambda s: '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'
(d / "netrc.admin").write_text(f"machine {host} login {q(user)} password {q(pw)}\n")
(d / "login.json").write_text(json.dumps({"username": user, "password": pw}))
PY
  )
}

# websudo JAR PAGEID [WHO] — answer the secure-administrator prompt saved as
# pages/PAGEID.html, with the session in JAR (and WHO's header: none | basic). Once: a wrong password repeated
# is how an account earns a CAPTCHA. Every field the form declared goes back
# (its XSRF token among them, which is why the page must have been fetched
# with this same jar), webSudoIsPost=false, and the password from its file.
websudo() {
  local jar=$1 pid=$2 who=${3:-none} cfg="$AP_ROOT/jars/$1.websudo"
  ( umask 077; python3 -I - "$AP_ROOT/pages/$pid.html" > "$cfg" <<'PY'
import sys
from html.parser import HTMLParser
class P(HTMLParser):
    form = None; fields = []; inside = False
    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "form" and "WebSudoAuthenticate" in (a.get("action") or ""):
            P.inside = True; P.form = a.get("action")
        elif P.inside and tag == "input" and a.get("name") and a.get("type") not in ("password", "submit"):
            P.fields.append((a["name"], a.get("value") or ""))
    def handle_endtag(self, tag):
        if tag == "form": P.inside = False
P().feed(open(sys.argv[1], encoding="utf-8", errors="replace").read())
if not P.form: sys.exit("no WebSudo form on that page")
for k, v in P.fields:
    if k == "webSudoIsPost": v = "false"
    print('data-urlencode = "%s=%s"' % (k, v.replace("\\", "\\\\").replace('"', '\\"')))
PY
  ) || { rm -f "$cfg"; return 1; }
  req "B-08-$who" "$who" "$jar" POST /secure/admin/WebSudoAuthenticate.jspa \
      -K "$cfg" --data-urlencode "webSudoPassword@$AP_HOME/secrets/password.form"
  rm -f "$cfg"
}
```

## Phase A — Preflight

| Id | Do | Record |
|---|---|---|
| A-01 | `json A-01 basic - GET /rest/api/2/serverInfo` | version, deployment type, build |
| A-02 | `json A-02 basic - GET '/rest/api/2/mypermissions?permissions=ADMINISTER,SYSTEM_ADMIN'` (drop the query if the server refuses it) | which of the two the account holds |
| A-03 | `json A-03 basic - GET /rest/api/2/myself` | the account's `name` and `key`: whether they differ matters to P-23 |
| A-04 | `page A-04 none - GET /login.jsp` and `forms A-04` | whether there is a password form, or a redirect to an identity provider (P-04) |

## Phase B — Sessions and WebSudo

The matrix that decides T1's cookie policy and what T2 can use (P-01…P-06).
`$G` is each of four admin `GET`s — `/rest/api/2/permissionscheme`,
`/rest/api/2/screens`, `/rest/api/2/workflow`,
`/rest/api/2/application-properties/advanced-settings` — because which
resources are guarded is itself an answer.

| Id | Case | Requests | Record |
|---|---|---|---|
| B-01 | basic, no cookies | `json B-01 basic - GET $G` | status per `$G` |
| B-02 | basic, with a jar | the same `GET` twice with jar `b02`: the first is given a session cookie, the second sends it | status of each; whether the second is `401` and its body names WebSudo |
| B-03 | PAT, no cookies | `json B-03 pat - GET $G` | status |
| B-04 | PAT, with a jar | twice with jar `b04` | status of each |
| B-05 | cookie only | sign in once with jar `b05`: `POST /rest/auth/1/session`, the credentials as JSON read from a file. Where that is refused — on the probed 10.7.4, `403` *two-step verification being enabled* — **no second sign-in endpoint is tried on an instance people work in** (`rest/tsv/…/authenticate` is one for the throwaway instance only); the fallback is the cookie a basic request was given. Then `json B-05 none b05 GET $G` | which sign-in worked (P-04); the status — this is what a browser session sees |
| B-06 | a web page, per credential | `page B-06x {basic,pat,none+b05} … GET /secure/admin/ViewFieldScreens.jspa` | where each lands: the page, the login page, `SessionTimeoutMessage`, or the WebSudo prompt (P-02). `forms` on each |
| B-07 | the WebSudo prompt | `forms` on B-06's prompt | the form's action and field names — expected `/secure/admin/WebSudoAuthenticate.jspa` with `webSudoPassword`, `webSudoDestination`, `webSudoIsPost`, `os_cookie`, `authenticate` (P-03) |
| B-08 | raise WebSudo | post that form with jar `b05`, every declared field sent back, `webSudoIsPost=false`, and the password read from a file (`--data-urlencode name@file`); expect a 302. The action is said to replace the session, so the jar must take the new cookie. Then B-05 and B-06 again | whether both now succeed; which cookie carries it |
| B-09 | let it lapse | repeat B-05 every two minutes without other traffic until refused; `DELETE /rest/auth/1/websudo` and once more | the idle timeout; that release works |
| B-10 | writes | on the write target only: `POST /rest/api/2/group` with a probe name under B-01…B-05's five cases, deleting it after each | whether a write is guarded where a read was not |
| B-11 | jired itself | a workspace on the write target with a basic credential, one grant added to `permission-scheme.toml`, `jired push -vv`; again with a PAT | that M9's push works live — or, if B-02 or B-04 failed, that it fails the same way and on which request |
| B-12 | internal REST, per credential | `GET /rest/workflowDesigner/1.0/workflows?name=…` (no `draft`) under B-01…B-05's cases; `GET /rest/workflowDesigner/1.0/application.wadl` and the same for `/rest/projectconfig/latest/` | P-05: who may read; P-06: whether the modules describe themselves — save the WADLs |

**What the answers mean.** The expectation, from the REST plugin's source, is
that B-01…B-04 all pass and only B-05 is refused until B-08. If B-02 or B-04
is refused instead, REST calls must not carry cookies, and M10.4 splits the
client. B-06 with basic reaches the prompt and B-08 passes: the forms work
with a basic credential. B-06 with a PAT reaches the prompt too: a PAT opens
the pages but cannot raise WebSudo, so it is no better off. Basic is refused
with `403 Basic Authentication has been disabled on this instance`, and the
PAT is bounced: the forms need a session from a browser, and M17 moves up.

## Phase C — Reads

Everything here is a `GET` with whichever case Phase B found to work. Save the
bodies: scrubbed, they become the fixtures and the parser tests.

| Id | Read | Answers |
|---|---|---|
| C-01 | `user?username=…&expand=groups,applicationRoles`; `user/search?username=.`; `group/member?groupname=…`; `groups/picker` | P-20 |
| C-02 | `role`; `role/{id}`; `project/$PROJECT/role`; `project/$PROJECT/role/{id}` | P-20; whether an actor carries a username, a key or both (P-23) |
| C-03 | `permissionscheme?expand=all`; `project/$PROJECT/permissionscheme?expand=all` | how a user holder is spelled (P-23) |
| C-04 | `workflow`; `workflow?workflowName=…` | what the list gives: is there a last-modified to detect a stale file by? |
| C-05 | the workflow's XML: `page C-05 … GET '/secure/admin/workflows/ViewWorkflowXml.jspa?workflowMode=live&workflowName=…'` | P-30: status, content type, whether it is the whole descriptor |
| C-06 | the designer's read, B-12's body for the same workflow (rule 9: no `draft=true`) | P-30, P-31: what it has that the XML lacks (layout, step ids) and lacks that the XML has (rules — said to come as counts only) |
| C-07 | `project/$PROJECT/workflowscheme`; `workflowscheme/{id}`; `workflowscheme/{id}?returnDraftIfExists=true` | the scheme's shape; whether a draft exists |
| C-08 | `screens?expand=…`; `screens/{id}/tabs`; `screens/{id}/tabs/{tab}/fields`; `screens/{id}/availableFields` | the shapes; whether a tab or a field carries a position |
| C-09 | `page … /secure/admin/ViewFieldScreenSchemes.jspa`, `ConfigureFieldScreenScheme.jspa?id=…`, `ViewIssueTypeScreenSchemes.jspa`, `ConfigureIssueTypeScreenScheme.jspa?id=…` | P-41: whether ids, names and mappings can be read out of the HTML reliably — the markup is saved as the parser's test input |
| C-10 | the project's settings pages for screens and for workflows, and the `/rest/…` URLs they name | P-42, and what P-36 will need: these pages have endpoints of their own |

## Phase D — Captures from the admin screens

The authority on what each action is called and what its form sends (rule 7),
in two steps.

**D-00 — the installation's own files.** From the throwaway container, copy
`atlassian-jira/WEB-INF/classes/actions.xml` and the JSPs under
`atlassian-jira/secure/` that the actions below name as their views. For each
candidate in the table at the end of this phase, record: whether the action
exists under that name, the role it requires, and the `name` of every input in
its view. This needs nobody at a browser and settles most of the table.

**D-01… — captures.** For what the files do not settle — anything multi-step,
anything the designer does from JavaScript — a person does the action once on
the write target with network recording on and saves a HAR named for it (H3);
the agent then lists, per HAR, every request that is not a static resource:
method, path, content type, field names (not values), the response status and
where it redirected.

| HAR | Action in the admin screens |
|---|---|
| `status-create` | Statuses → add; and the designer's "add status" with a new name |
| `workflow-draft` | An active workflow → edit (creates the draft) → add a status → add a transition → set its screen → publish, with and without a backup copy |
| `workflow-rule` | A transition → add a condition, a validator, a post function (built-in ones), reorder, delete |
| `workflow-rule-app` | The same with the app's rule (H5) |
| `workflow-import` | Workflows → import from XML |
| `wfscheme-assign` | Project settings → Workflows → switch scheme, through the migration step |
| `wfscheme-publish` | An active scheme → add a workflow → publish, through the migration step |
| `itss-assign` | Project settings → Screens → use a different scheme |

**The candidates.** Paths under `/secure/admin/` unless they start with a
slash. *Confidence* is how well the sources agree for Jira 9–11; none was seen
on 10.7.

| Action | Sends | Confidence |
|---|---|---|
| `WebSudoAuthenticate.jspa` | `webSudoPassword`, `webSudoIsPost=false`, `webSudoDestination` | high |
| `AddFieldScreen.jspa` | `fieldScreenName`, `fieldScreenDescription` | high |
| `EditFieldScreen.jspa`, `CopyFieldScreen.jspa` | `id`, `fieldScreenName`, `fieldScreenDescription` | medium |
| `DeleteFieldScreen.jspa` | `id`, `confirm=true` | high |
| `AddFieldScreenScheme.jspa` | `fieldScreenSchemeName`, `fieldScreenSchemeDescription`, `fieldScreenId` | high |
| `AddFieldScreenSchemeItem.jspa`, `EditFieldScreenSchemeItem.jspa` | `id`, `issueOperationId`, `fieldScreenId` | medium |
| `DeleteFieldScreenScheme.jspa` | `id`, `confirm=true` | high |
| `AddIssueTypeScreenScheme.jspa` | `schemeName`, `schemeDescription`, `fieldScreenSchemeId` | medium |
| `AddIssueTypeScreenScreenSchemeAssociation.jspa` | `id`, `issueTypeId`, `fieldScreenSchemeId` | medium |
| `/secure/project/SelectIssueTypeScreenScheme.jspa` | `projectId`, `schemeId`, `Associate` | high |
| `workflows/ViewWorkflowXml.jspa` (GET) | `workflowMode=live\|draft`, `workflowName` | high |
| `workflows/AddWorkflow.jspa` | `newWorkflowName`, `description` | medium |
| `workflows/CloneWorkflow.jspa` | `workflowName`, `workflowMode`, `newWorkflowName`, `description` | medium |
| `workflows/ImportWorkflowFromXml.jspa` | `name`, `description`, `definition=inline`, `workflowXML`, `Import` | medium |
| `workflows/CreateDraftWorkflow.jspa` | `draftWorkflowName` | low |
| `workflows/PublishDraftWorkflow.jspa` | `workflowName`, `workflowMode=draft`, `enableBackup`, `newWorkflowName`, `Publish` | medium |
| `workflows/DeleteWorkflow.jspa` | `workflowName`, `workflowMode`, `confirmedDelete=true` | high |
| `workflows/AddWorkflowTransitionCondition.jspa`, then `…ConditionParams.jspa`; the same pair for `Validator` and `PostFunction` | `workflowName`, `workflowMode`, `workflowStep`, `workflowTransition`, `count`, `nested`, `type`; then `pluginModuleKey` and the rule's own fields | low |
| `/secure/project/SelectProjectWorkflowSchemeStep2!default.jspa`, then `…Step2.jspa`, a task page to poll, `AcknowledgeTask.jspa` | `projectId`, `schemeId`, `draftMigration`, `mapping_<issueTypeId>_<statusId>`, `Associate`; `taskId`, `destinationURL` | medium |

The designer's endpoints are no longer candidates: the server describes them
(P-06), and `docs/specs/datacenter/10.7.4/…-workflowDesigner-1.0.wadl` is the list —
`getWorkflow`, `addStatus`, `createAndAddStatus`, `updateStatus`,
`removeStatus`, `validateRemoveStatus`, `addTransition`, `addCommonTransition`,
`updateTransition`, `updateTransitionSource`, `updateTransitionTarget`,
`deleteTransition`, the global and looped transition routes, `saveLayout`,
`validateWorkflow`, `publishDraft`, `discardDraft`. The WADL gives methods,
paths and media types (form-encoded for statuses and transitions, JSON for
publish, discard, layout and validation) and no field names: those are what
the `workflow-draft` capture is for.

## Phase E — Users, groups, roles, grants

On the write target. Each row creates what it uses.

| Id | Do | Answers |
|---|---|---|
| E-01 | `POST user` — `name`, `displayName`, `emailAddress`, no password, `notification: false` | the minimal body; what comes back |
| E-02 | `PUT user?username=` — `displayName`; then `emailAddress`; then `name` (a rename); then `{"active": false}`; then `true`; read back after each | P-21, field by field |
| E-03 | group: create, add the user, `group/member`, remove, delete with and without `swapGroup` | the shapes; what delete answers for a group in use |
| E-04 | role: create, rename with `POST` and with `PUT`, default actors add and delete, delete with `swap` | the difference between partial and full update |
| E-05 | project role: `POST project/ZZP/role/{id}` with `{"user": [username]}`, then with the user key; `{"group": […]}`; `DELETE …?user=`; `PUT` with `categorisedActors` | P-23: which spelling is accepted, which is silently ignored |
| E-06 | permission scheme: create (a copy of one read in C-03), rename, grant to `user` by username and by key, to a group, to a role; read back; assign to `ZZP`; delete | P-23 for grants; closes M9's first open detail |
| E-07 | `DELETE user` | what removal answers for a user who is a role member |
| E-08 | if the instance has a read-only directory: E-02's first step against one of its users | P-22: the status and the message |

## Phase F — Screens

| Id | Do | Answers |
|---|---|---|
| F-01 | Create a screen by posting `AddFieldScreen.jspa` as D-00 found it (jar with WebSudo raised; once with the form's own token, once with only the `no-check` header) | P-40: that a form post creates one; whether the header is enough; how the new id is learned (redirect, or re-list) |
| F-02 | On it, by REST: add a tab, rename, add three fields, move one `First` and one `After`, remove one, move the tab, delete the tab | the bodies `moveField` and `addField` take; that order reads back |
| F-03 | Rename and delete the screen through their forms | P-40 |
| F-04 | Screen scheme and issue type screen scheme: create, map, read back through C-09's pages, assign to `ZZP` (replaying `itss-assign`), unassign, delete | P-41 |
| F-05 | Each F-01…F-04 form once more with a PAT, and once with a session whose WebSudo has lapsed | what refusal looks like, so jired can name it |

## Phase G — Workflows

| Id | Do | Answers |
|---|---|---|
| G-01 | Export a workflow with a screen, a property and one of each rule kind (C-05); import it under a probe name; **list the workflows to see whether it exists** — a 200 is reported to mean nothing; export again and diff. Import the same name again | P-32: that import is a create path, and only that; what does not survive it; what a system administrator is needed for |
| G-02 | Create an empty workflow (`AddWorkflow.jspa`); add two statuses and three transitions through the designer's endpoints, once with a PAT and no cookies; read back by XML | P-32, P-33, P-05: the step-by-step path, its bodies, who may use it |
| G-03 | Put the probe workflow in a scheme on `ZZP` so that it is active; create a draft; add a status and a transition; set a transition's screen; publish (`workflows/publishDraft`, and the `PublishDraftWorkflow.jspa` form for its backup option); read back | P-33: the whole edit cycle |
| G-04 | In a draft, try what Jira is said to refuse: remove a status that issues are in, rename a status, add an outgoing transition to a status that had none | what a draft will not do, and how it says so |
| G-05 | Transition properties by REST on the live workflow and on the draft (`workflowMode`) | whether properties need the draft at all |
| G-06 | Add, reorder and delete one built-in condition, validator and post function by replaying `workflow-rule`; then the app's | P-34: whether the forms post cleanly; whether the app's needs its own script |
| G-07 | Create a status by replay; use it in G-02 | P-35 |
| G-08 | Create `ZZP` with `POST project` carrying a `workflowSchemeId`; `PUT project/ZZP` with another; then assignment by replaying `wfscheme-assign` with one issue in a status the new scheme lacks, polling the task to its end | P-37; the migration step's fields; what the last step answers (another tool notes an unexplained 401 there) |
| G-09 | Change the active scheme through the REST draft routes, then publish by replaying `wfscheme-publish` | P-36 |
| G-10 | Two sessions editing the same draft | whether anything detects the second writer |

## Phase H — Cloud

On the sandbox, with the classic token. `api/3` throughout.

| Id | Do | Answers |
|---|---|---|
| H-01 | `POST workflows` for one workflow by name; `GET workflows/capabilities` | P-50: the shape the file format has to hold |
| H-02 | `POST workflows/update/validation`, then `workflows/update`, adding a status and a transition; the same body again with the old `version` | P-50: the write path; the stale answer |
| H-03 | Remove a status issues are in, with and without `statusMappings` | what the server demands |
| H-04 | Screens: create, tab and field edits, screen scheme, issue type screen scheme, assign to a probe project, delete in reverse | P-51; that the experimental routes answer |
| H-05 | Group: create, add and remove by `groupId` and by `groupname`, delete | P-51 |
| H-06 | `POST user` with `emailAddress` and `products`; `DELETE user` | P-51: what an invitation needs; what the caller must be |
| H-07 | Grant to a group by name alone, by `value` alone, by both; read back | P-24: closes M9's second open detail |
| H-08 | H-01, H-04 and H-05 again with a scoped token through the gateway | P-52 |

## Phase I — A session from a browser

| Id | Do | Answers |
|---|---|---|
| I-01 | Start the installed Chrome or Chromium with a fresh profile directory and a debugging port bound to loopback, at `$BASE`'s login page. A person signs in (H4) | that a window can be opened this way on this machine |
| I-02 | Over the debugging port, read all cookies for `$BASE`'s host; write them to a jar | P-60: which cookies make the session |
| I-03 | With that jar and no other credential: Phase B's B-05, B-06 and B-08 (the person passes the WebSudo prompt in the window instead) | P-60: that a browser's session serves T1 and T2 from `curl` |
| I-04 | Close the window; repeat I-03. Then poll every ten minutes | P-61: whether the session outlives the browser, and for how long |
| I-05 | Only if G-06 found a form that cannot be replayed: drive that one form headless over the same port | P-62 |

## Phase Z — Cleanup

Delete, in this order and by the run's prefix: issues in `ZZP`, the project,
workflow schemes, workflows and drafts, statuses, issue type screen schemes,
screen schemes, screens, permission schemes, roles, groups, users. List what
would not delete and why. Delete `har/` and `jars/`. On a throwaway instance,
stopping the container is the cleanup; do the deletes anyway — whether each
object *can* be deleted, and in what order, is an answer the plan needs.

## 5. Reporting

(The 2026-12-02 run, `20261202T1516Z`, wrote its answers straight into
[PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md#answers-so-far) and kept neither file;
a later run starts them.)

`results.tsv` has one line per probe id of [PLAN-0019-instance-administration.md §4](../plans/PLAN-0019-instance-administration.md#4-doubts-and-the-probe-that-settles-each):
the answer in a few words, the step ids that are its evidence, and a note.
`findings.md` holds what the table cannot: every surprise, every difference
between this runbook's candidates and the captures, and — per web action jired
would use — its path, method, fields and the Jira version it was seen on.

Then, in the repository, scrubbed (rule 4):

1. §4 of `PLAN-0019-instance-administration.md` gains an **Answer** column, and every `?` in §2
   becomes R, W, B or —.
2. The responses jired will parse go to `tests/fixtures/` and
   `tests/fixtures/web/<version>/`, with the stand-in names.
3. M10's remaining tasks, and the milestone files for M14's part two and
   M15–M17, are written from the answers — not before.
