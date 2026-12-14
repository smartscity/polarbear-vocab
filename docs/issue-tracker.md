# Issue and fix tracker

Reviewed on 2026-12-15. The public macOS release is [v0.3.3](https://github.com/smartscity/polarbear-vocab/releases/tag/v0.3.3). The follow-up review started at [e381cb7](https://github.com/smartscity/polarbear-vocab/commit/e381cb75d20bca73ff8e9e1847244153270a208f). GitHub had no open issue tickets at review time. The IDs below belong to this document.

## V07–V21 · fixed and verified locally · unreleased

Fix commit `da39e8b81ec92b4b3ca9f0fc536fba085a3a7bed`. Each row groups symptoms with a common fix. The downloadable v0.3.3 binaries predate these changes.

| Local check | Result on 2026-12-15 |
| --- | --- |
| `pnpm run check` | Passed type checking, 104 Rust tests, 45 frontend tests, formatting and Clippy with warnings treated as errors. |
| [Full seed migration](../crates/storage-sqlite/tests/migration_flow.rs) | Passed separately with `data/generated/content.db`. This test is ignored by default. |
| [Browser suite](../tests/visual/screens.spec.ts) | Passed 105 of 105 against a fresh static Storybook build after dev-server timeouts. Two workers, 120-second test timeout, original screenshot baselines and accessibility thresholds. |

The tests used temporary SQLite stores, generated archives and a simulated Tauri command boundary. No real learner database was modified. No new release build, signing, notarization or publication was performed for this commit.

| ID | Impact | Fix and regression evidence |
| --- | --- | --- |
| V07 | A double click could create two sessions. Leaving setup during a slow start could leave an empty checkpoint. | One launch at a time. Cancelled launches close only newly created sessions. [UI tests][ui] |
| V08 | Exiting immediately after an answer could race the write. Failed exits and mistake retries could lose the current view. | Wait for the write and keep the question, active session or summary available for retry on failure. [UI tests][ui] |
| V09 | Resume could show the wrong dataset or hide an earlier checkpoint. Cancelling or exiting could return to the wrong screen. | Use the session's dataset and totals, reload pending checkpoints and remember the entry screen. [UI tests][ui] |
| V10 | The answer counter lagged. Space on a focused speech button could advance the quiz. Empty examples offered playback. | Count accepted answers immediately, respect focused controls and omit unavailable examples. [UI tests][ui] |
| V11 | A delayed mistake query could undo a new filter or reopen a screen after navigation. | Ignore responses from superseded queries and inactive screens. [UI tests][ui] |
| V12 | Separate CSV rows for the same spelling could create extra questions, hide mistakes and earn duplicate new-word credit. | Group practice, progress and daily unique counts by spelling. Preserve distinct senses, answer records and CSV rows. Correct old counts on startup, sync and restore. [Dataset][datasets], [learning][learning] and [sync][sync] tests |
| V13 | A negative self-assessment wrote a synthetic option ID into the selected sense field. | Record the selected sense UID and a wrong result separately for new answers. Preserve prior history. [Dataset tests][datasets] |
| V14 | A concurrent removal and re-save could leave different vocabulary lists. | Keep the concurrent save. A later removal that has seen the save propagates. Exercise both transfer orders. [Sync tests][sync] |
| V15 | A returning snapshot could overwrite a bundled definition or remove ownership of an editable reading entry. | Update dataset membership and name while preserving local reading and bundled definitions. [Sync tests][sync] |
| V16 | A changed answer with the same UUID could be silently acknowledged. | Compare all immutable fields, skip exact replays and roll back the package on a mismatch. Verify the earlier dataset write is undone. [Sync tests][sync] |
| V17 | Concurrent imports could pass the same duplicate check. A rollback could undo an intervening write. | Hold both database locks through the check, safety copy, writes and rollback. Two simultaneous imports produce one change and one safety copy. [Sync tests][sync] |
| V18 | A foreign backup could clone the sender's identity or replay changes for articles that no longer exist, blocking export. | Keep the receiver's identity and rebuild the outgoing journal from live objects on the extracted copy. Verify delivery to a previously paired peer. [Recovery tests][recovery] |
| V19 | Rolling back could reuse acknowledged revision numbers or allow an old package to revive deleted data. | Preserve revision floors and peer cursors. After two restores, a peer receives both a new dataset and a new article. [Recovery tests][recovery] |
| V20 | Pending legacy reading entries could stay hidden until restart. Damaged records could break the next launch. | Migrate the extracted copy first. Reject invalid records without replacing either live database. [Recovery tests][recovery] |
| V21 | A valid backup could contain missing or outdated statistics. | Rebuild derived statistics from events before replacement. Verify event identity and answer latency survive. [Recovery tests][recovery] |

## V01–V06 · released in v0.3.3

Application changes landed in [100116b](https://github.com/smartscity/polarbear-vocab/commit/100116b). The signed release was built from [2143f50](https://github.com/smartscity/polarbear-vocab/commit/2143f50711b57d8efb132cb80dcb6f8f99b93faf).

| ID | User impact | Shipped fix |
| --- | --- | --- |
| V01 | A late submission could write after exit. Mistakes and home could disagree on senses of one word. | Check the active question in the write transaction and share collection resolution. [Learning tests][learning] |
| V02 | The first saved word could leave practice disabled. Delayed responses could show the previous selection. Snapshots could repeat a spelling. | Refresh after successful changes, ignore stale responses and share notebook membership selection. [UI][ui] and [dataset][datasets] tests |
| V03 | Renaming one sense could change other meanings. Repeated answer spellings made quizzes ambiguous. | Isolate the renamed sense, choose distinct distractors and support self-assessment. [Dataset tests][datasets] |
| V04 | Late packages could undo changes. Repeat exports could create conflict copies. Edits to bundled datasets could block export. | Track source revisions, protect preloaded membership and exclude bundled changes from exchange. [Sync tests][sync] |
| V05 | Damaged archives could hide recovery points. A clock change could evict the newest safety copy. | Skip invalid manifests, protect the current copy and snapshot both databases in a consistent order. [Backup tests][backups] |
| V06 | Large command adapters and duplicate sense writers increased the risk of inconsistent updates. | Split command adapters by use case and share the [sense writer](../crates/storage-sqlite/src/sense_write.rs). Public command names and archive versions stayed stable. |

The [release workflow](https://github.com/smartscity/polarbear-vocab/actions/runs/49325989934) passed quality and packaging. The overall run failed when the ARM UI job could not obtain a runner. The [Intel rerun](https://github.com/smartscity/polarbear-vocab/actions/runs/49333214905) passed UI checks on the exact tag commit. Public DMG and ZIP downloads matched the submitted release files. Apple notarization, stapled tickets, Gatekeeper and strict signature checks passed for the distributed app copies.

## Verification still open

| Scope | What remains to verify |
| --- | --- |
| Apple hardware | Launch on a physical Apple silicon Mac and exchange files with a physical iPhone. The release smoke test ran on Intel. |
| Upgrade | Verify an in-place upgrade of an existing installation. Previous smoke tests used an isolated home and a bundled seed. |
| Interruption | Test power loss between database writes. Current regression tests exercise reported errors and rollback while the process is alive. |

[Mobile reading transfer](mobile-reading-transfer.md) commits individual records. A conflict later in the batch can leave earlier successes in place. Retry the file after resolving the conflict. This behavior is separate from whole-package device sync.

[ui]: ../app-ui/src/App.dataset.test.tsx
[datasets]: ../crates/storage-sqlite/tests/dataset_flow.rs
[learning]: ../crates/storage-sqlite/tests/learning_flow.rs
[sync]: ../crates/storage-sqlite/tests/sync_flow.rs
[backups]: ../crates/storage-sqlite/tests/backup_flow.rs
[recovery]: ../crates/storage-sqlite/tests/backup_flow/recovery.rs
