use polarbear_vocab_application::{LexiconRepository, ReadingRepository};
use polarbear_vocab_domain::ReadingCapture;
use polarbear_vocab_storage_sqlite::{DatabasePaths, SqliteStore};
use rusqlite::Connection;

fn capture(id: &str) -> ReadingCapture {
    ReadingCapture {
        request_id: id.into(),
        selected_text: "resilient".into(),
        sense_uid: None,
        sentence: "A resilient system.".into(),
        title: "Reading".into(),
        file_path: Some("/Documents/English notes.md".into()),
        heading: "Systems".into(),
        line: Some(3),
    }
}

fn paths(directory: &std::path::Path) -> DatabasePaths {
    let content = directory.join("content.db");
    Connection::open(&content)
        .unwrap()
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS sense(uid TEXT PRIMARY KEY);
         INSERT OR IGNORE INTO sense VALUES ('sense-1');",
        )
        .unwrap();
    DatabasePaths {
        content,
        user: directory.join("user.db"),
    }
}

#[test]
fn retry_and_duplicate_capture_are_idempotent_after_reopening() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let first = {
        let store = SqliteStore::open(&paths).unwrap();
        let first = store.save_capture(&capture("request-1")).unwrap();
        assert_eq!(store.save_capture(&capture("request-1")).unwrap(), first);
        assert_eq!(store.save_capture(&capture("request-2")).unwrap(), first);
        first
    };
    let store = SqliteStore::open(&paths).unwrap();
    assert_eq!(store.list_captures(None).unwrap(), vec![first]);
    let mut other = capture("request-1");
    other.sentence = "A different source.".into();
    assert!(store.save_capture(&other).is_err());
}

#[test]
fn resolving_a_pending_capture_preserves_source_and_adds_vocabulary_atomically() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let store = SqliteStore::open(&paths).unwrap();
    let saved = store.save_capture(&capture("pending")).unwrap();
    assert!(store.resolve_capture(&saved.id, "missing").is_err());
    assert_eq!(store.list_captures(None).unwrap().len(), 1);
    store.resolve_capture(&saved.id, "sense-1").unwrap();
    assert!(store.list_captures(None).unwrap().is_empty());
    let records = store.list_captures(Some("sense-1")).unwrap();
    assert_eq!(records[0].capture.sentence, saved.capture.sentence);
    let user = Connection::open(&paths.user).unwrap();
    let count: i64 = user
        .query_row(
            "SELECT count(*) FROM my_vocabulary WHERE sense_uid = 'sense-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn invalid_sense_does_not_leave_a_capture_or_vocabulary_entry() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let store = SqliteStore::open(&paths).unwrap();
    let mut item = capture("invalid");
    item.sense_uid = Some("missing".into());
    assert!(store.save_capture(&item).is_err());
    assert!(store.list_captures(None).unwrap().is_empty());
    assert!(store.list_captures(Some("missing")).unwrap().is_empty());
}

#[test]
fn recapturing_a_removed_word_restores_membership_without_duplicating_the_source() {
    let directory = tempfile::tempdir().unwrap();
    let paths = paths(directory.path());
    let store = SqliteStore::open(&paths).unwrap();
    let mut item = capture("known");
    item.sense_uid = Some("sense-1".into());
    let first = store.save_capture(&item).unwrap();
    store.remove_from_my_vocabulary("sense-1").unwrap();
    item.request_id = "known-again".into();
    assert_eq!(store.save_capture(&item).unwrap(), first);
    assert_eq!(store.list_captures(Some("sense-1")).unwrap().len(), 1);
    let user = Connection::open(&paths.user).unwrap();
    let count: i64 = user
        .query_row(
            "SELECT count(*) FROM my_vocabulary WHERE sense_uid = 'sense-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}
