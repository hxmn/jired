# SCENARIO-0014: Attachments

Tests: `tests/e2e/scenario_0014_attachments.rs`, run by `make e2e`.

In a workspace that keeps attachments, and in one set up with `--attachless`.

1. Pull issues with small and large attachments.
2. Run `jired attachments pull`, `list` and `prune`.
3. Attach a file and push it; delete an attachment on the server and pull.
4. Switch the mode and run `jired doctor`.

Expected:

- Small files are downloaded and large ones become stubs until asked for. An attachless pull downloads nothing and makes no folder.
- `prune` frees only what the server certainly has.
- The staged file is uploaded, and a file deleted on the server is not uploaded back.
- `doctor` brings the folders into line with the mode.
