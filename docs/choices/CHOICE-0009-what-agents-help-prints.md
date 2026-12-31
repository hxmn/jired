# CHOICE-0009: What `--agents-help` prints

**Status:** pending

**Question:** The full specification for agents could be one of several texts. Which one?

**Options:** the instructions `init-agents` writes; `docs/specs/SPEC-0001-commands.md`, which explains jired to
those who change it and links to files a binary does not have; the instructions and the help of every command.

**Chosen:** the instructions and the help of every command, about 150 KB. Both are rendered from the CLI's own
definitions, so they cannot disagree with the binary.

**If you choose otherwise:** change `render_spec` in `src/cli/cmd/init_agents.rs`.
