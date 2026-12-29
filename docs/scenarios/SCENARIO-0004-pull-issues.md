# SCENARIO-0004: Pull issues

Tests: `tests/e2e/scenario_0004_pull_issues.rs`, run by `make e2e`.

In a workspace set up on Cloud or Data Center.

1. Run `jired pull`, then run it again with nothing changed on the server.
2. Change, rename or comment on issues on the server and pull again, also with a local edit in place.
3. Interrupt a fetch and run it again.
4. Pull named issues, pull with `--updated-since`, and pull with `--dry-run`.

Expected:

- Each issue becomes one Markdown file with the documented structure; content that cannot be converted is marked as a read-only region.
- An unchanged project touches no file. A changed one is reported field by field, and a renamed issue keeps its key.
- The interrupted fetch goes on from the pages it kept. An issue that cannot be converted or written fails alone.
- A named pull writes only those issues, and a dry run writes nothing.
