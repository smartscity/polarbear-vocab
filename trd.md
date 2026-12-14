# Polarbear Vocab Technical Requirements & Design

## 1. Scope

Polarbear Vocab is a desktop-first, offline vocabulary app. The package and repository name is `polarbear-vocab`; the product name is **Polarbear Vocab** and the knowledge module is **Polarbear Lexicon**.

This document consolidates the implemented design through v0.22:

| Version | Delivered scope |
| --- | --- |
| v0.4 | Tauri + Rust foundation, `content.db` / `user.db`, quiz, correct/mistake collections, statistics, offline TTS |
| v0.8 | User-named datasets, local CSV import, preloaded datasets; no catalog, GitHub, or remote import |
| v0.9 | English and Simplified Chinese UI with live switching in Settings |
| v0.10 | Adaptive compact/medium/wide UI, light/dark/system themes, reusable design system, visual and accessibility gates |
| v0.11 | Local TXT/Markdown article library and MP3-style offline listening controls |
| v0.12 | Polarbear Lexicon search, word detail, word statistics, and My Vocabulary |
| v0.13 | User-sized study sessions, persisted checkpoints, and completion summary |
| v0.14 | Single-file ZIP backup/restore with manifest and automatic pre-restore backup |
| v0.15 | Dataset update strategies, CSV export, rename, and delete lifecycle |
| v0.16 | Listening text selection to Lexicon and My Vocabulary |
| v0.17 | iPhone document-picker, background speech, interruption, checkpoint, and data-transfer behavior |
| v0.18 | Markdown listening reader, local English-to-Chinese translation, bilingual copy, and deterministic full datasets |
| v0.19 | Tap-anywhere answer advancement, measured answer latency, and randomized study sessions |
| v0.20 | Offline macOS/iPhone bilateral incremental merge packages, conflict preservation, and pre-sync recovery |
| v0.21 | Built-in spoken-English listening packs, macOS menu-bar Services, and My Vocabulary dataset snapshots |
| v0.22 | Scenario-based phrase listening, developer work and interview packs, and improved offline speech selection |

Non-goals: scheduler, spaced repetition, due dates, streaks, daily targets, app accounts, a managed cloud service, remote dataset sources, and online TTS.

## 2. Architecture

```text
React UI
   ↓ typed Tauri commands
Tauri adapter (`src-tauri`)
   ↓ application ports
Rust application + domain + engines
   ↓ adapters
SQLite (`content.db`, `user.db`) + native offline speech
```

Dependencies point inward. The UI does not access SQLite, the filesystem, or native speech directly.

| Module | Responsibility |
| --- | --- |
| `app-ui` | React UI, localization, theme, adaptive layout, Storybook |
| `src-tauri` | Desktop shell and command boundary |
| `crates/domain` | Shared types, invariants, DTO contracts |
| `crates/application` | Use-case services and infrastructure ports |
| `crates/quiz-engine` | Four-option question validation and answer rules |
| `crates/collection-engine` | Unseen, explored, correct, dataset, and mistake collections |
| `crates/statistics-engine` | History-derived totals, mistake buckets, daily activity |
| `crates/lexicon` | Read model for senses, pronunciation, and examples |
| `crates/dataset-import` | CSV validation and deterministic import plan |
| `crates/storage-sqlite` | Transactions, schema migration, repositories, read models |
| `crates/speech` | Offline speech abstraction |
| `tools/lexicon-builder` | Reproducible preloaded `content.db` builder |

## 3. Data design

### `content.db`

Stores preloaded and imported datasets, dataset membership, words, senses, IPA, translations, and examples. User imports are transactional: any invalid row aborts the full import.

The builder reads the six supplied full CSV datasets from `data/preloaded` on every desktop and iOS build. It validates headers and identifiers, preserves every dataset membership, chooses one deterministic richer record for shared `sense_uid`s, and generates three distinct-lemma quiz distractors per sense. `POLARBEAR_PRELOADED_DATASETS_DIR` is an optional development override. Builds do not download dataset content. The source record identifies the upstream BSD-3-Clause license. Packages include the copyright and license in `lexicon-LICENSE.txt`. See [preloaded dataset provenance](data/preloaded/README.md).

On startup, the app hashes the bundled seed and applies each new seed once to the writable `content.db`. The upgrade backs up the existing database, transactionally inserts missing senses and preloaded memberships, and preserves user-created datasets and existing stable UIDs. Failed upgrades restore the backup. Lexicon search queries all senses in the merged content database, independent of the active dataset.

### `user.db`

Stores append-only answer history, study sessions, My Vocabulary, derived progress/statistics, imported articles, UI language, theme, and speech preferences. Every accepted answer records `latency_ms` from question presentation to option selection. Correct and mistake collections are derived from history; a later correct answer does not erase an earlier mistake. A future slow-answer collection can therefore query history by a threshold such as `latency_ms > 5000` without changing canonical events.

