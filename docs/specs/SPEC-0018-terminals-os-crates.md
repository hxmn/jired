# SPEC-0018: Terminals, operating systems and crates

Scope: platform and crate behaviour that `tui`, `workspace` and the interactive tests work around.

## Terminals

- Windows reports a key press and its release. `tui::event_loop` acts on presses only, or every character would be typed twice.
- With bracketed paste a terminal sends a paste as one event, not as keys with Enter among them. `tui::enter` turns it on. A terminal
  that does not know the sequence ignores it.
- A resize invalidates the whole buffer. `tui::event_loop` clears it and redraws.
- A new pty is 0x0, and nothing is drawn on it. `tests/interactive.rs` sets the size in the child before it runs. Setting it from the
  parent after the spawn raced the child's first look at its size, and macOS runners lost that race.

## Locks and files

- The OS releases an advisory lock when its holder dies, so a leftover lock file blocks nobody. `workspace` tells the user to wait: a
  blocked run means the holder is still running, and deleting the file would only lose the record of who holds it.
- Windows does not let another handle read a file locked this way, so the holder's pid cannot be reported there.
- A rename is durable only once the directory entry is. `workspace::write_replacing` syncs the directory. Windows cannot open a
  directory for this, so there is nothing to sync.
- Windows with a cleared environment has no user config directory. `tests/schema_contract.rs` does not run `config path --global`.

## Crates

- `rexpect` turns echo off in the child just before the program runs. `tests/interactive.rs` turns it on again after that, so jired starts on an
  echoing terminal, as a person's does, and has that state to restore.
- `rexpect` keeps the pty to itself. A second handle on it reads the same terminal's settings.
- The token prompt reads in raw mode shortly after it appears. The tests wait before they type or inspect the terminal.
- clap's generated `help` subcommand takes a command name and nothing else. The test in `cli` that looks for global flags skips it.
- SQLite's result code 5 is `SQLITE_BUSY` and 11 is `SQLITE_CORRUPT`. The tests in `error` use the numbers.
