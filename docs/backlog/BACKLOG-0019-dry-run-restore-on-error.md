# BACKLOG-0019: A failed `--dry-run` leaves its edit behind

`transition --dry-run` and `create --dry-run` stage into the files, plan, then
put the files back. Both return early when the planning push fails, before the
restore (`src/cli/cmd/transition.rs`, `src/cli/cmd/create.rs`), so the next
plain `push` sends the staged change. `finish` in `src/cli/cmd/stage.rs`
restores first and is the model. Found by reading, not reproduced.
