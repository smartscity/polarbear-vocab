use std::path::{Path, PathBuf};

use polarbear_vocab_application::{
    ArticleRepository, DatasetRepository, HomeQueryPort, LexiconRepository, ReadingRepository,
    StudyPort, SyncRepository,
};
use polarbear_vocab_domain::{
    CollectionSpec, DatasetImportPlan, DatasetImportStrategy, ImportedSense, ReadingCapture,
};
use polarbear_vocab_storage_sqlite::{DatabasePaths, SqliteStore};
use rusqlite::{Connection, params};
use tempfile::TempDir;

fn exchange(fixture: &Fixture, source: &SqliteStore, target: &SqliteStore, name: &str) {
    let archive = fixture.sync_path(name);
    source.export_sync(path(&archive), "0.3.3").unwrap();
    target.import_sync(path(&archive), "0.3.3").unwrap();
}

#[test]
fn a_concurrent_resave_survives_a_remove_and_a_later_informed_remove_wins() {
    for remove_arrives_first in [true, false] {
        let fixture = Fixture::new();
        let mac = fixture.store("mac");
        let phone = fixture.store("phone");
        let uid = "word1.n.01";
        mac.add_to_my_vocabulary(uid).unwrap();
        exchange(&fixture, &mac, &phone, "initial");
        exchange(&fixture, &phone, &mac, "ack");
        mac.remove_from_my_vocabulary(uid).unwrap();
        phone.remove_from_my_vocabulary(uid).unwrap();
        phone.add_to_my_vocabulary(uid).unwrap();
        let (first, second) = if remove_arrives_first {
            (&mac, &phone)
        } else {
            (&phone, &mac)
        };
        exchange(&fixture, first, second, "first");
        exchange(&fixture, second, first, "second");
        exchange(&fixture, first, second, "acknowledge");
        for store in [&mac, &phone] {
            assert!(store.search_lexicon("word1", 1).unwrap()[0].in_my_vocabulary);
        }
        mac.remove_from_my_vocabulary(uid).unwrap();
        exchange(&fixture, &mac, &phone, "informed-delete");
        assert!(!phone.search_lexicon("word1", 1).unwrap()[0].in_my_vocabulary);
    }
}

#[test]
fn returning_a_renamed_snapshot_preserves_local_reading_edits_and_ownership() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    let capture = ReadingCapture {
        request_id: uuid::Uuid::new_v4().to_string(),
        selected_text: "newterm".into(),
        sense_uid: None,
        sentence: "A newterm.".into(),
        title: "Article".into(),
        file_path: None,
        heading: String::new(),
        line: None,
    };
    mac.save_capture(&capture).unwrap();
    let snapshot = mac.create_dataset_from_vocabulary("Snapshot").unwrap();
    exchange(&fixture, &mac, &phone, "snapshot");
    let mut local = mac
        .list_vocabulary(0)
        .unwrap()
        .items
        .remove(0)
        .editable_entry
        .unwrap();
    local.gloss_zh = "Local correction".into();
    mac.update_entry(&local).unwrap();
    phone.rename_dataset(&snapshot.id, "New name").unwrap();
    exchange(&fixture, &phone, &mac, "renamed");
    let item = mac.list_vocabulary(0).unwrap().items.remove(0);
    assert_eq!(item.editable_entry, Some(local));
    assert_eq!(mac.get_home(&snapshot.id).unwrap().dataset.name, "New name");
}

#[test]
fn a_returning_snapshot_cannot_replace_a_locally_bundled_definition() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    let uid = "word1.n.01";
    mac.add_to_my_vocabulary(uid).unwrap();
    mac.create_dataset_from_vocabulary("Snapshot").unwrap();
    let local = Connection::open(fixture.directory.path().join("phone/content.db")).unwrap();
    local
        .execute(
            "UPDATE sense SET zh_gloss='Updated in this edition' WHERE uid=?1",
            [uid],
        )
        .unwrap();
    exchange(&fixture, &mac, &phone, "snapshot");
    let entry = phone.search_lexicon("word1", 1).unwrap().remove(0);
    assert_eq!(entry.zh_gloss, "Updated in this edition");
    assert!(entry.in_my_vocabulary);
}

