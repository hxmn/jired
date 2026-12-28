# ADR-0064: Settings resolve without surprise prompts, and only real settings exist

**Status:** accepted

## Context

A setting can come from a flag, the environment, a config file, a prompt or a default. The rules have to
be the same for every layer, and reading settings must not get in the way of a command.

## Decision

Only a few keys marked askable can prompt, and only when they have no value or default. Every layer uses one
spelling. A setting is listed only if something reads it.

## Consequences

- `config::Resolver::resolve` returns a default before it considers a prompt. The default is what almost
  everyone wants, and asking for keys such as `links.mode` on every command would make the CLI unusable.
- `config::Resolver::describe` reports what is already known, so listing settings never asks questions.
  It follows the static key table, so the order is stable.
- `cli::context` resolves settings twice. Whether jired may prompt is itself a setting, so a non-interactive
  resolver reads `ui.no_input` first.
- `cli::context` checks that an explicit `--dir` is a workspace. Otherwise the stores would create `.jired/` inside
  a mistyped path, and only then complain about missing credentials.
- `config::file::get` returns a list as comma-separated text, the form its environment variable uses.
- `config::file::set_list` leaves a blank line after a list, so a root-level list does not read as part of the table
  below it. A root key must stay above the first table to remain a root key.
- `config::file::unset` removes tables that become empty. An empty heading reads like a setting that is still there.
- `config::keys` checks the administration file list against a closed vocabulary, because a misspelt name would
  quietly sync nothing. `ignored_custom_fields` accepts any text, since any field id or name is legal.
- `config::keys` has no `workspace.profile`. Nothing read it, because the session store hardcodes the `default` profile,
  so listing it promised a feature that did not exist. It returns with multi-profile support, not before.
- The `report.*` keys let a team state the house style of its worklog table once. `ui.issues.sort` is
  written by the issue picker too, so a sort order is not chosen again on every run.
