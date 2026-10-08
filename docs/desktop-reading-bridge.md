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

## Verification

Cover exact phrases, dictionary-validated suffixes, multiple senses, unknown terms,
duplicate requests, changed-payload retry rejection, reopen persistence, invalid
sense rollback, pending resolution and full backup restoration. Verify both UI
locales, explicit source opt-out and failure feedback from Desktop. A socket/DTO
fixture is not a substitute for testing both packaged applications on macOS.
