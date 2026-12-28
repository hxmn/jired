# ADR-0028: Attachless mode

**Status:** accepted

## Decision

Attachless mode (M8): `attachments.mode = attachless` keeps metadata only — no download, stub or dot-folder on pull; content only through `attachments pull`, where the bare form is refused. The default stays `lazy` (D5), and the issue file is the same bytes in both.

## Where it applies

- [architecture.md](../architecture.md)
- [PLAN-0008-attachless.md](../plans/PLAN-0008-attachless.md)
- [SPEC-0001-commands.md](../specs/SPEC-0001-commands.md)
- [SPEC-0002-markdown-format.md](../specs/SPEC-0002-markdown-format.md)
