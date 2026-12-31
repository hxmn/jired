# Security review & testing strategy

## Secret storage

- Primary: OS keychain via `keyring` (`service="jired"`, `user="<host>:<identity>"`);
  `session.db` stores only `secret_ref`.
- Headless fallback (ADR-0011): scrypt(`JIRED_SECRET_KEY`) → XChaCha20-Poly1305 blob in
  `session.db`. If the env var is absent, refuse unless `--insecure-store`
  (then 0600 plaintext with a loud warning).
- **Threat model of the fallback blob:** protects against casual file exfiltration
  and backups of `.jired/`; does **not** protect against an attacker holding the env
  var or same-user code execution. Stated verbatim in user docs.

## Filesystem & git hygiene

- `.jired/` mode 0700; `session.db` 0600 — enforced at open (warn + fix if wrong).
- `init` appends `.jired/` to `.gitignore` idempotently between sentinel comments.
  Attachment dot-folders are user content and committed by default (settled;
  see the README's settled confirmations).
- `.jired/lock`: advisory lock (std `File::try_lock`) +
  PID/timestamp; the OS releases a crashed run's lock, so nothing stale is
  left to break; a live lock → exit 8 naming the holder's PID.

## Redaction rules

- All tokens held as `secrecy::SecretString` (no `Debug`, no `Serialize`) —
  type-level guarantee they can't reach `--json` output.
- The `Authorization` header is built with `set_sensitive` (`src/api/http.rs`),
  so neither reqwest nor a `tracing` line prints it; there is no scrubbing
  layer, because nothing holding a secret is ever formatted. `jired-record`
  scrubs what it records (`src/api/scrub.rs`): hosts, people, ids.
- Docs use `$JIRED_TOKEN` in every example, never literal tokens.
- `--insecure` TLS prints a red warning on every run.

## Testing strategy

| Layer | Approach |
|---|---|
| Unit | Config resolver precedence matrix; filename sanitizer; frontmatter parse/serialize; lock handling; exit-code mapping |
| Property-based (`proptest`) | Random `JiredAst` → MD → parse → AST-equal. Random ADF from node-type grammar → AST → back → byte-equal JSON (raw-block escape hatch for unknown nodes). Same for wiki markup. **Core investment.** |
| Recorded fixtures | `JiraApi` trait mocked by a fixture player; fixtures written by hand, and the Data Center ones replay the vendored 10.7.4 description (ADR-0027); `jired-record` can record from a live Cloud site but writes only part of what the fixture client reads (M7.4). Cover: pagination, 429/Retry-After, stale-update, partial push failure, ADF vs wiki payloads |
| E2E CLI | `assert_cmd` over stdout/stderr/exit codes for init→pull→edit→diff→push --dry-run→push against the fixture client (`tests/e2e/`, one module per [scenario](scenarios/README.md)); JSON validated against shipped schemas (`jsonschema`, SCENARIO-0037) |
| Interactive | `rexpect` drives the forms and prompts through a pseudo-terminal (SCENARIO-0035, Unix only) |
| Contract | Every Data Center route checked against the vendored WADL (`src/api/datacenter/routes/tests.rs`); exit codes, error schema, README and the specification kept in step (`src/error.rs`) |

## The gates

The git hooks run `make pre-commit` and `make pre-push`, and `make pre-release` —
`format-check lint audit test-all e2e-all docs-build` — is what a release must pass
([ADR-0086](adrs/ADR-0086-no-hosted-checks.md), [ADR-0089](adrs/ADR-0089-what-each-gate-checks.md)).
A GitHub Actions workflow ran {ubuntu, macos, windows} ×
stable Rust — tests, fmt, clippy -D warnings, the API docs, a check on the minimum
Rust version and `cargo deny` — until it was removed in 0.39.22. All of these run on one
machine, so the other two systems are checked by nothing. The
minimum Rust version is the one `rust-toolchain.toml` pins, so every run checks it.

What the matrix was to hold as well, and now needs somewhere to run:

- The symlink-fallback tests on Windows, with **and** without symlink privilege.
- A weekly job that re-verifies recorded fixtures against a live Cloud sandbox,
  to catch API drift (M7.12).

## Measured behaviour

`cargo test --test e2e large_workspace -- --ignored --nocapture`, 2000 synthetic issues, debug
build on one core:

| Operation | Time | Per issue |
|---|---|---|
| `pull` (cold) | 2.74 s | 1.4 ms |
| `pull` (nothing changed) | 0.44 s | 0.2 ms |
| `status` (clean) | 0.28 s | 0.1 ms |
| `status` (10% dirty) | 0.30 s | 0.2 ms |
| `diff` (clean) | 0.41 s | 0.2 ms |
| `push --dry-run` (10% dirty) | 0.50 s | 0.3 ms |

`state.db` + WAL: 4.1 MiB, about 2.1 KiB per issue — so a 10k-issue workspace is
roughly 20 MiB and a cold pull around 15 s. Comfortably inside the plan's
budget, which guessed 100–300 MiB.

Caveat: these issues are synthetic and smaller than real ones. An instance with
long ADF descriptions, many comments and heavy custom fields will store several
times more per issue; the *shape* of the cost (linear, dominated by conversion
and hashing) is what this measures.

## Top risks & mitigations

1. **Conversion fidelity (ADF)** — raw-block invariant caps blast radius (worst case
   "region is read-only", never corruption); property tests are the second line.
2. **DC variance** (versions, plugins, proxy base paths, self-signed TLS) —
   capability probe at `init` (`serverInfo`), ADR-0020 version floor, real-DC fixtures
   from day one.
3. **No server CAS** (ADR-0008 race) — minimize GET→PUT gap, re-verify `updated` in PUT
   response; documented limitation.
4. **Windows symlinks** — three-mode projector (symlink/hardlink/stub) built in
   M4; with no Windows machine in the gate since 0.39.22, its Windows paths are
   tested by nothing.
5. **State/file drift** (git checkout, syncthing under jired) — hash-based detection;
   `status` always truthful; `state.db` deletable-and-refetchable by design.
