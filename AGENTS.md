# Working in this repository

This is jired's own source tree, not a jired workspace. (`jired init-agents`
writes *different* `AGENTS.md` and `CLAUDE.md` files, into the workspace where issue files live.
This file is for people and agents changing jired itself.)

Follow [docs/CONVENTIONS.md](docs/CONVENTIONS.md) (naming, comments, commits,
where each kind of document goes) and use the words of
[docs/TERMS.md](docs/TERMS.md). `tests/conventions.rs` checks what a machine can.

## Releasing

Push finished work to `main` without touching the version. The version bump and
the changelog are written when a release is cut, for everything since the last
one:

1. Bump `version` in `Cargo.toml`.
2. Add a matching, dated section to `CHANGELOG.md` — `## [0.3.0] — 2026-09-14`.
   Never leave work under `## Unreleased`: the commits since the last tag are
   the list of what is unreleased.
3. Run `cargo build` so `Cargo.lock` records the new version too.
4. Run `make pre-release`: every check, with no time limit.
5. Commit the three together as `chore(release): 0.3.0` and push.

A push is answered by `.github/workflows/release.yml`. When the version is new,
it tags the commit `v<version>` and publishes a GitHub release with that
version's changelog section as its notes; it fails without the section (step 2)
or with a `Cargo.lock` that `--locked` rejects (step 3). When the version is
already tagged, it does nothing. It runs no tests: the git hooks check a commit
and a push (`make pre-commit`, `make pre-push`), and step 4 checks a release.

Which digit moves, [semver](https://semver.org) before 1.0:

| The change | Bump | Example |
|---|---|---|
| A command, flag, exit code or `--json` field changes meaning or spelling | minor | `agent-docs` renamed to `init-agents` |
| A new command, flag, or field | minor | `jired sprint add` |
| Behaviour fixed with no new surface | patch | the stale-push comparison |

Pre-1.0 there is no major bump: breaking changes go in the minor, which is why
the changelog's **Breaking** section is the first thing a reader sees in a
version.

## Everything a change touches

A change is not done when it compiles. The same tree holds the code, the
contract and the prose that describes both, and they are tested against each
other:

- **Tests.** Unit tests beside the code, end-to-end tests in `tests/e2e/`
  against the recorded fixture client (`JIRED_FIXTURES`): one module per
  document in `docs/scenarios/`, with the same number. A bug fix gets a test
  that fails without it — check that it does.
- **Schemas.** Every `out.emit("name", …)` needs `schemas/name.json` registered
  in `cmd::schema::SCHEMAS`; `tests/schema_contract.rs` fails otherwise.
- **Generated docs.** `src/cli/cmd/init_agents.rs` renders `CLAUDE.md` and
  `AGENTS.md` for a workspace from the CLI's own definitions. A claim written
  there is a promise the code has to keep.
- **`README.md`** for people, **`docs/specs/SPEC-0001-commands.md`** for the specification.
- `make e2e` passes before a push that changes behaviour: the pre-push hook has no
  time for it.
