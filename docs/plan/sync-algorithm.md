# Sync & conflict algorithm

Three states: **remote** (server, observable only via network), **base** (last synced
snapshot in `state.db`), **working copy** (Markdown files). `fetch` updates the
remote-tracking snapshot; `pull` = fetch + three-way merge; `push` = apply
working-copy delta with optimistic concurrency, then advance base.

Change detection: per-section content hash + parsed field comparison (D18); mtime
only as a fast-path skip. Fast path: skip issues where file hash == `base_md_hash`
**and** `remote_updated == base_updated`.

## Pull (three-way merge)

```text
pull(issue):
  base    = state.base_raw / base_desc
  remote  = state.remote_raw / remote_desc
  working = parse(file)                    # frontmatter fields + body sections

  for each field f in editable_fields ∪ {each comment} ∪ {description}:
    lb, lr, lw = base[f], remote[f], working[f]
    if lr == lb and lw == lb: keep lb
    elif lr == lb:            keep lw                    # local-only change (preserved)
    elif lw == lb:            take lr                    # remote-only change
    elif lw == lr:            take lr                    # both changed identically
    else:                     CONFLICT(f)                # both diverged

  description granularity: convert base/remote/working bodies to JiredAst,
    line-diff base→remote and base→working (`similar`); non-overlapping hunks
    auto-merge; overlapping hunks → conflict.

  strategy=abort (default): any conflict anywhere → write NOTHING, record rows in
    `conflict` table, exit 5 listing files/fields.
  strategy=merge: write body with git-style markers
      <<<<<<< LOCAL / ======= / >>>>>>> REMOTE (PROJ-142@2026-08-16T14:03Z)
    field conflicts serialized as `field: {ours: X, theirs: Y}  # jired-conflict`
    and surfaced in `status`.
  strategy=theirs / ours / --force: pick one side wholesale.

  after clean merge: projector writes file (rename if summary changed remotely,
    matching by KEY prefix), updates symlinks/groups, sets base := remote,
    records base_md_hash.
```

**Conflict definition:** the same field/hunk changed in both working copy and remote
relative to base. Comments are individually versioned (own `updated`) and count as
fields (D21).

### The permission scheme: a set merge

`permission-scheme.toml` is not merged field by field. A grant is the pair
`(permission, holder)`, and the file, its synced copy and the server's scheme
are each a set of them:

```text
merged = (working − (base − remote)) ∪ (remote − base)
```

What the server revoked since the sync leaves the file; what it granted joins
it; whatever the file added or removed itself stays as it is. There is no
conflict to report because a pair has only two states, in the set or not: if
both sides changed one relative to base, they made the same change. Field
merging conflicts when two sides pick different values; here there are no
values to pick between.

Push uses the same merge after it sends, with the scheme read back as remote,
so a partial push leaves exactly the unsent edits in the file. The stale check
(live ≠ base) refuses by default only so that a user sees someone else's change
before sending on top of it; `--force` is always a correct merge for a set, and never
a lossy one.

The base is usable only while the scheme the project uses is still the one it
was synced with; a project moved to another scheme has no base for the new one,
and a file that differs from it is left alone until `--strategy` decides.

`admin/roles.toml` is merged the same way, a membership being the pair
`(role, member)`.

## Push (optimistic concurrency + journal)

```text
push(issue):
  ops = plan(working vs base)          # D23 order: create → fields → description
                                       # → transitions → comments → attachments;
                                       # issues ordered parents-before-children
  journal: insert pending_op rows (status='pending') in one txn
  live = GET issue (fields=updated)    # concurrency check (D8)
  if live.updated != base.base_updated and not --force:
      mark issue failed(stale) → contributes exit 5; instruct `jired pull`; SKIP issue
  for op in ops:
      execute; on success mark done; a comment or worklog just made gets its
               server id in the file at once (`[new]` → `[c-ID]`/`[w-ID]`)
      on failure: mark failed + record error; ABORT remaining ops for this issue
                  (base NOT advanced; file untouched; issue still dirty)
  if all ops done:
      re-GET issue → base := response
      rewrite file (new `updated`, real comment/issue IDs, rename if summary changed)
      clear this issue's pending_op rows
```

- Partial failure: exit 1 with per-issue results; `.state.db` never claims success
  that didn't happen (base advances only per confirmed issue).
- Crash recovery: `jired push --resume` re-plans the issues with `pending_op`
  rows from their files; `jired status` shows the journal. Re-planning cannot
  make a comment or worklog twice, because one the server already made carries
  its id in the file by then, and an id the base does not know is neither
  created nor updated; the pull that a stale resume calls for takes the
  server's copy of it.
- Comment updates are checked against the issue's `updated`, as every write is;
  there is no per-comment check, though the `comment` table could carry one.
- Known limitation: Jira has no compare-and-set for issue edits, so a GET→PUT race
  window remains (documented; window minimized, PUT response `updated` re-verified).

## `jired resolve`

Field-level pick ours/theirs (TUI list or `--ours/--theirs [--field F]`), `$EDITOR`
for body hunks with markers. Non-interactive mode requires explicit flags, else
exit 7. No built-in hunk-merge TUI editor in v1 (D24).
