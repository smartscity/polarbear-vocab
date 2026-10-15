use polarbear_vocab_application::{LexiconRepository, ReadingRepository};
use polarbear_vocab_domain::ReadingCapture;
use polarbear_vocab_storage_sqlite::{DatabasePaths, SqliteStore};
use rusqlite::{Connection, params};

fn fixture(directory: &std::path::Path) -> DatabasePaths {
    let paths = DatabasePaths {
        content: directory.join("content.db"),
        user: directory.join("user.db"),
    };
    let content = Connection::open(&paths.content).unwrap();
    content.execute_batch(
        "CREATE TABLE source(id INTEGER PRIMARY KEY, name TEXT);
         CREATE TABLE word(id INTEGER PRIMARY KEY, lemma TEXT);
         CREATE TABLE sense(id INTEGER PRIMARY KEY, uid TEXT UNIQUE, word_id INTEGER, pos TEXT, zh_gloss TEXT, source_id INTEGER, quiz_prompt_zh TEXT);
         CREATE TABLE pronunciation(sense_id INTEGER, accent TEXT, ipa TEXT);
         CREATE TABLE example(sense_id INTEGER, is_primary INTEGER, sentence_en TEXT, sentence_zh TEXT);",
    ).unwrap();
    for id in 1..=105 {
        content
            .execute(
                "INSERT INTO word VALUES (?1, ?2)",
                params![id, format!("word{id}")],
            )
            .unwrap();
        content
            .execute(
                "INSERT INTO sense VALUES (?1, ?2, ?1, 'noun', 'definition', NULL, 'definition')",
                params![id, format!("sense-{id:03}")],
            )
            .unwrap();
    }
    paths
}

fn capture(id: &str, sense_uid: Option<&str>) -> ReadingCapture {
    ReadingCapture {
        request_id: id.into(),
        selected_text: "word1".into(),
        sense_uid: sense_uid.map(str::to_owned),
        sentence: "The original sentence.".into(),
        title: "Article".into(),
        file_path: None,
        heading: String::new(),
        line: None,
    }
}

#[test]
fn reading_saves_and_resolution_appear_without_creating_a_dataset() {
    let directory = tempfile::tempdir().unwrap();
    let paths = fixture(directory.path());
    {
        let store = SqliteStore::open(&paths).unwrap();
        assert_eq!(store.list_vocabulary(0).unwrap().total, 0);
        store
            .save_capture(&capture("known", Some("sense-001")))
            .unwrap();
        store
            .save_capture(&capture("retry", Some("sense-001")))
            .unwrap();
        let pending = store.save_capture(&capture("unknown", None)).unwrap();
        let page = store.list_vocabulary(0).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].entry.as_ref().unwrap().lemma, "word1");
        assert!(page.items[0].entry.as_ref().unwrap().in_my_vocabulary);
        store.resolve_capture(&pending.id, "sense-002").unwrap();
        assert_eq!(store.list_vocabulary(0).unwrap().total, 2);
    }
    let reopened = SqliteStore::open(&paths).unwrap();
    assert_eq!(reopened.list_vocabulary(0).unwrap().total, 2);
    assert!(reopened.list_captures(None).unwrap().is_empty());
}

#[test]
fn removal_preserves_reading_sources_and_unavailable_entries_remain_visible() {
    let directory = tempfile::tempdir().unwrap();
    let paths = fixture(directory.path());
    let store = SqliteStore::open(&paths).unwrap();
    store
        .save_capture(&capture("known", Some("sense-001")))
        .unwrap();
    Connection::open(&paths.content)
        .unwrap()
        .execute("DELETE FROM sense WHERE uid = 'sense-001'", [])
        .unwrap();
    let page = store.list_vocabulary(0).unwrap();
    assert_eq!(page.total, 1);
    assert!(page.items[0].entry.is_none());
    store.remove_from_my_vocabulary("sense-001").unwrap();
    assert_eq!(store.list_vocabulary(0).unwrap().total, 0);
    assert_eq!(
        store.list_captures(Some("sense-001")).unwrap()[0]
            .capture
            .sentence,
        "The original sentence."
    );
}

#[test]
fn paging_is_bounded_stable_and_recovers_after_last_page_removal() {
    let directory = tempfile::tempdir().unwrap();
    let paths = fixture(directory.path());
    let store = SqliteStore::open(&paths).unwrap();
    for id in 1..=105 {
        store
            .add_to_my_vocabulary(&format!("sense-{id:03}"))
            .unwrap();
    }
    Connection::open(&paths.user)
        .unwrap()
        .execute("UPDATE my_vocabulary SET added_at = 100", [])
        .unwrap();
    let first = store.list_vocabulary(0).unwrap();
    let second = store.list_vocabulary(50).unwrap();
    let last = store.list_vocabulary(u32::MAX).unwrap();
    assert_eq!(
        (first.items.len(), second.items.len(), last.items.len()),
        (50, 50, 5)
    );
    assert_eq!(first.page_size, 50);
    assert_eq!(last.offset, 100);
    assert!(!last.has_more);
    let ids: std::collections::BTreeSet<_> = first
        .items
        .iter()
        .chain(&second.items)
        .chain(&last.items)
        .map(|item| &item.sense_uid)
        .collect();
    assert_eq!(ids.len(), 105);
    assert_eq!(first.items[0].sense_uid, "sense-001");
    for item in last.items {
        store.remove_from_my_vocabulary(&item.sense_uid).unwrap();
    }
    assert_eq!(store.list_vocabulary(100).unwrap().offset, 50);
}