Stable identifiers use `dataset_id` and `sense_uid`. Current content schema is v4 and user schema is v9. Migrations convert legacy `dataset_uid` columns, add dataset update timestamps, persisted session new-word counts, article translations, and append-only sync journals, and make a consistent SQLite backup before changing `user.db`.

## 4. Dataset import

The user creates a locally named dataset and imports a UTF-8 CSV file. Required columns are:

- `lemma`
- `quiz_prompt_zh`

Optional columns include stable UID, IPA, gloss, part of speech, and examples. Preview reports row-level issues and duplicate identifiers. Missing UIDs are generated deterministically, including for non-ASCII lemmas. The final write runs in one SQLite transaction.

Dataset detail shows source, update time, word count, Start, Import / Update, Export CSV, Rename, and Delete. Import behavior is explicit:

Dataset list order is user-controlled through a pointer or touch drag handle, with arrow-key support. The ordered dataset IDs are stored as a user preference in `user.db`, so bundled content upgrades do not reset the order.

- **Add only** adds membership and new senses without changing existing senses.
- **Update existing** adds new entries and overwrites matching stable `sense_uid` content.
- **Replace dataset** replaces membership with the imported file and updates matching content.

CSV export writes the complete re-importable local dataset schema. No remote catalog or source exists.

There is no GitHub import, online catalog, or network request.

## 5. Learning flow

1. The user selects Unseen, Mistakes, or All and chooses 10, 20, or 50 words.
2. Resolve that collection from the selected dataset and answer history, randomize eligible items with the new session UUID, then apply the session limit. Mistake collections keep severity priority.
3. Build a question with one Chinese prompt and four distinct English choices when available. Otherwise use two self-assessment choices. Both refer to the same sense UID and use distinct option IDs. Option placement is pseudo-random per question but deterministic for submission validation.
4. Validate the selected option against the active question.
5. Write one answer-history event, measured answer latency, and checkpoint transactionally; stale or repeated submissions cannot create duplicates.
6. Return correctness, whether the word is new, the correct sense, pronunciation, gloss, and example.
7. Show answered/correct/wrong/new totals and allow immediate practice of this session's mistakes.
8. Recompute home and mistake views from recorded history.

Dataset practice, progress, mistakes, first encounters and daily unique counts group spellings with SQLite `lower(lemma)`. Search, export, `word_stat` and immutable answers retain each sense UID. During a rebuild, missing senses remain distinct by UID. The first event for a spelling is ordered by timestamp and event ID. Startup corrects older aggregates once under the user database migration backup.

After an answer, tapping or clicking any non-action area advances to the next question. Pronunciation, example, exit, and explicit Next controls retain their own actions. Study keyboard controls are `1`–`4`, `Space`, `R`, `S`, and `Esc`. Speech uses the operating system voice and never calls a cloud service.

## 6. UI design

The design system lives under `app-ui/src/design-system` and contains tokens, typography, motion, primitives, and reusable screen components. Radix primitives provide accessible select and dialog behavior; feature CSS stays close to each screen.

Responsive modes:

| Width | Navigation | Layout |
| --- | --- | --- |
| `< 640px` | Bottom navigation | Compact, safe-area padding, minimum 44×44 px targets |
| `640–1023px` | Top navigation | Medium centered content |
| `≥ 1024px` | Left rail | Wide desktop workspace |

Study hides global navigation so the question position remains stable. The UI supports pointer and touch input, visible keyboard focus, reduced motion, 200% text zoom, and no horizontal overflow.

Themes are `system`, `light`, and `dark`. The initial system theme is applied before React paints; the saved choice is then loaded from `user.db`. UI language is `system`, `en`, or `zh-CN`; switching language does not translate dataset content. Speech settings persist the `en-US` / `en-GB` pronunciation, voice style, and one of the four supported rates.

## 7. Article listening

The user imports a UTF-8 `.txt` or `.md` file. The Tauri adapter reads it locally, the application layer validates a 1–160 character title and 1–100,000 character body, and `user.db` stores it in the `article` table. Markdown is rendered as document structure rather than raw syntax.

The Listening screen provides 16 bundled bilingual packs with 267 common sentences, plus the local article library. The scene picker groups everyday speech, dining/stays/shopping, developer work, developer interviews, and personal articles. Developer packs cover daily work, planning, meetings, code review, debugging, common technical terms, experience interviews, technical interviews, and candidate questions. Built-in packs have deterministic IDs, are refreshed at startup, do not enter the sync journal, and cannot be deleted. The reader provides play, pause, resume, stop, and delete actions.

