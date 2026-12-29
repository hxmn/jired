#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Check that a commit message is a Conventional Commit with a scope: `fix(parser): reject empty title`."""

import re
import sys
from pathlib import Path

TYPES = "build|chore|ci|docs|feat|fix|perf|refactor|revert|style|test"
SUBJECT = re.compile(rf'(({TYPES})\([a-z0-9_,/-]+\)!?: .+|(fixup|squash|amend)! .+|Revert ".+)')


def main() -> None:
    lines = Path(sys.argv[1]).read_text().splitlines()
    subject = next((line for line in lines if line and not line.startswith("#")), "")
    if not SUBJECT.fullmatch(subject):
        sys.exit(
            f"commit subject is not 'type(scope): summary': {subject}\n"
            "see docs/CONVENTIONS.md, rule 8"
        )


if __name__ == "__main__":
    main()