#[test]
fn a_reused_answer_id_with_changed_content_cannot_be_silently_acknowledged() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    answer_one_word(&mac);
    exchange(&fixture, &mac, &phone, "original");
    let source = Connection::open(fixture.directory.path().join("mac/user.db")).unwrap();
    // Simulate a damaged source that reuses the same event ID.
    source
        .execute("UPDATE review_event SET latency_ms = latency_ms + 1", [])
        .unwrap();
    create_dataset(&mac, "Must roll back", "other.n.01");
    let archive = fixture.sync_path("damaged");
    mac.export_sync(path(&archive), "0.3.3").unwrap();
    assert!(phone.import_sync(path(&archive), "0.3.3").is_err());
    assert!(!dataset_names(&phone).contains(&"Must roll back".to_owned()));
    assert_eq!(phone.get_home("test").unwrap().totals.explored, 1);
    let target = Connection::open(fixture.directory.path().join("phone/user.db")).unwrap();
    let latency: i64 = target
        .query_row("SELECT latency_ms FROM review_event", [], |r| r.get(0))
        .unwrap();
    assert_eq!(latency, 900);
}

#[test]
fn sync_rebuild_counts_the_same_spelling_once_even_across_different_sense_ids() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    for uid in ["word1.n.01", "word2.n.01"] {
        let session = mac
            .start_collection(
                &CollectionSpec::Custom {
                    sense_uids: vec![uid.to_owned()],
                },
                None,
            )
            .unwrap();
        let question = mac.next_question(&session.collection_id).unwrap().unwrap();
        mac.submit_answer(&session.collection_id, &question.question_id, uid, Some(50))
            .unwrap();
    }
    let local = Connection::open(fixture.directory.path().join("phone/content.db")).unwrap();
    local
        .execute("UPDATE word SET lemma = 'WORD1' WHERE id = 2", [])
        .unwrap();
    exchange(&fixture, &mac, &phone, "attempts");
    let user = Connection::open(fixture.directory.path().join("phone/user.db")).unwrap();
    let counts: (u32, u32, u32, u32) = user.query_row(
        "SELECT (SELECT COUNT(*) FROM review_event), (SELECT COUNT(*) FROM word_stat),
            (SELECT SUM(new_word_count) FROM study_session), (SELECT SUM(unique_word_count) FROM daily_stat)",
        [],|r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
    ).unwrap();
    assert_eq!(counts, (2, 2, 1, 1));
}

#[test]
fn delayed_packages_cannot_revert_newer_changes_or_resurrect_deleted_items() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    let dataset = create_dataset(&mac, "Original", "travel.v.01");
    let article = mac.save_article("Old", "Delete me.").unwrap();
    mac.add_to_my_vocabulary("word1.n.01").unwrap();
    let older = fixture.sync_path("older");
    mac.export_sync(path(&older), "0.3.2").unwrap();
    mac.rename_dataset(&dataset, "New name").unwrap();
    mac.delete_article(&article.id).unwrap();
    mac.remove_from_my_vocabulary("word1.n.01").unwrap();
    let newer = fixture.sync_path("newer");
    mac.export_sync(path(&newer), "0.3.2").unwrap();

    phone.import_sync(path(&newer), "0.3.3").unwrap();
    let result = phone.import_sync(path(&older), "0.3.3").unwrap();

    assert!(dataset_names(&phone).contains(&"New name".to_owned()));
    assert!(article_titles(&phone).is_empty());
    assert!(!phone.search_lexicon("word1", 1).unwrap()[0].in_my_vocabulary);
    assert_eq!((result.dataset_count, result.article_count), (0, 0));
    assert!(
        phone
            .import_sync(path(&older), "0.3.3")
            .unwrap()
            .already_applied
    );
}