Listening narration converts Markdown to spoken paragraphs, omits list numbers and code blocks, and inserts a short pause between utterances. Native speech chooses the highest-quality locally installed voice that matches the requested locale and gender, then falls back to another available voice. Playback rates 0.5×, 1×, 1.5×, and 2× scale the platform's default rate within its supported range. Voice choices are male, female, American English (`en-US`), British English (`en-GB`), Hong Kong English (`en-HK`), Indian English (`en-IN`), and Japanese-style voice (`ja-JP`); unavailable voices fall back to a system voice. Enhanced or Premium system voices require a separate user download and remain offline at playback time.

Selecting an English word in an article performs a local Lexicon lookup. The result shows lemma, IPA, and Chinese gloss and can be added to My Vocabulary, which is a practiceable collection.

English-to-Chinese translation runs in the WebView with Bergamot. The compressed language model is bundled under `app-ui/public/models/en-zh`; translation requires no network, and article text never leaves the device. The translated Markdown is stored in `user.db`. Wide readers show English and Chinese side by side; compact iPhone readers stack them vertically. English, Chinese, or the bilingual document can be copied independently.

### Live vocabulary notebook

Datasets must expose a built-in **My Vocabulary Notebook** backed by current user
membership, not a periodically regenerated dataset. Existing and newly captured
words appear automatically, with paginated browsing, local pronunciation, saved
reading sources, membership removal, and direct practice through the ordinary
Dataset collection and session setup. The stable system dataset identifier is
`polarbear:my-vocabulary`; its membership is a live projection, not a second list.
Unknown terms become canonical local entries with empty definitions. They support
explicit self-assessment and subsequent editing through the same history engine.
Known dictionary entries are referenced rather than copied. Removal preserves
sources and answer history; duplicate senses of one word do not inflate counts.
The optional **Create Vocabulary Snapshot** action produces a fixed dataset and
is not required for normal notebook use. User schema 9 adds immutable request
receipts; pending legacy captures migrate after backups, retaining provenance.
No scheduler, remote service, or direct database access from Desktop is introduced. See
`docs/desktop-reading-bridge.md` for the API, refresh, and compatibility contract.

## 8. Lexicon search

Search is a prefix lookup over local `word` and `sense` records; exact matches rank first. SQL wildcard characters are escaped. Each result includes IPA, part of speech, Chinese gloss, primary example, dataset memberships, answered/correct/wrong counts, My Vocabulary state, and direct Practice.

Datasets can snapshot the current My Vocabulary membership into a user-named practice dataset. The snapshot keeps stable `sense_uid` references, participates in normal dataset export and bilateral sync, and does not change when My Vocabulary later changes; the user can generate another snapshot when needed.

### macOS menu-bar and Services integration

On macOS, closing the main window hides it while the process remains available from a menu-bar icon. Open and Quit are explicit menu items. The packaged app publishes two standard macOS Services for selected text: **Translate with Polarbear Vocab** and **Add Word to Polarbear Vocab**. A service provider reads only the text explicitly supplied by macOS, queues the request, opens the main WebView, and emits a signal. The UI drains the queue so cold-start requests are not lost.

Translation reuses the bundled offline English-to-Chinese model. Vocabulary insertion resolves the selected token against the local Polarbear Lexicon before writing My Vocabulary. The integration does not monitor the screen, accessibility tree, clipboard, or keystrokes. It is macOS-only; iPhone continues to use selection inside the Listening reader.

## 9. Backup and restore

Settings exports one `.polarbear-vocab-backup` ZIP containing exactly:

```text
manifest.json
content.db
user.db
```

The manifest contains `schema_version`, `app_version`, and `created_at`. Export uses SQLite's online backup API so WAL data is included consistently. Import rejects unknown entries, oversized files, invalid manifests, and incompatible database schemas. Before restore, the current databases are automatically exported; both restored databases remain behind the repository boundary.

Restore validates and migrates the extracted copy, resolves pending reading entries and rebuilds statistics before replacing live data. The receiving installation keeps its device identity and monotonic revision and peer cursors. When identities differ, the receiver rebuilds outgoing changes from the restored business records and discards the donor's transport metadata. Error recovery restores the exact safety snapshot without applying this reconciliation.

Application startup creates at most one managed automatic backup per 24 hours. Settings lists each restorable version with its creation time, size, and reason (`automatic`, `preRestore` or `preSync`) and can restore it directly. Managed versions live in the private `backups` directory. Retention protects the current copy and keeps up to 10 valid archives. Manual exports remain user-owned files.

## 10. iPhone native behavior

| Situation | Behavior |
| --- | --- |
| Import CSV/TXT/Markdown/backup | Tauri dialog opens the iOS Document Picker, copies the selected file into the app sandbox, then converts the returned `file://` URL to a local path |
| Call, Siri, or route interruption | AVFoundation owns interruption and route handling; if speech does not resume, the user can Stop and Play again. Automatic interruption recovery has not been verified on a physical iPhone |
| Screen lock or background | `AVAudioSessionCategoryPlayback` plus `UIBackgroundModes=audio` makes Listening speech eligible to continue; physical-device verification remains required |
| Quiz background/termination | Every accepted answer updates `study_session` and `session_item` in the same transaction; Home offers Resume for the newest incomplete session |
| Desktop/mobile transfer | Settings exchanges incremental merge packages through the system document picker; full backup import remains a separate replace operation |

