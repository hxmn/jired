# M14 part two — screens and screen schemes as objects

**Status:** blocked; outline only. **Blocked on:**
[probe-write-phases.md](probe-write-phases.md) (P-40, P-41, P-42's write
side: D-00, F-01, F-03, F-04, F-05) and [M10.6](m10.6-websudo-live.md). To be
*used* on the existing instance it also needs [M17](m17-browser-session.md).

Part one — reading the project's screens and editing their tabs and fields —
is **not** blocked: [../plan/milestones/m14-screens.md](../plan/milestones/m14-screens.md).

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
  [../plan/admin-probe.md](../plan/admin-probe.md) Phase D are from published
  sources, none seen on this version.
- How the id of a newly created screen is learned — a redirect, or by
  listing again.
- Whether the XSRF header alone is enough or the form's own token is needed.
- What a refusal looks like, so jired can name it.
- The Cloud routes' behaviour: several are marked experimental.

## Ready when

P-40 and P-41 have answers in
[../plan/instance-admin.md](../plan/instance-admin.md) §4 and the recorded
forms are saved as fixtures. Then the *Part two* section of the milestone
file is replaced by tasks.