#[test]
fn repeated_exports_preserve_local_edits_without_spurious_conflicts() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    let dataset = create_dataset(&mac, "Original", "travel.v.01");
    let first = fixture.sync_path("first");
    mac.export_sync(path(&first), "0.3.2").unwrap();
    phone.import_sync(path(&first), "0.3.3").unwrap();
    phone.rename_dataset(&dataset, "My edit").unwrap();
    mac.save_article("New article", "Another change.").unwrap();
    let next = fixture.sync_path("next");
    mac.export_sync(path(&next), "0.3.2").unwrap();
    let result = phone.import_sync(path(&next), "0.3.3").unwrap();
    assert_eq!(result.conflict_count, 0);
    assert_eq!(result.dataset_count, 0);
    assert_eq!(article_titles(&phone), ["New article"]);
    assert!(dataset_names(&phone).contains(&"My edit".to_owned()));
}

#[test]
fn bundled_dataset_edits_do_not_block_sync_of_custom_datasets() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    mac.rename_dataset("test", "Local label").unwrap();
    create_dataset(&mac, "Custom", "custom.n.01");
    let changes = fixture.sync_path("custom");
    assert_eq!(mac.sync_status().unwrap().pending_change_count, 1);
    assert_eq!(
        mac.export_sync(path(&changes), "0.3.3")
            .unwrap()
            .dataset_count,
        1
    );
    phone.import_sync(path(&changes), "0.3.3").unwrap();
    assert!(dataset_names(&phone).contains(&"Custom".to_owned()));
    assert_eq!(phone.get_home("test").unwrap().dataset.name, "Test");
}

#[test]
fn a_custom_dataset_cannot_replace_bundled_membership_on_another_device() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    let dataset = create_dataset(&mac, "Travel", "travel.v.01");
    let db = Connection::open(fixture.directory.path().join("phone/content.db")).unwrap();
    db.execute("UPDATE dataset SET id = ?1 WHERE id = 'test'", [&dataset])
        .unwrap();
    db.execute(
        "UPDATE dataset_item SET dataset_id = ?1 WHERE dataset_id = 'test'",
        [&dataset],
    )
    .unwrap();
    let changes = fixture.sync_path("changes");
    mac.export_sync(path(&changes), "0.3.3").unwrap();
    assert!(phone.import_sync(path(&changes), "0.3.3").is_err());
    let home = phone.get_home(&dataset).unwrap();
    assert_eq!(home.dataset.name, "Test");
    assert_eq!(home.progress.total, 5);
    assert_eq!(phone.sync_status().unwrap().peer_count, 0);
}

#[test]
fn two_devices_exchange_incremental_changes_in_both_directions() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    let travel = create_dataset(&mac, "Travel", "travel.v.01");
    let article = mac
        .save_article("Mac article", "Created on macOS.")
        .unwrap();
    mac.save_article_translation(&article.id, "在 macOS 上创建。")
        .unwrap();
    mac.add_to_my_vocabulary("word1.n.01").unwrap();
    answer_one_word(&mac);
    let first = fixture.sync_path("mac-1");

    let exported = mac.export_sync(path(&first), "0.2.7").unwrap();
    let imported = phone.import_sync(path(&first), "0.2.7").unwrap();

    assert_eq!(exported.dataset_count, 1);
    assert_eq!(imported.review_event_count, 1);
    assert_eq!(phone.get_home("test").unwrap().totals.explored, 1);
    let user = Connection::open(fixture.directory.path().join("phone/user.db")).unwrap();
    let counts: (u32, u32, u32, u32) = user
        .query_row(
            "SELECT attempt_count, correct_count, wrong_count, new_word_count FROM study_session",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(counts, (1, 1, 0, 1));
    assert_eq!(
        phone.list_articles().unwrap()[0].translated_body.as_deref(),
        Some("在 macOS 上创建。")
    );
    assert!(phone.search_lexicon("word1", 1).unwrap()[0].in_my_vocabulary);
    phone.remove_from_my_vocabulary("word1.n.01").unwrap();
    phone.rename_dataset(&travel, "Travel from phone").unwrap();
    create_dataset(&phone, "Phone words", "phone.n.01");
    phone
        .save_article("Phone article", "Created on iPhone.")
        .unwrap();
    mac.save_article("Second Mac article", "Only this is new.")
        .unwrap();

    let second = fixture.sync_path("phone-1");
    phone.export_sync(path(&second), "0.2.7").unwrap();
    mac.import_sync(path(&second), "0.2.7").unwrap();
    let third = fixture.sync_path("mac-2");
    let incremental = mac.export_sync(path(&third), "0.2.7").unwrap();
    phone.import_sync(path(&third), "0.2.7").unwrap();

    assert_eq!(incremental.dataset_count, 0);
    assert_eq!(incremental.article_count, 1);
    assert_eq!(incremental.review_event_count, 0);
    assert_eq!(dataset_names(&mac), dataset_names(&phone));
    assert_eq!(article_titles(&mac), article_titles(&phone));
    assert!(!mac.search_lexicon("word1", 1).unwrap()[0].in_my_vocabulary);
    assert!(
        mac.import_sync(path(&second), "0.2.7")
            .unwrap()
            .already_applied
    );
}

