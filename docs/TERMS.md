# Terms

One name per thing. Jira's own words (issue, epic, board, transition, worklog)
mean what Jira means by them and are listed only where jired narrows them.

## Working copy and sync

| Term | Meaning |
|---|---|
| workspace | A directory jired manages for one project: issue files plus `.jired/` |
| holding directory | A directory that holds one workspace per project and is not one itself |
| issue file | The Markdown file of one issue: frontmatter, then fixed sections |
| frontmatter | The YAML block at the top of an issue file |
| working copy | The files as they are on disk, edits included |
| base | The issue as it was when file and server last agreed; the merge ancestor |
| remote | The issue as the server last reported it to `fetch` |
| snapshot | A stored copy of an issue: the base or the remote |
| fetch | Bring the remote up to date; touches no file |
| pull | Fetch, then merge the remote into the issue files |
| push | Send the difference between working copy and base to the server |
| stage | Write a change into the issue file for a later push |
| dirty | Said of an issue whose working copy differs from its base |
| conflict | A field or body both sides changed since the base |
| op | One call a push plans to make |
| journal | The record of a push's ops, from which `push --resume` continues |
| orphan | An issue file whose issue the workspace no longer selects |
| `NEW-` issue | An issue that exists only locally, until a push creates it |
| grouping folder | `by-parent/`, `sprints/` or `boards/`: links to issue files, never content |

## Rich text

| Term | Meaning |
|---|---|
| ADF | Atlassian Document Format, the JSON rich text of Jira Cloud |
| wiki markup | The text markup of Jira Data Center |
| `JiredAst` | The internal rich-text tree every format converts through |
| lossy region | Markup Markdown cannot hold, shown between read-only markers |
| raw block | The stored original of a lossy region |

## Attachments

| Term | Meaning |
|---|---|
| dot-folder | The hidden folder beside an issue file that holds its attachments |
| stub | A `.jiredstub` file standing for content not downloaded |
| lazy | The default mode: small attachments downloaded, the rest stubbed |
| attachless | The mode that keeps attachment metadata only |

## Servers and administration

| Term | Meaning |
|---|---|
| deployment | Which kind of Jira a server is: Cloud or Data Center |
| server info | Jira's `serverInfo` resource: version, deployment and base URL |
| common name | The `CN` of a certificate's subject, X.509's own term |
| route | A REST path jired calls, named by the server's own method id |
| fixture client | The client the tests run against, replaying recorded answers |
| grant | One line of a permission scheme: a permission and who holds it |
| WebSudo | Data Center's secure administrator session |

## Documents

| Term | Meaning |
|---|---|
| milestone | A unit of delivery, `M7`; its plan is `PLAN-0007` |
| task | A numbered step of a milestone, `M7.4` |
| finding | A numbered result of a live test campaign, `F-026` |
| scenario | What an end-to-end test does and expects, `SCENARIO-0004` |
| choice | A question answered without asking and waiting for a yes, `CHOICE-0001` |
| gate | The checks a commit, a push or a release must pass: `make pre-commit`, `make pre-push`, `make pre-release` |
| specification for agents | What `--agents-help` prints: how to work with the tool, then the help of every command |
