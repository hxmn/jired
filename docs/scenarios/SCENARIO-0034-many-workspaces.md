# SCENARIO-0034: Many workspaces

Tests: `tests/e2e/scenario_0034_many_workspaces.rs`, run by `make e2e`.

In a directory that holds a workspace per project and is none itself.

1. Run instance commands and workspace commands there.
2. Run `status`, `fetch`, `pull`, `doctor` and `init-agents` with `--all-workspaces`, with one workspace failing.
3. Run `jired doctor` across workspaces that are stale, unpushed or on two servers.
4. Run `jired init` and `jired init-agents` beside the others.

Expected:

- Instance commands borrow a credential that may be lent. Workspace commands say which workspace to run them in.
- Every workspace reports for itself, and one failure does not stop the others.
- `doctor` names each problem and the workspace it is in.
- The root agent files are written or refreshed only when jired wrote them.
