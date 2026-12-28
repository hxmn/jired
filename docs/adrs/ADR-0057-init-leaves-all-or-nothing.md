# ADR-0057: `init` leaves a ready workspace or none

**Status:** accepted

## Context

A failed `init` with exit 7 used to leave `.jired/logs` and `.jired/templates` behind. Every later command took that directory for a workspace.

## Decision

`init` finds a server and credentials that work before it creates the workspace. It records what exists before it writes, and removes the workspace it made if it fails. Once setup is complete, later problems are warnings.

## Consequences

Undoing:

- `init::run` calls `Created::before` ahead of any write, so `undo` removes only what this run made: the directory itself, or `.jired/` in a directory that was already there. Files written beside `.jired/`, such as `.gitignore` and the agent docs, are not taken back.
- `init::set_up` connects first. A missing URL or a rejected token leaves the directory as it was. `--force` means authenticate again, so it does not reuse a stored token.
- `init::set_up` updates the root agent docs after everything that can fail. Earlier, a failed run would leave a table naming a workspace that is gone. A failed refresh is only a warning.
- `init::set_up` reports a failed first pull as a warning. As an error it would remove a workspace that is fully set up, and hide the hint on how to retry.

Settings:

- `init::set_up` tells the resolver what was chosen. The resolver read its config before the file existed, so the first pull would find no project.
- `creds.storage` records where the credential went, not where it was asked to go. With the setting unset that is the only record, and `doctor` compares against it.
- `--attachless` is written before the first pull, which would otherwise already download content.
- The config file spells out every default, so it shows the whole picture.
- `init::pick_project` does not take Enter as "every project". Such a workspace fails on a plain `jired pull` with no project or query to fetch. The option has to be asked for by name.
- `init::default_server` takes other settings from neighbouring workspaces only where nothing set them. A flag, the environment or a config file is an instruction; a neighbour is a guess.

Trust:

- `init::offer_certificate` ignores `--yes`. Pinning a certificate is a decision about a fingerprint a person has looked at.
- It does not offer to pin an expired certificate or one for another host. Pinning only fixes an unknown issuer.
- Trusting creates the workspace early, because the pinned certificate lives in `.jired/`. A certificate trusted by an earlier `init` stays trusted.
- After a failed attempt `init::connect` asks for credentials and does not reuse the stored one.
