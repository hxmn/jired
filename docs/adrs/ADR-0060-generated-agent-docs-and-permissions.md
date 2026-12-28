# ADR-0060: Agent docs and permissions are generated from the CLI's own definitions

**Status:** accepted

## Context

An agent plans from `CLAUDE.md` and `AGENTS.md`. A list copied by hand becomes wrong the first time a field is added, and the agent then skips an editable field or edits a rejected one. An agent that must ask before every `jired status` is one nobody lets near a workspace.

## Decision

`init_agents` renders the docs from the constants the parser enforces, between a `BEGIN jired` and an `END jired` comment. The permission files come from one list, `READ_ONLY`. `init` writes both.

## Consequences

- `init_agents::write_block` looks for the closing marker after the opening one. Prose above the block may mention `END jired`; cutting there would leave the tail of the old block below the new one.
- `init_agents::render` describes the markers but does not spell them out. A body that contains its own end marker is cut short at the next rewrite, and half of the old block stays.
- `init_agents::doc_states` calls a block stale when its body differs, not only its version stamp. Two builds of one version can have different templates.
- A test in `init_agents` requires every command to be granted or listed with what it writes. Putting a read-only command among the writers would mean writing down something false.
- The directory that holds the workspaces gets shorter files of its own. An agent started there loads no workspace's instructions.
- `holding::not_one_itself` suggests `jired push --dir KEY`, with `--dir` after the subcommand. The command then still matches a `jired push:*` permission.
