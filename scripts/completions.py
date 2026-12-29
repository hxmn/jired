#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.15"
# dependencies = ["plumbum"]
# ///
"""Generate jired's shell completions, and install or remove the bash and zsh ones.

A stale script offers flags the binary no longer takes and hides the ones it grew, so installing always
rewrites both. BASH_COMPLETION_DIR and ZSH_COMPLETION_DIR override where they go.
"""

import sys
from pathlib import Path

from plumbum import CommandNotFound, local
from plumbum.commands.base import BaseCommand

ROOT = Path(__file__).resolve().parent.parent
SHELLS = ("bash", "zsh", "fish", "powershell", "elvish")
DATA_HOME = Path(local.env.get("XDG_DATA_HOME") or Path.home() / ".local/share")
BASH_DIR = Path(local.env.get("BASH_COMPLETION_DIR") or DATA_HOME / "bash-completion/completions")
ZSH_DIR = Path(local.env.get("ZSH_COMPLETION_DIR") or DATA_HOME / "zsh/site-functions")
INSTALLED = {"bash": BASH_DIR / "jired", "zsh": ZSH_DIR / "_jired"}


def built() -> BaseCommand:
    """jired as the checkout has it."""
    manifest = str(ROOT / "Cargo.toml")
    return local["cargo"]["run", "--quiet", "--locked", "--manifest-path", manifest, "--bin", "jired", "--"]


def installed() -> BaseCommand:
    """The binary `cargo install` wrote, so what completes is what got installed."""
    cargo = Path(local.env.get("CARGO_HOME") or Path.home() / ".cargo")
    binary = Path(local.env.get("CARGO_INSTALL_ROOT") or cargo) / "bin" / "jired"
    return local[str(binary)] if binary.is_file() else built()


def write(jired: BaseCommand, shell: str, path: Path) -> None:
    script = jired("completion", shell)
    path.parent.mkdir(parents=True, exist_ok=True)
    # Replaced whole: a failure leaves the working script, not a truncated one.
    new = path.with_name(f"{path.name}.new")
    new.write_text(script)
    new.replace(path)
    print(path)


def generate() -> None:
    target = Path(local.env.get("COMPLETION_DIR") or ROOT / "target/completions")
    jired = built()
    for shell in SHELLS:
        write(jired, shell, target / f"jired.{shell}")


def install() -> None:
    jired = installed()
    for shell, path in INSTALLED.items():
        write(jired, shell, path)
    try:
        fpath = local["zsh"]("-c", "print -l -- $fpath").splitlines()
    except CommandNotFound:
        fpath = [str(ZSH_DIR)]
    if str(ZSH_DIR) not in fpath:
        print("\nthat directory is not on the fpath this zsh reports; if completion stays")
        print("quiet, add to ~/.zshrc, before compinit:")
        print(f"  fpath=({ZSH_DIR} $fpath)")
    print("start a new shell to pick them up")


def remove() -> None:
    for path in INSTALLED.values():
        path.unlink(missing_ok=True)


COMMANDS = {"generate": generate, "install": install, "remove": remove}

if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1] not in COMMANDS:
        sys.exit(f"usage: completions.py {'|'.join(COMMANDS)}")
    COMMANDS[sys.argv[1]]()
