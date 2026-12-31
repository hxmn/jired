# Decisions

One file per technical decision. A one-line comment in the code names the
decision it depends on by its ID.

| ID | Title |
|---|---|
| [ADR-0001](ADR-0001-machine-state-lives-in-jired.md) | Machine state lives in .jired/ |
| [ADR-0002](ADR-0002-comments-are-inline-in-the-issue-file.md) | Comments are inline in the issue file |
| [ADR-0003](ADR-0003-comments-are-never-truncated.md) | Comments are never truncated |
| [ADR-0004](ADR-0004-a-board-symlink-move-stages-a-transition.md) | A board symlink move stages a transition |
| [ADR-0005](ADR-0005-attachments-are-lazy-by-default.md) | Attachments are lazy by default |
| [ADR-0006](ADR-0006-frontmatter-summary-wins-over-the-heading.md) | Frontmatter summary wins over the heading |
| [ADR-0007](ADR-0007-a-pushed-summary-renames-the-file.md) | A pushed summary renames the file |
| [ADR-0008](ADR-0008-concurrency-is-a-compare-before-the-write.md) | Concurrency is a compare before the write |
| [ADR-0009](ADR-0009-comrak-parses-markdown.md) | comrak parses Markdown |
| [ADR-0010](ADR-0010-serde-yaml-ng-reads-frontmatter.md) | serde-yaml-ng reads frontmatter |
| [ADR-0011](ADR-0011-creds-storage-decides-where-credentials-go.md) | creds.storage decides where credentials go |
| [ADR-0012](ADR-0012-checkbox-transitions-are-off-until-configured.md) | Checkbox transitions are off until configured |
| [ADR-0013](ADR-0013-three-grouping-roots.md) | Three grouping roots |
| [ADR-0014](ADR-0014-local-issues-have-new-keys.md) | Local issues have NEW- keys |
| [ADR-0015](ADR-0015-exit-codes-are-a-contract.md) | Exit codes are a contract |
| [ADR-0016](ADR-0016-async-inside-sync-commands-outside.md) | Async inside, sync commands outside |
| [ADR-0017](ADR-0017-two-databases-one-of-them-disposable.md) | Two databases, one of them disposable |
| [ADR-0018](ADR-0018-changes-are-detected-by-content-hash.md) | Changes are detected by content hash |
| [ADR-0019](ADR-0019-json-output-is-versioned.md) | JSON output is versioned |
| [ADR-0020](ADR-0020-data-center-floor-is-jira-10-0.md) | Data Center floor is Jira 10.0 |
| [ADR-0021](ADR-0021-comments-merge-one-by-one.md) | Comments merge one by one |
| [ADR-0022](ADR-0022-serialized-time-is-utc.md) | Serialized time is UTC |
| [ADR-0023](ADR-0023-push-order-within-an-issue-is-fixed.md) | Push order within an issue is fixed |
| [ADR-0024](ADR-0024-no-hunk-merge-editor.md) | No hunk-merge editor |
| [ADR-0025](ADR-0025-hand-written-wiki-converter.md) | Hand-written wiki converter |
| [ADR-0026](ADR-0026-the-client-limits-its-own-rate.md) | The client limits its own rate |
| [ADR-0027](ADR-0027-data-center-routes-are-a-checked-table.md) | Data Center routes are a checked table |
| [ADR-0028](ADR-0028-attachless-mode.md) | Attachless mode |
| [ADR-0029](ADR-0029-tls-without-a-c-toolchain.md) | TLS without a C toolchain |
| [ADR-0030](ADR-0030-the-fixture-client-is-not-shipped.md) | The fixture client is not shipped |
| [ADR-0031](ADR-0031-administration-files-sync-as-sets.md) | Administration files sync as sets |
| [ADR-0032](obsolete/ADR-0032-no-ci-service.md) | No CI service (obsolete, see ADR-0086) |
| [ADR-0033](ADR-0033-credential-stays-on-the-server.md) | The credential goes only to the configured server |
| [ADR-0034](ADR-0034-http-failures-are-told-apart.md) | The HTTP client tells failures apart and repeats only what is safe |
| [ADR-0035](ADR-0035-fixture-client-behaves-like-a-server.md) | The fixture client behaves like a real server |
| [ADR-0036](ADR-0036-payloads-are-read-without-guessing.md) | Payloads are checked, ordered and never guessed at |
| [ADR-0037](ADR-0037-writes-are-planned-and-read-back.md) | Writes are planned as data and read back |
| [ADR-0038](ADR-0038-pin-the-last-certificate-offered.md) | Pin the last certificate the server offers |
| [ADR-0039](ADR-0039-keep-what-markdown-cannot-hold.md) | Keep whole what Markdown or the AST cannot hold |
| [ADR-0040](ADR-0040-markdown-reads-back-the-same.md) | Write Markdown that reads back as the same document |
| [ADR-0041](ADR-0041-wiki-writer-and-reader-agree.md) | The wiki writer escapes what the reader would pair up |
| [ADR-0042](ADR-0042-typed-text-is-never-dropped.md) | Text typed in the file is never dropped on read |
| [ADR-0043](ADR-0043-issue-file-is-edited-by-hand.md) | The issue file reader expects hand editing |
| [ADR-0044](ADR-0044-parked-warnings-in-json.md) | A JSON document carries each parked warning once |
| [ADR-0045](ADR-0045-push-is-held-to-what-the-server-did.md) | A push is held to what the server did, not to what it answered |
| [ADR-0046](ADR-0046-status-diff-and-push-agree.md) | `status`, `diff` and `push` agree on what an edit is |
| [ADR-0047](ADR-0047-refuse-early-and-lose-no-local-work.md) | Refuse before anything is sent, and lose no local work |
| [ADR-0048](ADR-0048-one-output-for-people-one-for-programs.md) | Printed output serves the reader, JSON keeps the whole record |
| [ADR-0049](ADR-0049-setup-grants-little-and-guesses-from-neighbours.md) | Setup grants only read commands and shares settings between neighbours |
| [ADR-0050](ADR-0050-send-only-the-change-and-refuse-ambiguity.md) | Send only what was asked to change, and refuse an ambiguous name |
| [ADR-0051](ADR-0051-grouping-folders-are-disposable-views.md) | Grouping folders are disposable views with one meaningful gesture |
| [ADR-0052](ADR-0052-hidden-fields-and-checklists-are-never-sent-by-accident.md) | A field missing from a file by jired's choice is never read as a deletion |
| [ADR-0053](ADR-0053-dry-run-puts-files-back.md) | A dry run puts back everything it staged |
| [ADR-0054](ADR-0054-ambiguous-names-are-refused.md) | An ambiguous name is refused, never guessed |
| [ADR-0055](ADR-0055-check-first-then-order-steps.md) | Check before changing, and order steps so a failure can be recovered |
| [ADR-0056](ADR-0056-output-for-people-pipes-and-agents.md) | One command serves a person, a pipe and an agent |
| [ADR-0057](ADR-0057-init-leaves-all-or-nothing.md) | `init` leaves a ready workspace or none |
| [ADR-0058](ADR-0058-doctor-surveys-then-repairs.md) | `doctor` surveys first, and never turns a repair into an edit |
| [ADR-0059](ADR-0059-attachment-files-are-removed-only-when-verified.md) | Attachment content is removed only when it is known to be the server's |
| [ADR-0060](ADR-0060-generated-agent-docs-and-permissions.md) | Agent docs and permissions are generated from the CLI's own definitions |
| [ADR-0061](ADR-0061-credential-storage.md) | Reuse only a credential that can be read back, and keep its files private |
| [ADR-0062](ADR-0062-output-streams.md) | Stdout carries the answer, stderr carries everything else |
| [ADR-0063](ADR-0063-actionable-errors.md) | An error states its real cause, and an ambiguous name is refused |
| [ADR-0064](ADR-0064-settings-resolution.md) | Settings resolve without surprise prompts, and only real settings exist |
| [ADR-0065](ADR-0065-text-reports.md) | Text reports are laid out from their data and say what happened |
| [ADR-0066](ADR-0066-worklog-time.md) | Time reports use the server's seconds and the account that booked them |
| [ADR-0067](ADR-0067-form-behaviour.md) | Forms prefill, complete and never trap the user |
| [ADR-0068](ADR-0068-lists-and-tables.md) | Lists keep the likeliest row first and explain what they hide |
| [ADR-0069](ADR-0069-local-time-input.md) | A typed time without a zone is the reader's own |
| [ADR-0070](ADR-0070-tests-guard-contracts.md) | Tests hold the layering, fixtures, round trips and speed to their promises |
| [ADR-0071](ADR-0071-plan-the-whole-push-before-sending.md) | Plan the whole push before sending, and order it so failures cost least |
| [ADR-0072](ADR-0072-confirm-writes-by-reading-back.md) | A write counts only when the server's own copy shows it |
| [ADR-0073](ADR-0073-finish-an-interrupted-push.md) | An interrupted push is finished, never repeated blindly |
| [ADR-0074](ADR-0074-contain-and-name-failures.md) | A failure stops only its own part and is reported for what it is |
| [ADR-0075](ADR-0075-refresh-through-a-scoped-abort-pull.md) | Push refreshes other files through a scoped pull that aborts on conflict |
| [ADR-0076](ADR-0076-three-way-merge-rules.md) | Merge by the shape of the data, and never drop unpushed work |
| [ADR-0077](ADR-0077-one-test-for-local-edits.md) | A content hash decides what is edited, and every command asks the same way |
| [ADR-0078](ADR-0078-watermark-moves-on-whole-project-fetches.md) | Only a whole-project fetch moves the watermark or finds deletions |
| [ADR-0079](ADR-0079-remember-which-attachments-jired-wrote.md) | jired remembers which attachment files it wrote |
| [ADR-0080](ADR-0080-never-drop-an-edit-silently.md) | Push refuses or reports an edit it cannot send, and never guesses |
| [ADR-0081](ADR-0081-administration-file-push-and-pull.md) | Administration files change the server in a safe order and infer nothing drastic |
| [ADR-0082](ADR-0082-grouping-folders-are-views-over-base.md) | Grouping folders are disposable views over base |
| [ADR-0083](ADR-0083-the-library-is-private.md) | The library is private |
| [ADR-0084](ADR-0084-unsafe-only-in-the-pty-tests.md) | Unsafe code only in the pseudo-terminal tests |
| [ADR-0085](ADR-0085-small-decisions.md) | Small decisions, collected: dependencies, duplicate versions |
| [ADR-0086](ADR-0086-no-hosted-checks.md) | No hosted checks |
| [ADR-0087](ADR-0087-one-error-type-with-an-exit-code.md) | One error type with an exit code |
| [ADR-0088](ADR-0088-offsets-may-index-the-text-they-came-from.md) | Offsets may index the text they came from |
| [ADR-0089](ADR-0089-what-each-gate-checks.md) | What a commit, a push and a release must pass |
