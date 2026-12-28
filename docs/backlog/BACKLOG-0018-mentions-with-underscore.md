# BACKLOG-0018: A mention with `_` or `-` makes its paragraph read-only

On Data Center, `[~john_doe]` and `[~john-doe]` in wiki markup turn the whole
paragraph into a lossy region: `to_ast` (`src/convert/wiki.rs`) takes a
delimiter inside the username for one it could not pair. `[~jane]` reads as a
mention. Seen by parsing `ask [~john_doe] now`.