The same typed commands and databases are used on desktop and iPhone. Mobile-specific behavior is native integration, not a separate product model.

## 11. Cross-device sync

The app must not copy a live `content.db` or `user.db` over another device. SQLite files cannot safely merge concurrent edits, and the devices may have different bundled content versions. Full Backup/Restore remains disaster recovery and replaces the destination state; sync is a separate merge operation.

The implementation is a bilateral incremental merge, not a primary-device snapshot copied over the other device. Each installation owns a stable `device_id` and stores, per peer, received and acknowledged content/user cursors plus applied package UUIDs. During an exchange, macOS exports changes made after iPhone's acknowledged cursor and iPhone exports changes made after macOS's acknowledged cursor. Both packages are imported, so changes created on either side survive. A later exchange advances both acknowledgements; replay remains idempotent.

The transport is a user-controlled `.polarbear-vocab-sync` ZIP through the macOS/iOS document picker. Files can move through AirDrop, Files, or iCloud Drive and require no Polarbear account or server. The archive contains exactly `manifest.json`, `content.json`, and `user.json`. The manifest contains format and schema versions, package/source-device UUIDs, content/user cursors, peer acknowledgements, creation time, and SHA-256 payload digests. Payloads contain:

- complete snapshots of changed user-created datasets, including senses and membership;
- changed articles, including Markdown, translation, and update metadata;
- My Vocabulary membership, immutable review events, and deletion tombstones.

Preloaded datasets are not copied; both devices receive them from the app bundle and refer to stable dataset and sense IDs. A custom dataset is the merge unit because its current senses do not have independent revision metadata. Articles remain independent merge units. Immutable `review_event` records merge by event UUID, while rebuildable statistics are recomputed after import. Imports are idempotent by package UUID. Mutable entries at or below the last received cursor for their source and database are skipped, even when a different package UUID carries the same revision. Acknowledgements still advance, and immutable events merge by UUID. Uncontested changes replace older revisions; a concurrent dataset or article edit is preserved as a clearly named conflict copy instead of silently losing either version. Tombstones remain in the change journal until the peer acknowledges their cursors.

When a new package carries the same answer UUID with different immutable fields, the entire import fails. A dataset snapshot can reference a bundled or local reading sense without replacing its owner or definition. A concurrent vocabulary save wins over a removal of the same sense. A removal made after seeing that save propagates normally.

Import validates archive structure, size limits and SHA-256 digests first. It locks content then user data, checks package identity and revisions, and creates a managed `preSync` recovery version for a new package. Each database has its own transaction. The locks cover both writes and any rollback on a reported error. Settings reports pending changes, known peers, progress, merge counts, and the last sync time.

One complete exchange is: macOS Export Changes → iPhone Import Changes → iPhone Export Changes → macOS Import Changes. The same sequence is repeated after either side changes data. A later automatic Apple-only transport may exchange the identical packages through an iCloud Drive app container when the app enters the foreground. That phase requires Apple iCloud entitlements and signing; the merge model and file format remain transport-independent.

## 12. Verification and release

Required local gate:

```bash
pnpm run check
pnpm run build
pnpm --filter @polarbear/vocab-ui run storybook:build
pnpm run test:visual
```

Coverage includes Rust domain/application/engine/storage tests, frontend locale/layout tests, ten screens at seven viewport sizes, dark appearance, axe WCAG checks, compact touch targets, focus visibility, 200% text zoom, and screenshot baselines under `docs/ui/screenshot-baselines`.

A `vMAJOR.MINOR.PATCH` tag is the release source of truth. CI validates the tag, injects the version, runs all gates, then builds platform artifacts. Release artifact paths are rooted at `target/release/bundle/`.

The tag workflow runs read-only quality, visual and universal macOS build jobs in parallel. The release host signs and notarizes the candidate and DMG, validates the app from both distribution formats, and publishes only after all three jobs succeed. See [macOS release](docs/macos-release.md). iOS distribution is separate.

## 13. Run and build

```bash
pnpm install
pnpm tauri dev
```

Build an installer with `pnpm tauri build`. See [中文用户手册](docs/zh-CN/user-guide.md) or [English User Guide](docs/user-guide.md).

For a USB-connected iPhone, use `pnpm tauri ios run`. Use `pnpm tauri ios build --open` to regenerate the iOS project resources and open Xcode. Both commands run the deterministic lexicon builder before packaging, so the iPhone and macOS receive the same seed database.
