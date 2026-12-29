# CHOICE-0002: What `make install` installs

**Status:** accepted

**Question:** The repository has two binaries, and the conventions say `make install` installs all of them.
Does that include `jired-record`?

**Options:** install both; install `jired` only.

**Chosen:** `jired` only. `jired-record` is a development tool that records test fixtures, and the README, the
releases and Homebrew offer only `jired`. `make install-jired-record` installs it when it is wanted.

**If you choose otherwise:** add `install-jired-record` to the `install` target in the `Makefile`.
