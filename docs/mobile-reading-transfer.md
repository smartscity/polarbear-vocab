# Mobile Reading Transfer

My Vocabulary now offers **Import reading words**. Select the JSON exported from
Polarbear Reader's Reading tools / Words waiting for Vocab / Export for Vocab.
No socket, server, cloud account or direct access to Reader storage is required.

The v1 envelope contains `schemaVersion: 1` and `captures`, using the existing
camelCase ReadingCapture contract. Imports accept 1-100 records and at most 2 MiB.
Request IDs must be UUIDs and unique within the file. `senseUid`, `filePath` and
`line` must be null or absent: the receiver never trusts incoming dictionary IDs
or sandbox paths. Existing field lengths and null-byte checks apply.

The application service validates all records before writing. Each record is saved
through the existing ReadingService/repository transaction. A storage failure can
leave an earlier record saved; importing the same file again is safe because the
existing request-ID and fingerprint rules prevent duplicate source records.

Imported records become canonical vocabulary entries immediately. Local dictionary
matches are reused; missing words retain empty definitions and can be completed later.
Reading context and My Vocabulary membership are committed atomically. This
does not create another dictionary dataset. No meaning is silently guessed.

Reader retains its pending records after exporting: sharing is not an import receipt.
The user can remove those local pending records after checking Vocab. App Groups,
background cross-app delivery and authenticated import receipts are not implemented.

Tests cover envelope versions, source-path rejection, duplicate IDs, size limits,
validation before writes, repeated imports, reopening, picker cancellation and UI
failure feedback. Signed-device Files access remains a manual acceptance step.