#[test]
fn concurrent_dataset_edits_are_preserved_as_conflict_copies() {
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    let dataset_id = create_dataset(&mac, "Shared", "shared.v.01");
    let initial = fixture.sync_path("initial");
    mac.export_sync(path(&initial), "0.2.7").unwrap();
    phone.import_sync(path(&initial), "0.2.7").unwrap();
    mac.rename_dataset(&dataset_id, "Mac edit").unwrap();
    phone.rename_dataset(&dataset_id, "Phone edit").unwrap();
    let mac_change = fixture.sync_path("mac-change");
    let phone_change = fixture.sync_path("phone-change");
    mac.export_sync(path(&mac_change), "0.2.7").unwrap();
    phone.export_sync(path(&phone_change), "0.2.7").unwrap();

    let mac_result = mac.import_sync(path(&phone_change), "0.2.7").unwrap();
    let phone_result = phone.import_sync(path(&mac_change), "0.2.7").unwrap();

    assert_eq!(mac_result.conflict_count, 1);
    assert_eq!(phone_result.conflict_count, 1);
    assert!(dataset_names(&mac).iter().any(|name| name == "Mac edit"));
    assert!(
        dataset_names(&mac)
            .iter()
            .any(|name| name.contains("Conflict from"))
    );
}

fn create_dataset(store: &SqliteStore, name: &str, sense_uid: &str) -> String {
    let dataset = store.create_dataset(name).unwrap();
    store
        .import_dataset(
            &dataset.id,
            &DatasetImportPlan {
                entries: vec![ImportedSense {
                    sense_uid: sense_uid.to_owned(),
                    lemma: sense_uid.split('.').next().unwrap().to_owned(),
                    part_of_speech: "noun".to_owned(),
                    quiz_prompt_zh: name.to_owned(),
                    gloss_zh: name.to_owned(),
                    ipa_us: String::new(),
                    ipa_uk: String::new(),
                    example_en: String::new(),
                    example_zh: String::new(),
                }],
            },
            DatasetImportStrategy::ReplaceDataset,
        )
        .unwrap();
    dataset.id
}

fn answer_one_word(store: &SqliteStore) {
    let session = store
        .start_collection(
            &CollectionSpec::Dataset {
                dataset_id: "test".to_owned(),
            },
            Some(1),
        )
        .unwrap();
    let question = store
        .next_question(&session.collection_id)
        .unwrap()
        .unwrap();
    let answer = question
        .options
        .iter()
        .find(|option| option.sense_uid == question.sense_uid)
        .unwrap();
    store
        .submit_answer(
            &session.collection_id,
            &question.question_id,
            &answer.option_id,
            Some(900),
        )
        .unwrap();
}

fn dataset_names(store: &SqliteStore) -> Vec<String> {
    let mut names: Vec<String> = store
        .list_datasets()
        .unwrap()
        .into_iter()
        .filter(|dataset| !dataset.preloaded)
        .map(|dataset| dataset.name)
        .collect();
    names.sort();
    names
}

fn article_titles(store: &SqliteStore) -> Vec<String> {
    let mut titles: Vec<String> = store
        .list_articles()
        .unwrap()
        .into_iter()
        .map(|article| article.title)
        .collect();
    titles.sort();
    titles
}

