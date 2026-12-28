# ADR-0062: Stdout carries the answer, stderr carries everything else

**Status:** accepted

## Context

People pipe jired's output and agents parse it. Warnings, logs and clap's own messages have to reach the
reader without breaking either use.

## Decision

Stdout holds the command's answer. With `--json`, stderr holds the structured error and nothing else,
unless logs were asked for by name. The exit code is always the command's own result.

## Consequences

- `cli::run` ignores `--quiet` for a command that only reads. Its output is the answer, not narration:
  `jired schema push -q` used to print nothing.
- `cli::run` lets the command's result stand when the reader closes the pipe. Only later writes to
  stdout are dropped. Treating a closed pipe as success hid `jired push | head` failing on a later issue,
  with nothing on stderr, which was still open.
- `cli::init_tracing` parks warnings, commonly the retry on a 429, in the document's `warnings` under `--json`.
  With `-v` or `JIRED_LOG` the logs were asked for, so they go to stderr.
- `cli::init_tracing` lets `JIRED_LOG` win over the verbosity flags. A flag about chatter should not overrule
  an instruction about logging. Logs never go to stdout, so `--json` stays parseable.
- `main` turns a bad flag into a `jired/error/1` under `--json`. Clap's prose on stderr was all an agent got.
  Help and the version still print as clap prints them.
- The insecure TLS warning is given in two places. `cli::run` covers the flag, even when the command fails before
  a context exists. `cli::context` covers `tls.insecure` set long ago in a config file or the environment.
- `tests/schema_contract.rs` runs `status --insecure`: `status` lists warnings as objects, and a parked string
  among them broke its schema.
