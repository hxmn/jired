# BACKLOG-0010: Field conflicts are not written into the file

Under `--strategy
merge` a field both sides changed keeps the local value, and the conflict
lives only in `state.db`, where `resolve --list` shows it
(`src/sync/merge.rs`); body hunks are the only thing that gets markers.
The plan was a `field: {ours, theirs}  # jired-conflict` form in the
frontmatter. Either build it or settle on what ships.
*From M2.5 and Cloud finding F-026.*
