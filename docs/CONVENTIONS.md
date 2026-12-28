# Rust Engineering Conventions

This document lives at `docs/CONVENTIONS.md` and is referenced from `AGENTS.md`.

## Naming

Follow the Rust API Guidelines on naming. The rules below add to them.

1. **One thing, one name.** The same thing has the same name everywhere, and different things
   have different names. Terms are defined in `docs/TERMS.md`; add a new term there before using it.
2. **Names are short and clear.** Aim for one or two words. Three is fine. Four is the limit, and
   only when dropping a word would make the name ambiguous. When short and clear conflict, clear wins.
   1. The limit applies to constants, types, fields, variants, functions and parameters.
   2. These prefixes do not count toward it: `is_`, `has_`, `as_`, `to_`, `into_`, `from_`, `with_`, `on_`.
   3. Abbreviations and single letters are fine for locals, closure parameters and generics.
      Established abbreviations are fine anywhere: `id`, `x`/`y`, `f` for a formatter, `cx` for a
      context. Everywhere else, spell the word out.
3. **Function names say what the caller gets.** Use the first form that fits:
   1. Constructs: `new`, `with_`, `from_`.
   2. Converts: `as_` is a free borrow, `to_` does work, `into_` consumes.
   3. Handles an event: `on_`.
   4. Answers a yes/no question: a predicate, as in `is_empty`, `has_children`, `contains`.
   5. Returns or derives a value cheaply: a noun without `get_`, as in `title()`, `page_url()`.
      A noun promises no I/O and no side effects.
   6. Anything else does work or has an effect: start with a verb, as in `write_page`, `parse_title`.
4. **Use words from the domain.** No `utils`, `helpers`, `common` or `misc`. Use `data`, `info`,
   `manager` and the like only when `docs/TERMS.md` defines them as domain terms.
5. **Test names are sentences.** They describe the behaviour, with no `test_` prefix and no
   length limit: `empty_title_is_rejected`.
6. **Some names are not ours to choose.**
   1. Ported code keeps the name used upstream, recased to Rust conventions.
   2. Names read from outside the code are contracts: config keys, JSON keys, database columns
      and the flags `clap` derives from field names. When renaming, change the Rust side only and
      pin the external name with `#[serde(rename = "...")]`, `#[arg(long = "...")]` or the equivalent.

## Comments

7. **Avoid comments in code.** The code should explain itself. The exceptions:
   1. Doc comments (`///`, `//!`) on public items. They say what an item does and when to use it,
      never how it works.
   2. A `// SAFETY:` comment on every `unsafe` block, explaining why its preconditions hold.
   3. A one-line comment where a technical decision matters, saying why it matters here, with a
      link to the ADR.
   4. A one-line comment on a workaround for an external bug, with a link to the upstream issue or
      to `docs/specs`.

## Git

8. **Commits are atomic.** One logical change per commit, in Conventional Commits format, scoped
   to the module it touches: `fix(parser): reject empty title`.
9. **Commit messages are short.** Reference the relevant doc by ID, as in `PLAN-0012`.
10. **History is linear.** Rebase; do not merge.
11. **Push after each milestone and when the work is done.**

## Makefile

Each project must have a `Makefile` so that common tasks run the same way everywhere.
Required targets:

12. `make setup` installs everything needed for development.
13. `make build` builds everything.
14. `make lint` lints everything.
15. `make test` runs the fast unit tests. Budget: 1 minute.
16. `make test-all` runs all unit tests, with no time limit.
17. `make e2e` runs the fast end-to-end tests. Budget: 3 minutes.
18. `make e2e-all` runs all end-to-end tests, with no time limit.
19. `make check` runs pre-commit check (subset of checks above)
20. `make run` builds if needed, then runs the app.
21. `make install` installs the built binary on the local machine.
22. `make docs` builds the docs and opens them in a browser if one is available.
23. `make docs-build` builds the docs without opening them.

If the repo contains more than one CLI or app:

- `make build-{name}` builds one app; `make build` builds all of them.
- `make install-{name}` installs one app; `make install` installs all of them.
- `make run-{name}` runs one app; `make run` runs the main one.

Use .PHONY for all targets.

## Where everything else goes

24. Term definitions go in `docs/TERMS.md`.
25. Technical decisions go in `docs/adrs/`, named `ADR-0000-decision-summary.md`.
26. Specifications of external contracts and APIs go in `docs/specs/`, named
    `SPEC-0000-spec-summary.md`.
27. Implementation plans go in `docs/plans/`, named `PLAN-0000-feature.md`.
28. End-to-end test scenarios go in `docs/scenarios/`, named `SCENARIO-0000-scenario-summary.md`.
29. Tasks discovered during implementation for the project go in `docs/backlog/`, named
    `BACKLOG-0000-summary.md`.
30. Tasks discovered during implementation for the dependencies go in
    `docs/backlog/{dependency_name}`, named `BACKLOG-{DEP_NAME}-0000-summary.md`.

Replace `0000` with the highest ever used plus one in that directory, zero-padded to four digits.
