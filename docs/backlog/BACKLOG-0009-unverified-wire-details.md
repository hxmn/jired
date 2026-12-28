# What is sent that no server has been seen to accept

**Status:** blocked. **Blocked on:**
[BACKLOG-0002-probe-write-phases.md](BACKLOG-0002-probe-write-phases.md) — each row names its step.

These are not features. They are details in milestones that are already
released (M9 in 0.42.0, M11–M13 in 0.44.0, M14's part one in 0.45.0) which
rest on Atlassian's reference
rather than on a recording, because no write has been sent to any Jira yet.
Each milestone re-reads after writing and fails with exit 10 if the server
did not keep what was sent, so a wrong guess is loud, not harmful — but it is
still a guess.

| Where | The detail | Step |
|---|---|---|
| M9 (released, 0.42.0) | A grant to a user is sent by user key. Reading agrees (`parameter` is the key); sending has not been tried | E-06 |
| M9 | On Cloud, a grant to a group: by name, by id (`value`), or both | H-07 |
| [M12](../plans/PLAN-0012-roles.md) | A role member is added by **username** in `{"user": […]}` and removed with `?user=`. Reading shows a username and no key | E-05 |
| [M13](../plans/PLAN-0013-permission-schemes.md) | A scheme created with `permissions` in the body gets those grants; an update without `permissions` leaves the grants alone; what deleting a scheme in use answers | E-06 |
| [M14](../plans/PLAN-0014-screens.md) part one | `moveField`'s body — whether `after` is a field id or the field's URL; that `moveTab`'s position is 0-based | F-02 |
| M11 | `PUT user` taking `active` and a rename; what a read-only directory answers | E-02, E-08 |
| M10.7, the Move wizard | Whether re-parenting a sub-task works with a basic credential on a server that keeps no session. The evidence says no; it was not tried, because it moves an issue | B (on the throwaway instance) |
| Every Cloud half | No Cloud site has been tried for any administration route | Phase H |
| [#65](https://github.com/hxmn/jired/issues/65) listings | Cloud's `issuetype/project?projectId=`, `statuses/search`, `priority/search` and `resolution/search`: the shapes are Atlassian's reference (`values`, `isLast`, `statusCategory` as `TODO`/`IN_PROGRESS`/`DONE`, `isDefault`, `scope.project.id`), not a recording | Phase H |

## When a detail turns out wrong

If the milestone is not built yet: correct its *What could not be verified
from here* section and the task that sends the call. If it is built: the
correction is its own `fix(…)` commit with a test that fails without it, and
— since it changes behaviour — a patch release when the user asks.

## Done when

Every row has been sent once on a throwaway instance and its milestone's
*What could not be verified from here* section says what was seen.
