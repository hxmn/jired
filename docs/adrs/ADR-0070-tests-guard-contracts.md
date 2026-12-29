# ADR-0070: Tests hold the layering, fixtures, round trips and speed to their promises

**Status:** accepted

## Context

Some promises concern the whole tree: which module may use which, what a fixture may contain, that unchanged
content stays unchanged, and that a large workspace stays usable.

## Decision

Each promise has a test. Fixtures are scrubbed raw server payloads, so that tests run the real normalization.

## Consequences

- `tests/layering.rs` keeps `sync` away from `cli` and `style`: options structs and a `Context` drive the engine, and
  its reports and their colors are drawn elsewhere.
- `tests/layering.rs` keeps `api` away from settings, stores and files: it is handed a finished connection. `api` and `doc` share
  values through `value`, not through each other. `config` may not use the terminal, since a setting is checked when set.
- `src/record.rs` writes raw payloads and not jired's normalized view, which would bypass the normalization code.
- `src/record.rs` also redacts the literal token. It should never reach a payload, but a server could echo it in an error message.
- `tests/no_secrets.rs` bans signed avatar URLs, which the recorder drops, and requires reserved host names, so a fixture URL cannot
  resolve to something real. It runs with trace logging, where a leak would show, and refuses a literal token
  in the README, because an example teaches the habit.
- `src/api/datacenter/routes/tests.rs` expects one module's description to be missing. `fetch-spec` has to report a module the server does not serve.
- `src/api/datacenter/routes/tests.rs` compares paths outside the REST API by suffix, because those are absolute and the description's are module-relative.
- `src/convert/tests.rs` checks serialized text as well as the AST. Byte stability is what makes an unchanged issue push as a no-op.
  It repeats preserved regions ten times, so a drifting id shows, and counts a deleted region as edited, since pushing would drop content.
  Generated headings include the issue file's own section names, which Jira templates often use.
- `tests/scale.rs` allows 4 seconds per thousand files where the plan claims one, as headroom for slow machines. A pull with nothing
  to do must not rewrite files or cost much more than a status.
- `tests/scale.rs` lets an attachless pull take up to twice as long with attachments. That is for a noisy machine, not for a request per
  issue. It looks for download warnings only, because a project without versions causes another.
- `tests/scale.rs` finds a file by the number in its key. A literal `BIG-1.` stopped matching when names became zero-padded.
- `tests/schema_contract.rs` rebuilds grouping folders through `doctor`, which owns every other repair. `clean --regroup` used to
  shadow the purpose of `clean`.
