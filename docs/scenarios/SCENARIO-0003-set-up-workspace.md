# SCENARIO-0003: Set up a workspace

Tests: `tests/e2e/scenario_0003_set_up_workspace.rs`, run by `make e2e`.

In an empty directory, against a server jired can reach.

1. Run `jired init --no-pull` with a URL, a credential and a project.
2. Run it again without `--force`, then in a sibling directory with only the project.
3. Run it with a required value missing, and against a Data Center older than 10.
4. Run `jired init-agents`, also over files an older jired wrote.

Expected:

- The first run writes the configuration, `CLAUDE.md` and `AGENTS.md`, and keeps no readable token on disk. The deployment is the one the server reports, whatever the URL looks like.
- The second run is a usage error; the sibling reuses the known server, or lists the servers it cannot choose between.
- A missing value exits 7 and names it. A refused `init` leaves the directory as it was.
- Agent files are replaced when they are jired's, and other permissions are left alone.
