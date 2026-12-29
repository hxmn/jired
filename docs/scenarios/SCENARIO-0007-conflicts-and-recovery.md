# SCENARIO-0007: Conflicts and recovery

Tests: `tests/e2e/scenario_0007_conflicts_and_recovery.rs`, run by `make e2e`.

In a pulled workspace where the server moves on underneath.

1. Change an issue on the server, edit it locally, and push; push again with `--refresh-stale`.
2. Change the same field on both sides and pull, with and without `--strategy merge`.
3. Settle the conflict with `jired resolve`, taking either side or finishing by hand.
4. Interrupt a push and run `jired push --resume`; delete `state.db` and pull.

Expected:

- A stale issue is refused with exit 5. `--refresh-stale` retries it only when the incoming change is unrelated.
- A conflict stops the pull with exit 5 and writes nothing, or writes markers when merging was asked for. Changes that do not conflict merge.
- `resolve` keeps the side it was given, and refuses to guess or to accept a file that still has markers.
- Resuming sends nothing twice. A rebuilt database costs no local edit.
