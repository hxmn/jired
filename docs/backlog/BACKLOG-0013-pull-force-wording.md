# BACKLOG-0013: `pull --force` says more than it does

Its help reads "Overwrite local
changes with remote state", but it is `--strategy theirs`, which settles
conflicts for the server and keeps every change only the file made
(`src/cli/cmd/pull.rs`, `src/sync/merge.rs`). Reword the help, or make it
mean what it says. *Found checking sync-algorithm.md, 2026-12-05.*
