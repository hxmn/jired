# M14 part two — screens and screen schemes as objects

**Status:** blocked; outline only. **Blocked on:**
[BACKLOG-0002-probe-write-phases.md](BACKLOG-0002-probe-write-phases.md) (P-40, P-41, P-42's write
side: D-00, F-01, F-03, F-04, F-05) and [M10.6](BACKLOG-0004-websudo-live.md). To be
*used* on the existing instance it also needs [M17](BACKLOG-0003-browser-session.md).

Part one — reading the project's screens and editing their tabs and fields —
shipped in 0.45.0: [PLAN-0014-screens.md](../plans/PLAN-0014-screens.md).

## What it would be

- `jired screen create|rename|delete`.
- Screen schemes and issue type screen schemes: create, map, assign to a
  project, delete.
- `admin/screens/scheme.toml` becoming editable: changing which screen an
  issue type uses for create, edit and view.

On **Cloud** all of it is public REST (`createScreen`, `updateScreen`,
`deleteScreen`, `createScreenScheme`, `updateScreenScheme`,
`createIssueTypeScreenScheme`, `appendMappingsForIssueTypeScreenScheme`,
`assignIssueTypeScreenSchemeToProject`, …). On **Data Center** the REST API
has none of it: these exist only as the admin screens' forms
(`AddFieldScreen.jspa` and its relatives), behind the secure-administrator
prompt.

## What is not known

- The fields each form sends on 10.7.4. The candidates in
  [SCENARIO-0002-admin-probe.md](../scenarios/SCENARIO-0002-admin-probe.md) Phase D are from published
  sources, none seen on this version.
- How the id of a newly created screen is learned — a redirect, or by
  listing again.
- Whether the XSRF header alone is enough or the form's own token is needed.
- What a refusal looks like, so jired can name it.
- The Cloud routes' behaviour: several are marked experimental.

## Ready when

P-40 and P-41 have answers in
[PLAN-0019-instance-administration.md](../plans/PLAN-0019-instance-administration.md) §4 and the recorded
forms are saved as fixtures. Then the *Part two* section of the milestone
file is replaced by tasks.
