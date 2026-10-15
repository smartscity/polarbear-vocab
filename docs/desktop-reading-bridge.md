# Desktop Reading Bridge v1

## Ownership

Desktop captures a selection; Vocab resolves dictionary senses and owns all writes.
The `ReadingService` application boundary serves the local bridge and native UI
commands. Storage implements `ReadingRepository`. No client reads a SQLite file.

## Transport

On Unix, Vocab listens at its canonical Tauri application data directory plus
`reading/v1.sock`. Directory permissions are 0700; socket permissions are 0600.
Only same-user local clients are trusted. The bridge starts with Vocab and stops
with its runtime; stale sockets are replaced, non-socket paths/symlinks rejected.
No TCP port, external dictionary, shell initialization or remote service is used.

Each connection carries one UTF-8 newline-delimited JSON request, at most 32 KiB.
Reads and writes have a two-second timeout. The current handler serializes requests.

```json
{"version":1,"operation":{"method":"lookup","query":"resilient"}}
```

Operations:

| Method | Payload | Successful result |
| --- | --- | --- |
| lookup | query | Array of existing LexiconEntryDto values |
| save | capture | Persisted ReadingRecord |
| remove | senseUid | null; remove word membership without deleting sources or history |
| speak | text | null, using the existing local speech service |

Success is `{ "version": 1, "result": ... }`. Failure is `{ "error": code }`;
codes include unsupportedVersion, invalidInput, notFound and operationFailed.
Do not log requests, article context or paths.

`ReadingCapture` uses camelCase fields: requestId, selectedText, senseUid (nullable),
sentence, title, filePath (nullable), heading, line (nullable). The response record
has a UUID id, capture, and RFC3339 createdAt. Request IDs are immutable retry keys.
Clients must not reuse a request ID for changed content. A SHA-256 fingerprint of
the capture excluding requestId deduplicates the same sense/source independently
of request retries. A null incoming senseUid is resolved by Vocab: dictionary-validated
matches first, otherwise a canonical local sense with an empty definition. Multiple
matches have a stable default; the Reader can explicitly select a different sense.
Successful saves always return a non-null senseUid and usable notebook membership.

## Safety and recovery

User schema version 9 adds reading_request receipts alongside reading_capture. The existing pre-migration backup and
transaction/restore procedure remains authoritative. Membership and source capture
commit atomically; invalid senses cannot leave partial membership or capture rows.
The existing membership sync journal is reused. Full database backups include source
history. Sync packages do not include source captures or private document paths.

On startup, legacy pending captures are resolved without deleting or rewriting their
source text. Both databases receive `.db.reading-backup` snapshots before migration;
an error restores both snapshots. Resolved rows are not processed again, so removal
is not undone by restart. A crash between content creation and membership insertion
can leave an unreferenced local sense, which the next attempt reuses by lemma.
Immutable per-request receipts separate retry from a new explicit re-add intent.
Old retries never restore removed membership; new request IDs can re-add it.
Sources are shown newest first, capped at 100 per sense/list without deleting older
history. The return-to-source command accepts only existing absolute .md/.markdown
paths from stored records and opens the registered Desktop bundle on macOS.

## Deliberate limits

Automatic background launch and return to source are macOS-only in this version.
Windows named-pipe/mobile handoff is deferred. Return opens the file without exact
sentence positioning; source relocation and cross-device source sync are deferred.
Suffix candidate lookup is not a morphological engine and cannot invent definitions.
The existing Services/listening selection workflows remain separate entry points.

## Live vocabulary notebook

The dataset query API includes **My Vocabulary Notebook** with stable ID
`polarbear:my-vocabulary`. It projects `my_vocabulary`, not a second stored word list
or a copy of dictionary content. Existing members appear without migration, including
words saved by Desktop, article reading, Services, or the Lexicon.

`list_my_vocabulary(offset)` calls `ReadingService::vocabulary` and returns
`VocabularyPage { items, total, offset, pageSize, hasMore }`. Each item contains
`senseUid`, `addedAt` (UTC Unix milliseconds), and an optional `LexiconEntryDto`.
Pages contain at most 50 entries ordered by descending addition time, then stable
sense UID. An out-of-range offset is clamped to the last page. Missing dictionary
entries remain visible and removable, but are skipped by new practice sessions;
source captures and history are not deleted.

Dataset listing, Home statistics, ordinary `CollectionSpec::Dataset` sessions,
filtered collections and mistake queries resolve the same live membership.
Notebook pagination deduplicates by normalized lemma, as does its study selection.
Sources for all senses of a word are shown together. Removal removes those memberships,
not their shared dictionary data. The legacy `MyVocabulary` collection remains supported.
The UI offers pronunciation, saved source sentences, membership removal, and the
ordinary dataset session setup. New sessions
resolve current membership; sessions already in progress retain their existing
snapshot. Removing membership never deletes dictionary entries, reading captures,
or append-only answer history. There is no separate Saved for later container.
Unknown words are valid entries with missing fields, not fabricated translations.
Their canonical ImportedSense fields can be edited locally without changing the UID;
bundled dictionary entries remain read-only to protect other datasets. Missing
quiz prompts or distractors use an explicitly labelled self-assessment card through
the same session/answer-history engine. No scheduler, mastery score or due date is added.

A successful bridge save or removal emits the payload-free Tauri `vocabulary-changed` event
after persistence. The notebook refreshes on this event, focus/visibility return,
and explicit refresh. Stale requests cannot overwrite newer results, and listeners
are disposed with the screen. Local membership changes emit the same event and the
dataset list refreshes too. Native editing uses `update_vocabulary_entry` through
ReadingService. No client accesses database files.

**Create Vocabulary Snapshot** retains the previous opt-in dataset operation. It
creates a fixed collection for separate practice and never auto-updates. The normal
save/view/practice workflow does not need this command.

## Verification

Cover exact phrases, dictionary-validated suffixes, multiple senses, unknown terms,
duplicate requests, changed-payload retry rejection, reopen persistence, invalid
sense rollback, pending migration, incomplete-entry enrichment and full backup restoration. Verify both UI
locales, explicit source opt-out and failure feedback from Desktop. A socket/DTO
fixture is not a substitute for testing both packaged applications on macOS.
