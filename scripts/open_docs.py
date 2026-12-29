#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.15"
# dependencies = ["plumbum"]
# ///
"""Open the built API documentation, if there is a browser to open it in."""

import webbrowser
from pathlib import Path

from plumbum import local

ROOT = Path(__file__).resolve().parent.parent


def main() -> None:
    target = Path(local.env.get("CARGO_TARGET_DIR") or ROOT / "target")
    page = target / "doc" / "jired" / "index.html"
    if not webbrowser.open(page.as_uri()):
        print(f"no browser found; open {page}")


if __name__ == "__main__":
    main()
