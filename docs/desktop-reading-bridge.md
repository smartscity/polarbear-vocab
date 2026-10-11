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
| speak | text | null, using the existing local speech service |

Success is `{ "version": 1, "result": ... }`. Failure is `{ "error": code }`;
codes include unsupportedVersion, invalidInput, notFound and operationFailed.
Do not log requests, article context or paths.

`ReadingCapture` uses camelCase fields: requestId, selectedText, senseUid (nullable),
sentence, title, filePath (nullable), heading, line (nullable). The response record
has a UUID id, capture, and RFC3339 createdAt. Request IDs are immutable retry keys.
Clients must not reuse a request ID for changed content. A SHA-256 fingerprint of
the capture excluding requestId deduplicates the same sense/source independently
of request retries. Unknown words use null senseUid and remain explicitly pending.

## Safety and recovery

User schema version 8 adds reading_capture. The existing pre-migration backup and
transaction/restore procedure remains authoritative. Membership and source capture
commit atomically; invalid senses cannot leave partial membership or capture rows.
The existing membership sync journal is reused. Full database backups include source
history. Sync packages do not include source captures or private document paths.

Pending captures can be assigned an explicit dictionary sense in the Lexicon UI;
assignment preserves original text/source and adds vocabulary in one transaction.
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

The Datasets screen includes a built-in **My Vocabulary Notebook**, selected when
the screen opens. It is a live view of `my_vocabulary`, not a stored dataset or a
copy of dictionary content. Existing members appear without migration, including
words saved by Desktop, article reading, Services, or the Lexicon.

`list_my_vocabulary(offset)` calls `ReadingService::vocabulary` and returns
`VocabularyPage { items, total, offset, pageSize, hasMore }`. Each item contains
`senseUid`, `addedAt` (UTC Unix milliseconds), and an optional `LexiconEntryDto`.
Pages contain at most 50 entries ordered by descending addition time, then stable
sense UID. An out-of-range offset is clamped to the last page. Missing dictionary
entries remain visible and removable, but are skipped by new practice sessions;
source captures and history are not deleted.

The UI offers pronunciation, saved source sentences, membership removal, and a
20-word session using the existing `CollectionSpec::MyVocabulary`. New sessions
resolve current membership; sessions already in progress retain their existing
snapshot. Removing membership never deletes dictionary entries, reading captures,
or append-only answer history. Unresolved captures remain in **Saved for later**;
explicit sense assignment refreshes the notebook and enables ordinary practice.

A successful bridge save emits the payload-free Tauri `vocabulary-changed` event
after persistence. The notebook refreshes on this event, focus/visibility return,
and explicit refresh. Stale requests cannot overwrite newer results, and listeners
are disposed with the screen. Other existing in-app entry points appear upon
returning to the notebook. No database schema or Desktop bridge request changes
are needed. No client accesses database files.

**Create Vocabulary Snapshot** retains the previous opt-in dataset operation. It
creates a fixed collection for separate practice and never auto-updates. The normal
save/view/practice workflow does not need this command.

## Verification

Cover exact phrases, dictionary-validated suffixes, multiple senses, unknown terms,
duplicate requests, changed-payload retry rejection, reopen persistence, invalid
sense rollback, pending resolution and full backup restoration. Verify both UI
locales, explicit source opt-out and failure feedback from Desktop. A socket/DTO
fixture is not a substitute for testing both packaged applications on macOS.
