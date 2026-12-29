# SCENARIO-0035: Interactive terminal

Tests: `tests/e2e/scenario_0035_interactive_terminal.rs`, run by `make e2e`.

On a pseudo-terminal, on Linux or macOS.

1. Run `jired create`, `jired logwork` and `jired edit`, and type into their screens.
2. Press Escape on an untouched form.
3. Run `jired create` where no screen can be drawn.
4. Type a token at the prompt, and press Ctrl-C there.

Expected:

- What was typed ends up in the file.
- Escape writes nothing.
- Without a screen, the command asks line by line.
- The token is never shown, and Ctrl-C leaves the terminal as it was.