struct Fixture {
    directory: TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().unwrap(),
        }
    }

    fn store(&self, device: &str) -> SqliteStore {
        let directory = self.directory.path().join(device);
        std::fs::create_dir_all(&directory).unwrap();
        let content = directory.join("content.db");
        create_content(&content);
        SqliteStore::open(&DatabasePaths {
            content,
            user: directory.join("user.db"),
        })
        .unwrap()
    }

    fn sync_path(&self, name: &str) -> PathBuf {
        self.directory
            .path()
            .join(format!("{name}.polarbear-vocab-sync"))
    }
}

fn create_content(path: &Path) {
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE source(id INTEGER PRIMARY KEY, name TEXT, license TEXT, url TEXT, attribution TEXT);
             CREATE TABLE dataset(id TEXT PRIMARY KEY, name TEXT, created_at INTEGER, preloaded INTEGER);
             CREATE TABLE word(id INTEGER PRIMARY KEY, uid TEXT UNIQUE, lemma TEXT, frequency_rank INTEGER);
             CREATE TABLE sense(id INTEGER PRIMARY KEY, uid TEXT UNIQUE, word_id INTEGER, source_id INTEGER, pos TEXT, quiz_prompt_zh TEXT, zh_gloss TEXT, en_definition TEXT, cefr TEXT);
             CREATE TABLE pronunciation(id INTEGER PRIMARY KEY, sense_id INTEGER, accent TEXT, ipa TEXT, UNIQUE(sense_id, accent));
             CREATE TABLE example(id INTEGER PRIMARY KEY, sense_id INTEGER, sentence_en TEXT, sentence_zh TEXT, is_primary INTEGER);
             CREATE TABLE dataset_item(dataset_id TEXT, sense_uid TEXT, sequence INTEGER, PRIMARY KEY(dataset_id, sense_uid));
             CREATE TABLE distractor_edge(prompt_sense_uid TEXT, candidate_sense_uid TEXT, score REAL, reason TEXT);
             INSERT INTO source VALUES (1, 'Fixture', 'CC0-1.0', NULL, 'Fixture');
             INSERT INTO dataset VALUES ('test', 'Test', 0, 1);",
        )
        .unwrap();
    for index in 1..=5 {
        let uid = format!("word{index}.n.01");
        connection
            .execute(
                "INSERT INTO word VALUES (?1, ?2, ?3, ?1)",
                params![index, format!("word{index}.word"), format!("word{index}")],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO sense VALUES (?1, ?2, ?1, 1, 'noun', ?3, ?3, '', 'A1')",
                params![index, uid, format!("提示{index}")],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO dataset_item VALUES ('test', ?1, ?2)",
                params![uid, index],
            )
            .unwrap();
    }
    for prompt in 1..=5 {
        for offset in 1..=3 {
            let candidate = (prompt + offset - 1) % 5 + 1;
            connection
                .execute(
                    "INSERT INTO distractor_edge VALUES (?1, ?2, 1.0, 'fixture')",
                    params![
                        format!("word{prompt}.n.01"),
                        format!("word{candidate}.n.01")
                    ],
                )
                .unwrap();
        }
    }
}

fn path(value: &Path) -> &str {
    value.to_str().unwrap()
}

#[test]
fn simultaneous_imports_commit_once_and_produce_one_safety_copy() {
    use polarbear_vocab_application::BackupRepository;
    let fixture = Fixture::new();
    let mac = fixture.store("mac");
    let phone = fixture.store("phone");
    mac.save_article("Only once", "Offline import.").unwrap();
    let file = fixture.sync_path("parallel");
    mac.export_sync(path(&file), "0.3.3").unwrap();
    let start = std::sync::Barrier::new(2);
    let import = || {
        start.wait();
        phone.import_sync(path(&file), "0.3.3").unwrap()
    };
    let (a, b) = std::thread::scope(|scope| {
        let other = scope.spawn(import);
        (import(), other.join().unwrap())
    });
    assert_ne!(a.already_applied, b.already_applied);
    assert_eq!(a.article_count + b.article_count, 1);
    assert_eq!(phone.list_backup_versions().unwrap().len(), 1);
    assert_eq!(article_titles(&phone), ["Only once"]);
}
