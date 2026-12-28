# Instance administration — investigation and plan

What it takes for jired to change the things a Jira administrator changes:
**users, groups, roles, permission schemes, workflows and screens**. This
document says what each deployment's API can and cannot do, how the gaps are
reached, which of those claims are still doubts and how each doubt is settled
against a live instance, and the milestones the work is cut into.

| Part | Where |
|---|---|
| What the APIs offer, per area | [§2](#2-what-the-apis-offer) |
| The three ways to reach a server | [§3](#3-three-ways-to-reach-the-server) |
| The doubts, and the experiment that settles each | [§4](#4-doubts-and-the-probe-that-settles-each), run from [SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md) |
| The design: commands, files, safety, code | [§5](#5-the-design) |
| Milestones M10–M17 | [§6](#6-milestones) |
| Decisions that are the user's | [§7](#7-decisions-that-need-confirming) |

## Status

**The REST-only half is built; the rest waits on the probe.** M11–M13
shipped in 0.44.0, and M14's part one with M10.5 and M10.7 in 0.45.0. The investigation is done from the two
API descriptions and from what Atlassian and others have published. The
probe's read phases have been run against a live Data Center 10.7.4 with a
personal access token and then with the account's password ([Answers so
far](#answers-so-far)). The second found that this instance keeps no web
session for a stored credential, so the admin screens' forms need a browser
session (M17) here; every write is still a doubt. What needed no further
answer has been built from its own task list (now in
[README.md](README.md)); M15–M17, M14's part two and M10.6 seen live
wait in [../backlog/](../backlog/README.md). **[PLAN-0021-administration-handoff.md](PLAN-0021-administration-handoff.md)
says where it stands and how to resume.**

## 1. How this was investigated

| Source | What it settles | What it cannot |
|---|---|---|
| The vendored WADL, `docs/specs/datacenter/10.7.4/` (394 methods) | Which REST routes a Data Center 10.7.4 serves: authoritative, and already what `tests/dc_spec_contract.rs` checks jired against | Payloads (the WADL has none), and anything that is not REST |
| Atlassian's published OpenAPI for Cloud (`cloud::PUBLISHED_OPENAPI`, read 2026-12-02: 433 paths) | Which REST operations Cloud offers, their bodies, the permission each needs, which are deprecated or experimental | Whether the site behaves as described: jired's one live Cloud campaign (2026-12-01) exercised no administration route (M7) |
| Atlassian's documentation and tickets, the REST plugin's published source, and other people's tools that drive the admin screens ([Sources](#sources)) | Which gaps Atlassian itself confirms; candidate web actions and internal endpoints, with their fields; how WebSudo decides | Whether any of it holds on this version: the pages are unversioned and undocumented, the tools were written against Jira 7–9 and 11, and nothing was run. Each is a doubt until the probe has seen it |
| M9 (`permission-scheme.toml`, 0.42.0) | The pattern: a file pulled with the project, a set merge, a validated push that re-reads | Its own two unverified wire details, which the probe now covers too |

Marks used below: **R** public REST, in the description · **W** a web action or
internal endpoint, over plain HTTP · **B** only a real browser · **O** another
API with another credential · **—** not possible · **?** unknown, with the
probe that answers it.

## 2. What the APIs offer

### The short answer

| Area | Data Center 10.7.4 | Cloud |
|---|---|---|
| Users | **R** everything: create, edit, deactivate, remove, password, application access | **R** invite and remove only. Editing or deactivating an account is **O**: Atlassian's organization API, an organization admin key |
| Groups | **R** create, delete, members | **R** the same, addressed by group id |
| Roles | **R** definitions, default members, members per project | **R** the same |
| Permission schemes | **R** everything (grants shipped in M9) | **R** everything |
| Workflow schemes | **R** create and edit; publishing a draft and assigning a scheme to a project are **W** | **R** everything |
| Workflows | **R** list and transition properties only. Reading a workflow's content, creating, editing and deleting are **W**; statuses cannot be created over REST either | **R** everything: read, create, update with a validation call and a version to detect a stale write |
| Screens | **R** tabs and fields of a screen that exists. Creating, renaming and deleting a screen, and every screen scheme and issue type screen scheme — *reading them included* — are **W** | **R** everything (create and delete are marked experimental) |
| Issue layout (Cloud's new issue view) | not a thing | **—** no public API; **B** if ever |

So: **Cloud needs no browser for anything asked here.** Its one gap is
editing and deactivating accounts, which is a different API, not a missing one.
**Data Center needs a second transport** for workflows and for everything about
screens above the tab: there is no REST route, and the WADL is the proof.
Everything found so far says that transport can be plain HTTP — forms for
screens, the designer's own endpoints for workflows — and that a browser is
needed only to sign in where no stored credential can. Confirming that is the
main thing the probe is for (§3, §4).

### Users

| Operation | Data Center (WADL method id) | Cloud (operationId) |
|---|---|---|
| Show, search | `getUser`, `findUsers`, `findUsersForPicker` | `getUser`, `findUsers`, `getAllUsers`, `getUserGroups` |
| Create | `createUser` — `POST user` | `createUser` — an invitation: `emailAddress` and `products` are required, the caller must be an organization admin, and the description calls it "retained for legacy compatibility" |
| Rename, email, display name | `updateUser` — `PUT user?username=` | **O** — the account is Atlassian's, not the site's; only managed accounts, through the organization API |
| Deactivate, reactivate | `updateUser` with `active` — documented since 8.3 (JRASERVER-37294); the WADL shows the route, not the field — **?** P-21 | **O** |
| Remove | `removeUser` | `removeUser` — off the site; the Atlassian account stays |
| Password | `changeUserPassword`, `getPasswordPolicy` | **—** |
| Application access | `addUserToApplication`, `removeUserFromApplication` | `products` at invitation; group membership afterwards |
| Anonymize | `scheduleUserAnonymization` and friends | **—** |

Users that live in a read-only external directory (LDAP, Crowd) cannot be
changed through Jira at all; what the server answers when asked is P-22.

Cloud's **O**, from Atlassian's documentation and not tried: accounts are
edited through `api.atlassian.com` — `users/{accountId}/manage/lifecycle/disable`
and `enable`, `manage/profile`, `manage/email`, and the organization API's
`admin/v2/orgs/{org}/directories/{dir}/users/{accountId}/suspend` and
`restore` — for *managed* accounts only, with an organization admin's API key
as a bearer token. The email and API token jired signs in with are refused
there. It is a second host, a second credential and a second kind of
administrator, which is why §7 leaves it out.

### Groups

| Operation | Data Center | Cloud |
|---|---|---|
| Find | `findGroups` (already used by M9) | `findGroups`, `bulkGetGroups` |
| Members | `getUsersFromGroup` (paged) | `getUsersFromGroup` |
| Create, delete | `createGroup`, `removeGroup` (`swapGroup` moves what the group was used for) | `createGroup`, `removeGroup` (`swapGroupId`) |
| Add, remove a member | `addUserToGroup`, `removeUserFromGroup` | the same; `groupId` is recommended over `groupname` |
| Rename | **—** | **—** in this API |

### Roles

| Operation | Data Center | Cloud |
|---|---|---|
| List, show | `getProjectRoles` (both the global and the per-project one), `getProjectRolesById` | `getAllProjectRoles`, `getProjectRoleDetails` |
| Create, rename, delete | `createProjectRole`, `partialUpdateProjectRole`, `fullyUpdateProjectRole`, `deleteProjectRole` (`swap`) | the same ids |
| Default members | `getProjectRoleActorsForRole`, `addProjectRoleActorsToRole`, `deleteProjectRoleActorsFromRole` | the same |
| Members in a project | `getProjectRole`, `addActorUsers`, `setActors`, `deleteActor` | the same; groups by `groupId` |

Doubt: whether Data Center's `addActorUsers` names a user by username or by
user key (P-23) — the same question M9 left open for grants.

### Permission schemes

M9 reads the scheme a project uses and sends grants and revokes. What is left
is all in both descriptions: `getPermissionSchemes`, `createPermissionScheme`,
`updatePermissionScheme` (name, description), `deletePermissionScheme`,
`assignPermissionScheme` (`PUT project/{key}/permissionscheme`). No gap.

### Workflows

| Operation | Data Center | Cloud |
|---|---|---|
| List | `getAllWorkflows` — name, description, step count, default, last modified | `searchWorkflows` |
| Read one whole | **W** two reads that complete each other: the XML the admin screen exports (`ViewWorkflowXml.jspa` — everything, rules included) and the designer's endpoint (`workflowDesigner/1.0/workflows?name=` — statuses, transitions, layout; rules only as counts) — **?** P-30, P-31 | `readWorkflows` (`POST workflows`) |
| Create | **W** an empty one (`AddWorkflow.jspa`), a copy (`CloneWorkflow.jspa`), or from XML (`ImportWorkflowFromXml.jspa`: system administrators only, and it only creates — a name that exists is refused) — **?** P-32 | `createWorkflows`, `validateCreateWorkflows` |
| Statuses and transitions | **W** the designer's endpoints, on a draft when the workflow is active, then `publishDraft` — **?** P-33 | `updateWorkflows`, `validateUpdateWorkflows`; the `version` it carries makes a stale write detectable |
| Conditions, validators, post functions | **W**, two forms per rule, and the second form's fields are each rule's own; an app's rule may need **B** — **?** P-34 | part of `updateWorkflows` (`ruleKey` + `parameters`); `workflowCapabilities` lists what a workflow may hold |
| Transition properties | **R** `getProperties`, `createProperty`, `updateProperty`, `deleteProperty` | part of `updateWorkflows` |
| Delete | **W** `DeleteWorkflow.jspa` | `deleteInactiveWorkflow` |
| Create or edit a status | **W** — the WADL has `getStatuses` and nothing that writes; the designer creates one inline — **?** P-35 | `createStatuses`, `updateStatuses`, `deleteStatusesById` |
| Workflow scheme: create, edit, map | **R** `createScheme`, `update`, `setIssueType`, `updateWorkflowMapping`, drafts | **R** the same, and `updateSchemes` (no draft, migrates issues itself) |
| Publish a scheme's draft | **W** the migration wizard — the WADL has every draft route but a publish, and Atlassian's own ticket for one (JRASERVER-78878) is open — **?** P-36 | `publishDraftWorkflowScheme` |
| Give a project a scheme | **W** the same wizard. `createProject` takes a `workflowSchemeId`; `updateProject` is documented not to — **?** P-37 | `assignSchemeToProject` (empty project), `switchWorkflowSchemeForProject` (experimental, with status mappings) |

An *inactive* workflow or scheme is edited in place; drafts and publishing are
only for one that projects are using. Atlassian's tracker confirms the gaps
rather than promising to close them: JRASERVER-72908, -41356, -70869 and
-72200 ask for workflow REST and are open.

### Screens

| Operation | Data Center | Cloud |
|---|---|---|
| List screens | `getAllScreens` | `getScreens` |
| Tabs: list, add, rename, delete, move | `getAllTabs`, `addTab`, `renameTab`, `deleteTab`, `moveTab` | the same |
| Fields on a tab: list, add, remove, move | `getAllFields`, `addField`, `removeField`, `moveField`; `getFieldsToAdd` | the same |
| Create, rename, delete a screen | **W** `AddFieldScreen.jspa`, `EditFieldScreen.jspa`, `DeleteFieldScreen.jspa` — **?** P-40 | `createScreen`, `updateScreen`, `deleteScreen` |
| Screen schemes (operation → screen) | **W** `AddFieldScreenScheme.jspa`, `AddFieldScreenSchemeItem.jspa`, …; reading is parsing the list pages — **?** P-41 | `getScreenSchemes`, `createScreenScheme`, `updateScreenScheme`, `deleteScreenScheme` |
| Issue type screen schemes | **W** `AddIssueTypeScreenScheme.jspa`, `AddIssueTypeScreenScreenSchemeAssociation.jspa`, …; reading likewise — **?** P-41 | `getIssueTypeScreenSchemes`, `…Mappings`, create, update, delete |
| Which screens a project uses | **W** — nothing in the WADL says — **?** P-42 | `getIssueTypeScreenSchemeProjectAssociations` |
| Give a project an issue type screen scheme | **W** `SelectIssueTypeScreenScheme.jspa` | `assignIssueTypeScreenSchemeToProject` |

All of these are plain server-rendered forms with a handful of fields, which
is the good news of the investigation: screens need no browser. The tickets
asking for REST (JRASERVER-69969, -72228, -61574) are open.

"Screen layout" is read here as the classic screen: which fields, in which
order, on which tab. Two neighbours are **not** in this plan: field
configurations (required, hidden — no REST on Data Center, deprecated on
Cloud), and Cloud's *issue layout* for the new issue view, which the OpenAPI
document does not mention at all: the request for an API, JRACLOUD-74697, has
been open since 2020, and the page uses an internal endpoint.

### What Cloud asks of the caller

From the OpenAPI document and Atlassian's documentation; P-50…P-52 try them.

- Every operation above accepts the email and classic API token jired already
  uses, from an account that administers Jira; groups, and removing a user,
  need a *site* administrator, and inviting one an *organization* admin.
- API tokens now expire: at most a year after they are made. An admin command
  that fails with 401 says so rather than "wrong password".
- A *scoped* token works only through the `api.atlassian.com/ex/jira/{cloudId}`
  gateway, which jired does not speak yet (M7.9), and reports of what such a
  token may administer disagree (P-52).
- `updateWorkflows` wants the whole workflow back with the `version` it was
  read at, names a transition's sources as `links`, and takes status mappings
  for issues a removed status would strand. `workflow/search` is deprecated:
  `searchWorkflows` and `readWorkflows` are the ones to use.
- Team-managed projects have no screens or schemes to administer; their
  workflows and statuses are reachable through the same workflow calls, scoped
  to the project. They stay out of this plan (§8).

## 3. Three ways to reach the server

Every operation uses the first of these that can do it.

### T1 — the REST API

What jired uses today: a route in the table (`src/api/datacenter/routes.rs`,
`src/api/cloud.rs`), checked against the server's own description, a planned
`Call` that a dry run prints and every client sends, a fixture client for the
tests. Works with every credential jired has.

Data Center guards administration with *secure administrator sessions*
(WebSudo), and what that does to a REST call depends on the credential. From
the REST plugin's source, which the probe has to confirm on 10.7.4 (P-01):

| Credential | An admin REST call |
|---|---|
| Basic auth | Let through: the check looks for the `Authorization: Basic` header, and a session cookie beside it changes nothing |
| Personal access token | Let through since Jira 8.20.9 / 9.1 (before that, 401: JRASERVER-72209) |
| A session cookie alone | `401` unless the session has raised WebSudo, which lapses ten minutes after its last use |

So jired's cookie jar, kept for every request since the Move wizard needed
one, should be harmless to M9's grant calls — *should*: P-01 is the first
experiment because if the source is read wrong, every admin call fails on the
second request of a run. The row that matters for the design is the last one:
a session borrowed from a browser (M17) can administer only while its WebSudo
is fresh.

Two changes in recent versions narrow which credentials exist at all. Since
Jira 10.2 signing in over `rest/auth/1/session` is refused in favour of a
two-step sign-in route, and Jira 11 ships with basic auth on API calls *off*
unless an administrator allows it. An instance like that leaves a PAT — which
is exactly the credential that may not open the admin screens (P-02, P-04).

### T2 — what the admin screens themselves use, over plain HTTP

Two kinds of thing sit behind the admin screens, and jired treats them
differently.

**Internal REST** — the endpoints the workflow designer and the project
settings pages call (`/rest/workflowDesigner/1.0/…`, `/rest/projectconfig/…`).
They are REST in everything but the promise: JSON or form bodies, the same
authentication as T1, and readable with a PAT and no WebSudo (seen; writing is
P-05's other half). The server describes them as it describes its public
modules, and both descriptions are vendored beside the others in
`docs/specs/datacenter/10.7.4/` — 31 methods for the workflow designer, 14 for the
project settings — so their routes join the route table and the contract test
like any other route, under the version they were recorded from.

**Web actions** — server-rendered forms under `/secure/admin/*.jspa` and
`/secure/project/*.jspa`. jired already drives one such form, Data Center's
Move wizard (`src/api/datacenter/wizard.rs`), with the rules that made it
survivable:

- the form is **read, not assumed**: jired sends back what the page declared,
  with its own answer filled in. (A web action also accepts the
  `X-Atlassian-Token: no-check` header jired already sends in place of the
  page's token, so a single-step action can be posted without fetching its
  form first; the multi-step ones — publishing, migrating — cannot.)
- a 200 is **never taken on trust**: the result is read back, through REST
  wherever REST can see it, and a write that did not land is exit 10. An XML
  import is reported to answer 200 having imported nothing;
- a page that is not the expected form is refused by name, not walked into.

Web actions need a **web session with WebSudo raised**. The session comes from
basic auth or a cookie (`AuthKind::opens_web_session`). A PAT does open the
pages on 10.7.4 — it reaches the WebSudo prompt rather than the
session-timeout page jired saw on an earlier server — but it stops there: it
has no password to answer with, and its session does not outlive the request
(P-02). The *project settings* pages are the exception: they ask for project
administration, not WebSudo, and open with a PAT. WebSudo is raised by posting the
account's password to `WebSudoAuthenticate.jspa`, which is what Atlassian's own
workaround script does. jired holds that password for a basic credential. An
account that signs in through SSO and has no password in Jira's directory
cannot raise WebSudo at all, in a browser or out of one (JRASERVER-69311):
such an instance either has WebSudo off or gives its administrators a
password.

The authority on which actions exist and what each form sends is the server's
own files — `WEB-INF/classes/actions.xml` and the JSPs beside it — which the
probe reads out of a throwaway installation of the same version, before it
believes any path in this document.

### T3 — a real browser

For what T2 cannot do. There are two different jobs, and only the first is
likely to be needed:

1. **Getting a session.** Where basic auth is switched off, or signing in
   takes a second factor, no stored credential opens a web session. jired
   starts a browser *window*, the person signs in (and passes the WebSudo
   prompt) themselves, and jired takes the session cookies from it — becoming
   the `cookie` credential it already has. Everything after that is T1 and
   T2, for as long as the session's WebSudo lasts. The browser is a login screen, not
   a robot.
2. **Driving a page** that only works with its own JavaScript: a workflow rule
   whose configuration form belongs to an app, should P-34 find one. Headless,
   scripted, and the last resort: it is the slowest and most fragile transport,
   and the one that cannot run in the test suite.

Mechanism: the Chrome DevTools Protocol against a Chrome or Chromium that is
already installed — no driver binary, nothing downloaded — behind a cargo
feature so that a build without it stays as small as today's. Job 1 is five
protocol messages (start, attach, navigate, wait, read cookies), which is small
enough to speak directly over a websocket rather than through a browser
automation crate; job 2, if it is ever built, is where `chromiumoxide` (tokio,
no driver, MIT/Apache) would earn its weight. WebDriver crates need a driver
binary beside the browser, and Playwright brings Node: neither fits a single
binary.

On **Cloud**, T2 and T3 are deliberately unused. An API token cannot open a
browser session; the UI is a JavaScript application over internal endpoints;
Atlassian's acceptable use policy forbids reaching the service "by any means
other than our publicly supported interfaces"; and the REST API covers what
was asked. The issue layout is the one thing only the UI can do, and it stays
undone rather than done that way.

### What a dry run shows

A T1 step prints as it does today (`method`, `path`, `body`). A T2 step prints
the action and the form fields it will post, marked `web`, so the plan says
plainly which steps go through a page. A T3 step names the page and the
change. Nothing is sent by any of them under `--dry-run`.

## 4. Doubts, and the probe that settles each

Run from [SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md). *Read* probes change nothing and can
run against any instance; *write* probes create and delete objects named
`zz-jired-probe-…` and are meant for a disposable instance.

| Id | The doubt | How it is settled | What it decides |
|---|---|---|---|
| P-01 | Does WebSudo refuse an admin REST call, per credential, with and without a session cookie? *Expected: only a cookie-only session is refused* | The same `GET` and `POST` under basic, PAT and cookie credentials, with and without a cookie jar | Whether T1 must stop sending cookies; whether M9 works live |
| P-02 | Can a PAT, a basic credential, a cookie open `/secure/admin/…`? *Expected: basic and cookie yes; PAT contested* | `GET` an admin page under each | Which credentials T2's forms accept; whether `opens_web_session` is still right |
| P-03 | Can WebSudo be raised over HTTP, and with what fields? *Expected: yes — `webSudoPassword`, `webSudoIsPost=false`, a 302* | Read the prompt's form, post it, ask for the page again | Whether T2's forms work without a browser when WebSudo is on |
| P-04 | Is basic auth allowed on this instance — on REST and on the pages — and how does one sign in on 10.2+? | One basic-auth request to each; the login page; `rest/auth/1/session` and the two-step route | Whether M17 comes first |
| P-05 | Do the internal REST endpoints answer a PAT, and without WebSudo? *Expected, from one report: yes* | The designer's read under each credential; on the write target, one write | Whether Data Center workflows need a web session at all |
| P-06 | Does the server describe its internal REST modules? | `GET …/rest/workflowDesigner/1.0/application.wadl`, and the project settings module's | Whether those routes can be vendored and contract-tested like the public ones |
| P-20 | Users, groups, roles: the payload shapes | Read each, save scrubbed | Parsers and fixtures |
| P-21 | Does `PUT user` take `active`, and a rename? *Expected: yes, since 8.3* | Create a probe user, toggle, read back | `jired user deactivate` and `edit` on Data Center |
| P-22 | What does a read-only directory answer? | The same write against a directory user, if there is one | The error jired shows |
| P-23 | Project role members and grants: username or user key? | Add by each, read back | The wire form; M9's first unverified detail |
| P-24 | Cloud: does a group grant want `value` (the id)? | Grant by name, by id, read back | M9's second unverified detail |
| P-30 | Where does a Data Center workflow's content come from? *Expected: the XML for everything, the designer's read for layout* | Export XML; ask the designer endpoint — **without `draft=true`, which creates a draft**; compare with the UI | The read path, and how much of a workflow jired can see |
| P-31 | Is everything in the XML also reachable piecewise? | Compare the two reads on a workflow with rules, screens, properties | Whether a file can round-trip |
| P-32 | Creating a workflow: XML import, or step by step? *Expected: import creates only, needs a system administrator, and its 200 proves nothing* | Both, on a probe workflow | The create path |
| P-33 | Editing an active workflow: draft, change, publish — through the designer's endpoints (`workflows/statuses`, `workflows/transitions`, `workflows/publishDraft`) | Create a draft, add a status and a transition, publish, read back | The edit path; what a draft refuses |
| P-34 | Rules: can a condition, validator, post function be added by form post? *Expected: built-in ones yes, in two posts; an app's has fields of its own* | One built-in of each; one from an app if any is installed | T2 or T3 for rules, or read-only rules |
| P-35 | Creating a status | The form, or the designer's inline create | Whether new statuses are in scope |
| P-36 | Publishing a workflow scheme's draft, with issues to migrate | The wizard, on a probe project with one issue | Whether scheme changes on a live project are in scope |
| P-37 | Does `PUT project` take a workflow scheme? *Expected: no; only `POST project` does* | Try it on a probe project | T1 or T2 for assignment |
| P-40 | Creating, renaming, deleting a screen | The three forms | T2 for screens |
| P-41 | Reading and writing screen schemes and issue type screen schemes | Parse the list pages; create one of each; map; delete | Whether the project's screen wiring can be a file |
| P-42 | Which screens a project uses | The project settings page or its endpoint | The read path for `admin/screens/` |
| P-50 | Cloud: read and update a workflow; a stale version | `readWorkflows`, `validateUpdateWorkflows`, `updateWorkflows` twice | The Cloud write path; stale detection |
| P-51 | Cloud: screens, schemes, groups by id, invite, remove | One of each | Fixtures; the experimental routes |
| P-52 | Cloud: do admin calls work with a scoped token? | The same calls through the gateway | Feeds M7.9 |
| P-60 | Can jired take a session out of a browser window? | Start Chromium with a debugging port, sign in by hand, read the cookies, use them for T1 and T2 | M17's whole premise |
| P-61 | How long does that session, and its WebSudo, last? | Poll until refused | How jired tells the user to sign in again |
| P-62 | Can a headless browser post an admin form T2 could not? | Only if P-34 found one | Whether job 2 of T3 is built at all |

### Answers so far

2026-12-02, Phases A–C of the runbook, **personal access token only**, read
requests only, against a Data Center 10.7.4 whose public WADL is byte for byte
the vendored one. The account holds *Administer Jira* and *System
Administrators*.

| Id | Answer |
|---|---|
| P-01 | **PAT: not refused.** Five admin resources (`permissionscheme`, `screens`, `workflow`, `application-properties/advanced-settings`, `role`) answer 200 with no cookies, and 200 again on a second request carrying the session cookie the first was given. That cookie alone, without the token, is 401: a PAT's session ends with its request. *Open:* basic auth; writes |
| P-02 | **A PAT opens the admin pages and is stopped at WebSudo.** `ViewFieldScreens.jspa`, `ViewFieldScreenSchemes.jspa`, `ViewIssueTypeScreenSchemes.jspa`, `ViewWorkflowXml.jspa` and `SelectIssueTypeScreenScheme!default.jspa` all answer 200 with the *Administrator Access* page. No credential at all is redirected to `login.jsp`. `/plugins/servlet/project-config/{KEY}/screens` opens with the PAT and no prompt. *Open:* basic auth |
| P-03 | The prompt's form, as served: action `/secure/admin/WebSudoAuthenticate.jspa`, fields `webSudoPassword`, `webSudoDestination`, `webSudoIsPost`, `atl_token`. *Open:* raising it |
| P-04 | *Open.* The login page carries no password form in its HTML (it is drawn by script), and an anonymous REST call is offered `WWW-Authenticate: OAuth` only |
| P-05 | **Reading: yes.** `GET rest/workflowDesigner/1.0/workflows?name=` answers a PAT, without WebSudo, and with `isDraft: false` — no draft was made. *Open:* writing |
| P-06 | **Yes.** `rest/workflowDesigner/1.0/application.wadl` (31 methods) and `rest/projectconfig/1/application.wadl` (14), now vendored |
| P-20 | Shapes recorded for `user` (with `groups`, `applicationRoles`), `user/search`, `groups/picker`, `group/member`, `role`, `project/{key}/role/{id}`. Fixtures are written from them in M10.3 |
| P-23 | **Read side: the two differ.** A user *grant* has `parameter` = the user key (`JIRAUSER…`), with `user: {name, key, …}` expanded — as M9 assumed. A user *role actor* has `name` = the username and no key at all. *Open:* which one each write accepts |
| P-30 | The designer's read gives every status (`id`, `statusId`, `stepId`, `name`, `statusCategory`, position), every transition (`actionId`, `sourceId`, `targetId`, `globalTransition`, `loopedTransition`, `initial`), `updatedDate` in epoch milliseconds, and what the account may do to the workflow. The XML export is behind WebSudo. `workflow?workflowName=` adds `lastModifiedDate` — as text in the server's locale, useless to compare — and `lastModifiedUser` |
| P-31 | **Rules are not in the designer's read**: each transition carries counts of its conditions, validators, post functions and properties, and links to the pages that show them. Their content needs the XML, hence WebSudo, hence a password |
| P-41 | `screens?expand=fieldScreenSchemes,fieldScreenWorkflows,deletable,fieldScreenTabs` gives, per screen, the screen schemes and workflows that use it and whether it can be deleted — REST, PAT. The mapping the other way (which *operation* a scheme gives a screen) is on pages behind WebSudo. `screens` wants `startAt` and `maxResults` together or not at all, and answers a bare array without them and a page object with them |
| P-42 | **Readable with a PAT.** The project settings screens page carries the whole wiring in its markup — the issue type screen scheme, each screen scheme with its issue types, each operation with its screen's id and name. `rest/projectconfig/1/issuetype/{project}/{issuetype}/fields` gives the view screen and the projects it is shared with; `…/workflow` and `workflowscheme/{projectKey}` do the same for workflows |

What that changes:

- **Reading needs no password.** A project's roles, permission scheme,
  workflow scheme, workflows (without their rules) and screen wiring are all
  within a PAT's reach. M12, M13, M15's Data Center read and M14's read can be
  built on the credential most Data Center users already have.
- **Rules need the password**, once, to read. A workflow file written with a
  PAT says how many rules each transition has and that jired could not read
  them; it does not pretend they are not there.
- **"Shared with" comes for free** from the project settings endpoints, which
  is the blast-radius line every admin file wants in its header.
- **`opens_web_session` describes an older server.** On 10.7.4 a PAT reaches
  the pages; what it lacks is WebSudo. The refusal stays, its reason changes
  (M10.6).

**The same day, with the account's password** — `GET`s, one refused sign-in,
and one answer to the WebSudo prompt:

| Id | Answer |
|---|---|
| P-01 | **Basic: not refused either.** The four admin resources answer 200 with no cookies, and 200 again with the cookie an earlier answer set. REST's WebSudo check lets a request through on its `Authorization` header, whatever cookies ride along — as the plugin's source said. **M10.4 is struck** |
| P-01 | **Neither credential leaves a session behind.** Every basic-auth answer, REST or page, sets a *new* `JSESSIONID`, and that cookie sent back alone is anonymous: 401 on REST, the login page on a web action. Basic behaves here exactly as a PAT does: authenticated per request, stateless |
| P-02 | **Basic reaches the admin pages and is stopped at the same prompt** as a PAT |
| P-03 | **The prompt takes the password** — every declared field sent back, `webSudoIsPost=false`, `webSudoPassword`: `302` to the destination, `X-Atlassian-WebSudo: Has-Authentication`, a new `JSESSIONID`. **And it is lost at once**: the next request, with the same basic header and that cookie, is given yet another session and the prompt again. The elevation lives in a session the server does not keep for this kind of credential |
| P-04 | **A password alone opens no web session on this instance.** `POST rest/auth/1/session` answers `403 The request was rejected due to two-step verification being enabled on your instance`. (`rest/tsv/…/authenticate` was not tried: it is a second sign-in, and it would ask for a second factor.) |
| P-30, P-41 | **Still unread**: the XML export and the screen scheme pages are behind the prompt, and nothing jired can store gets past it here |

What *that* changes:

- **On an instance like this one, the admin screens' forms (T2 behind
  WebSudo) cannot be reached with any stored credential** — not a PAT, not a
  password. They need a session a person opened in a browser, second factor
  and all. That is the case §6 planned for: **M17 moves up**, ahead of
  everything that needs those forms (M14's part two, M15's rules, M16's form
  half).
- **Why**, as far as it can be told from outside: two-step verification is on,
  and with it the server appears to treat header credentials as API calls that
  never become a web session. *Inferred, not shown*: an instance without it
  may well keep the session, as older Jiras did — which is the one case where
  M10.6's handshake with a basic credential would work. So M10.6 must tell the
  two apart rather than assume either: answer the prompt once, repeat the
  request, and if the prompt is back after a `302`, say that this server keeps
  no session for the credential and name `jired init --auth browser`.
- **Everything on public REST is untouched by this**: M11, M12, M13 and M14's
  part one need neither a session nor WebSudo, with either credential.
- **The Move wizard is probably broken here with a basic credential.** It
  carries state from step to step in exactly the session this server does not
  keep; `opens_web_session` says a basic credential has one. Not tried (it
  would move an issue). M10.7's doctor check should say whether the server
  kept the session between two requests, so the wizard's refusal can be honest
  before it starts.
- **Still to do on this instance:** nothing more with stored credentials.
  With a browser session (M17's probe, Phase I): raise WebSudo there, then the
  XML export (P-30) and the screen scheme pages (P-41). **Still to do on a
  write target:** everything that writes, above all whether the designer's
  write routes and the public admin `POST`s pass a PAT.

## 5. The design

### Two shapes

The six areas are two kinds of thing, and jired already has a shape for each.

**Directory objects — users, groups, role definitions, schemes as objects —
are commands.** They belong to the instance, not to a project; there can be
tens of thousands of them; and what an administrator does to one is a verb:
invite, deactivate, add to a group. They follow `jired filter` and `jired
release`: a plural that lists, a singular with sub-commands, every write with
`-n/--dry-run` that prints the exact calls, a confirmation before anything
destructive, a `--json` document with a schema.

**Project configuration — who holds a role here, which screens and workflows
this project uses and what is in them — is files**, pulled and pushed with the
project, as `permission-scheme.toml` is. This is what "Jira as files" means for
an administrator: the configuration can be read, diffed, reviewed and kept in
git, and an agent can change it without a browser.

### Commands (M11–M13)

```
jired user show USER
jired user find TEXT
jired user create --email E --name N [--username U] [--group G]…
jired user edit USER [--name N] [--email E] [--username U]
jired user deactivate USER · jired user activate USER
jired user remove USER

jired groups [TEXT]
jired group show GROUP
jired group create NAME
jired group delete GROUP [--swap GROUP]
jired group add GROUP USERS… · jired group remove GROUP USERS…

jired roles
jired role create NAME [--description T]
jired role edit ROLE [--name N] [--description T]
jired role delete ROLE [--swap ROLE]

jired permission-schemes
jired permission-scheme show SCHEME
jired permission-scheme create NAME [--copy-of SCHEME]
jired permission-scheme edit SCHEME [--name N] [--description T]
jired permission-scheme assign SCHEME [--project KEY]
jired permission-scheme delete SCHEME
```

`jired users` stays what it is, the offline list of people the workspace
mentions; `jired user find` is the one that asks the server. A user is named
the way a file names one — a username on Data Center, an account id on Cloud,
or the mention form `jired users` prints.

A password is never taken on a command line. A new Data Center user is created
without one and told by Jira's own mail to set it; `jired user password` is not
planned.

### Files (M12, M14–M16)

```
<workspace>/
├── DC-77 Fix login flow.md …
├── permission-scheme.toml         M9, stays where it is
└── admin/
    ├── roles.toml                 who holds each project role in this project
    ├── screens/
    │   ├── scheme.toml            issue type → screen scheme → create/edit/view → screen
    │   └── <id> <screen name>.toml  tabs, and the fields on each, in order
    └── workflows/
        ├── scheme.toml            issue type → workflow
        └── <workflow name>.toml   statuses, transitions, their screens, properties, rules
```

Sketches, to be settled when each milestone is written — not formats yet:

```toml
# admin/roles.toml — the same holder spellings as permission-scheme.toml
[roles]
Administrators = ["group:jira-administrators", "user:jane"]
Developers = ["group:dc-ops"]
Users = []
```

```toml
# admin/screens/1 DC Default Issue Screen.toml
[screen]
id = "10100"
name = "DC Default Issue Screen"

[[tab]]
id = "10200"
name = "Field Tab"
fields = [
    "summary",            # Summary
    "issuetype",          # Issue Type
    "customfield_10100",  # Story Points
]
```

```toml
# admin/workflows/DC Workflow.toml
[workflow]
name = "DC Workflow"

[[status]]
name = "In Review"
category = "indeterminate"

[[transition]]
name = "Send for review"
from = ["In Progress"]
to = "In Review"
screen = "DC Review Screen"
# properties and rules follow, each rule carried as the server spells it
```

The rules that hold for all of them, taken from M9:

- **Written by pull, sent by push**, and only when the scope is the whole
  project or the file is named: `jired push admin/roles.toml`. Never from
  another command's `--push`, never with `--resume`.
- **Opt-in.** `admin.sync = ["roles", "screens", "workflows"]`, empty by
  default. Most accounts are not administrators, and on Data Center the
  screens and workflows are read through T2, which no ordinary pull should
  depend on. (`permissions.sync` stays as it is.)
- **A reading problem never fails a pull**; it is reported as `unavailable`.
- **Identity is read-only**, and a file whose id is not the one last synced is
  somebody else's file: refused.
- **Roles merge as a set and cannot conflict**, exactly as grants do. Screens
  and workflows are *ordered* and structured, so they can: when the server and
  the file both changed the same tab or the same transition, the file is left
  alone, reported `unsynced`, and `--strategy ours|theirs` says whose it is.
- **Comments are output only** — the names beside the ids.
- **A rule jired does not understand round-trips untouched**, as an unknown
  holder type does in M9. Workflow rules are carried as the server spells them
  and jired edits none of their insides.
- **Shared objects say so.** A scheme, a screen or a workflow can serve other
  projects; the file's header names how many, and a push that changes one
  warns before it asks.

### Safety

Administration is where a wrong call costs most, so, for every write:

1. `-n/--dry-run` prints the plan: REST calls as today, web steps marked.
2. **Validated before anything is sent**: the group exists, the role exists,
   the field is one the screen may carry, the status is one the workflow names.
   A problem is exit 2 with nothing sent.
3. **Stale is refused** (exit 5): the object changed on the server since the
   last pull. Cloud's workflows carry a version for this; elsewhere it is a
   comparison with the synced copy.
4. **Confirmed**, with what it affects: "delete group `qa` (14 members, used by
   2 permission schemes)?". `--yes` off a terminal, exit 7 without it, as
   `filter delete`. A change that would lock the caller out — removing the last
   holder of *Administer Jira*, deactivating oneself — is refused outright.
5. **Read back.** A 2xx, and still more a web page that rendered, is not taken
   on trust; a write the server does not hold is exit 10.
6. **Additions before removals**, so no change passes through a state with
   nobody in it.
7. **Not for agents by default.** `init-agents` allows the read-only commands;
   none of these writes joins that list, and the generated docs say that an
   admin write needs a person's go-ahead.

### Code

- **`api`**: one module per area beside `filter.rs` and `permissions.rs` —
  `directory.rs` (users, groups), `roles.rs`, `screens.rs`, `workflows.rs` —
  each with its payload parsers and planned calls, and a trait per area added
  to the `JiraApi` bound. Trait methods are *semantic* (`create_screen`), as
  `move_subtask_parent` is: the REST client picks T1 or T2 by deployment, and
  the fixture client implements the meaning.
- **T2** lives in `src/api/datacenter/web/`: the page-and-form driver lifted
  out of `wizard.rs` (which then uses it), `websudo.rs`, and one file per area.
  Its parsers are unit-tested against pages recorded by the probe and scrubbed
  (`tests/fixtures/web/<version>/`), and the handshake against
  `api/loopback.rs`.
- **T3** is `src/browser/`, behind the `browser` feature, used by the command
  layer alone to *produce a credential*. `api` is still handed a finished
  connection and never learns a browser exists (`tests/layering.rs`).
- **`doc`** gets one file format per file; **`sync`** gets the conversion and
  the merge. M9's set-of-holders machinery is shared with `roles.toml` rather
  than copied.
- **Contracts.** Every new Data Center route joins the table and is checked
  against the WADL for free. Cloud's new routes are only checked once M7.2
  (the OpenAPI contract test) exists; this plan leans on Cloud-only routes
  far more than anything before it, which is a reason to do M7.2 first.
- **Everything a change touches** (`CLAUDE.md`): schemas for every new `--json`
  document, the generated agent docs, `README.md`, `docs/specs/SPEC-0001-commands.md`.

## 6. Milestones

Each is one release (a minor version: new commands, files and fields), in the
order below unless the probe moves M17 up.

| ID | Scope | Transport | Size | Depends on |
|---|---|---|---|---|
| M10 | [Foundation](PLAN-0010-admin-foundation.md): run the probe; settle REST and cookies; the T2 driver and WebSudo; what the account may administer, in `doctor` — **in progress**: M10.5 and M10.7 done (0.45.0), M10.6 not built, the write phases wait on the backlog | T1, T2 | M | — |
| M11 | [Users and groups](PLAN-0011-users-groups.md), as commands — **done (0.44.0)** | T1 | M | — |
| M12 | [Roles](PLAN-0012-roles.md): the commands, and `admin/roles.toml` — **done (0.44.0)** | T1 | M | M11 |
| M13 | [Permission schemes, the rest](PLAN-0013-permission-schemes.md): list, create, copy, rename, assign, delete — **done (0.44.0)** | T1 | S | M11 |
| M14 | [Screens as files](PLAN-0014-screens.md) — part one **done (0.45.0)**. Part one: the wiring read (one settings page on Data Center), tabs and fields on both deployments. Part two: screens and their schemes created and wired through T2 on Data Center | T1, T2 | L | M12, M10.5; part two: M10.6, P-40, P-42 |
| M15 | Workflows: read as files on both deployments; create and update on Cloud; workflow schemes | T1 (T2 to read on Data Center) | L | M10, P-30, P-31, P-50 |
| M16 | Workflows: create and edit on Data Center | T2 — internal REST mostly, forms for the rest (T3 for app rules, if at all) | XL | M15, P-05, P-06, P-32…P-37 |
| M17 | A session from a browser window: `jired init --auth browser` | T3 | M | P-60, P-61 |

**M17 comes next, now that the REST-only milestones are done** (M11–M13 and
M14's part one, which needed no session); it is blocked on a person at a
desktop ([BACKLOG-0003-browser-session.md](../backlog/BACKLOG-0003-browser-session.md)). The condition was that no stored credential opens
the admin screens on this instance, and that is what the probe found — though
not the way it was expected: basic auth is allowed and a PAT is not bounced,
but neither is given a session that lasts past one request, so WebSudo cannot
be held (P-03, P-04). Without a web session there are no forms, and M14's part
two waits on it. (M16 may not: see P-05.)

What each milestone holds, in outline. M11–M14 have their own files, in M9's
form, linked above; those are what is built from, and where one disagrees with
a paragraph here, the file is right. M15–M17 get theirs once the probe has
answered their doubts:

**M11 — users and groups.** Routes (9 Data Center, the Cloud equivalents);
`api/directory.rs`; `jired user …`, `jired groups`, `jired group …`; the
lock-out refusals; Cloud's account id and group id spellings; the
read-only-directory error (P-22). On Cloud, `edit`, `deactivate` and `activate`
answer exit 10 naming the organization API until §7's decision 4 says
otherwise. Done when both fixture deployments run every command and the probe's
recorded payloads parse.

**M12 — roles.** `jired roles`, `jired role create|edit|delete`;
`admin/roles.toml` pulled, merged as a set, validated and pushed like grants;
M9's holder parsing and set merge moved somewhere both can use. Done when a
role's membership round-trips and a stale push is refused.

**M13 — permission schemes, the rest.** Five commands over routes that already
exist; `assign` followed by a pull writes the new scheme's file. The probe's
P-23 and P-24 close M9's *What could not be verified from here*.

**M14 — screens.** `admin/screens/`: the project's issue type screen scheme,
its screen schemes, and every screen they reach. Push turns a changed tab into
the fewest add, remove and move calls, reads back, and settles. Creating a
screen or a scheme and wiring it is REST on Cloud and T2 on Data Center.
(A `jired screens` listing and naming a screen shared with other projects
were left out of part one — the milestone file says why.)

**M15 — workflows, read everywhere, written on Cloud.** `admin/workflows/`
from `readWorkflows` on Cloud and from P-30's answer on Data Center, in one
file format. On Cloud, push validates with the server's own validation call,
sends `updateWorkflows` with the version it read, and maps the statuses of
issues it would strand. On Data Center a changed workflow file is reported and
refused until M16: reading comes first because it is useful alone — a workflow
in git, diffable — and because it proves the format before anything writes it.

**M16 — workflows, written on Data Center.** The largest and least certain
part of the plan, and the one the probe shapes most. The likely form: edit in
place — on a draft when the workflow is active — through the designer's own
endpoints (statuses, transitions, their screens), properties through the
public REST routes, then `publishDraft`; a new workflow is created empty and
built the same way. If P-05 holds, none of that needs a web session. Rules are
read-only at first — a changed rule is refused with "change it in Jira" —
unless P-34 shows the rule forms post cleanly. XML import stays a way to
*create* a workflow from a file whole, for a system administrator. Changing a
live project's workflow scheme goes through the migration wizard (P-36) and is
the last thing built, if it is built. Scoped to what P-32…P-37 proved, with
everything else refused by name.

**M17 — a session from a browser.** `jired init --auth browser`: find Chrome
or Chromium, open the instance's login page in a window with a throwaway
profile, wait for the person to finish signing in, take the session cookies
over the DevTools protocol, store them as the `cookie` credential, close the
window. A cookie session is the one credential WebSudo holds to its ten
minutes even for REST, so an admin command under it either keeps the window
open for the person to pass the prompt, or says the session needs raising and
how. Behind the `browser` feature; tested by hand and against a loopback page,
never in `make ci`.

## 7. Decisions that need confirming

1. **Which instance is the probe's?** Read probes are harmless anywhere. Write
   probes create users, groups, schemes, screens and workflows. If the existing
   instance is one people work in, the proposal is: read probes there, write
   probes on a throwaway Data Center of the same version in Docker (and on the
   Cloud sandbox M7 already asks for).
2. **Commands for the directory, files for project configuration** (§5), rather
   than everything as files or everything as commands.
3. **`admin/` for the new files**, with `permission-scheme.toml` left in the
   root where 0.42.0 put it. Moving it would be a breaking change for little.
4. **Cloud account edits and deactivation are out** until asked for: they need
   an organization admin key, a second host and a second credential store.
5. **Rules in Data Center workflows start read-only** in M16, and app-provided
   rules stay so unless P-34 and P-62 make them cheap.
6. **A browser opens a session; it does not click through Jira** — unless the
   probe leaves no other way for something that is wanted.
7. ~~Do M7.2 (the Cloud OpenAPI contract test) before M11~~ — overtaken: M11–M14
   part one shipped first, so their Cloud half is checked against nothing
   until M7.2 is built ([BACKLOG-0009-unverified-wire-details.md](../backlog/BACKLOG-0009-unverified-wire-details.md)).

## 8. Not in scope

Field configurations and field schemes; Cloud's issue layout; issue type
schemes, priority schemes, notification schemes, issue security schemes;
custom field creation; project creation and deletion (the probe creates one,
jired does not); application properties and anything under system
administration; team-managed Cloud projects, which have none of these schemes;
anonymizing users; an *instance* workspace holding every scheme of every
project — the file formats here would serve one, and nothing here needs it.

## Sources

Read on 2026-12-02. None of it was run; §4 is what turns it into fact.

- The vendored WADL: `docs/specs/datacenter/10.7.4/`. Cloud's OpenAPI:
  `https://developer.atlassian.com/cloud/jira/platform/swagger-v3.v3.json`.
- WebSudo and REST: the REST plugin's source as Atlassian publishes it
  (`atlassian-rest-v2-plugin` 8.2.0); JRASERVER-72209 (PATs), JRASERVER-72572
  (Atlassian's script that raises WebSudo over HTTP), JRASERVER-69311 (no
  password, no WebSudo), JRASERVER-78353 (sign-in over REST refused since
  10.2); *Configuring secure administrator sessions* and *Disabling basic
  authentication* in the Data Center documentation; *Preparing for Jira 11*.
- Gaps Atlassian confirms: JRASERVER-72908, -41356, -70869, -72200
  (workflows), -78878 (publishing a workflow scheme), -69969, -72228, -61574
  (screens and screen schemes), -37294 (`active` on `PUT user`).
- Web actions and the designer's endpoints, as other tools call them: the
  `zabel-elements` Jira client (engie-group), the `pycontribs/jira` client's
  WebSudo handshake, and two sets of admin scripts on GitHub written against
  Jira 8 and 11. Form fields were checked against a copy of a 9.12 web
  application, not a 10.7 one.
- Cloud accounts and tokens: the *User management* and *Organizations* REST
  references and the Admin API changelog on developer.atlassian.com; *Manage
  API tokens for your Atlassian account*; JRACLOUD-74697 (issue layout); the
  Acceptable Use Policy.
