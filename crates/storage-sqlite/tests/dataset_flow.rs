use polarbear_vocab_application::{
    ApplicationError, DatasetRepository, HomeQueryPort, LexiconRepository, MistakeQueryPort,
};
use polarbear_vocab_application::{ReadingRepository, StudyPort};
use polarbear_vocab_domain::{CollectionSpec, NOTEBOOK_DATASET_ID, ReadingCapture, ReadingRecord};
use polarbear_vocab_domain::{DatasetImportPlan, DatasetImportStrategy, ImportedSense};
use polarbear_vocab_storage_sqlite::{DatabasePaths, SqliteStore};
use rusqlite::{Connection, params};
use tempfile::TempDir;

fn reading_capture(request: &str, word: &str) -> ReadingCapture {
    ReadingCapture {
        request_id: request.into(),
        selected_text: word.into(),
        sense_uid: None,
        sentence: format!("Reading {word} today."),
        title: "Article".into(),
        heading: "Section".into(),
        file_path: Some("/Documents/article.md".into()),
        line: Some(3),
    }
}

#[test]
fn growth_with_multiple_senses_has_one_dataset_word_and_keeps_both_sources() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let dataset = store.create_dataset("Dictionary").unwrap();
    store
        .import_dataset(
            &dataset.id,
            &DatasetImportPlan {
                entries: vec![
                    imported_sense("growth.1", "growth", "增长；发展"),
                    imported_sense("growth.2", "growth", "生长"),
                ],
            },
            DatasetImportStrategy::AddOnly,
        )
        .unwrap();
    let first = store
        .save_capture(&reading_capture("growth-1", "growth"))
        .unwrap();
    assert_eq!(first.capture.sense_uid.as_deref(), Some("growth.1"));
    Connection::open(fixture.directory.path().join("user.db"))
        .unwrap()
        .execute(
            "UPDATE my_vocabulary SET added_at=1 WHERE sense_uid='growth.1'",
            [],
        )
        .unwrap();
    let mut second = reading_capture("growth-2", "growth");
    second.sense_uid = Some("growth.2".into());
    second.title = "Another article".into();
    store.save_capture(&second).unwrap();
    assert_eq!(store.list_vocabulary(0).unwrap().total, 1);
    assert_eq!(
        store.list_vocabulary(0).unwrap().items[0].sense_uid,
        "growth.1",
        "another source must not replace the original learning identity"
    );
    assert_eq!(
        store.get_home(NOTEBOOK_DATASET_ID).unwrap().progress.total,
        1
    );
    assert_eq!(store.list_captures(Some("growth.1")).unwrap().len(), 2);
    let snapshot = store.create_dataset_from_vocabulary("Reading").unwrap();
    assert_eq!(snapshot.word_count, 1);
    assert_eq!(store.get_home(&snapshot.id).unwrap().progress.total, 1);
    let session = store
        .start_collection(
            &CollectionSpec::Dataset {
                dataset_id: NOTEBOOK_DATASET_ID.into(),
            },
            None,
        )
        .unwrap();
    assert_eq!(session.total_count, 1);
    assert!(
        store
            .next_question(&session.collection_id)
            .unwrap()
            .is_some()
    );
    store.remove_from_my_vocabulary("growth.1").unwrap();
    assert_eq!(store.list_vocabulary(0).unwrap().total, 0);
    assert_eq!(store.list_captures(Some("growth.2")).unwrap().len(), 2);
    assert_eq!(store.get_home(&snapshot.id).unwrap().progress.total, 1);
    let saved: String = Connection::open(fixture.content_path())
        .unwrap()
        .query_row(
            "SELECT sense_uid FROM dataset_item WHERE dataset_id=?1",
            [&snapshot.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(saved, "growth.1");
}

fn import_bank_senses(store: &SqliteStore) -> String {
    let dataset = store.create_dataset("Dictionary").unwrap();
    let entries = vec![
        imported_sense("bank.1", "Bank", "institution"),
        imported_sense("bank.2", "bank", "river edge"),
    ];
    store
        .import_dataset(
            &dataset.id,
            &DatasetImportPlan { entries },
            DatasetImportStrategy::AddOnly,
        )
        .unwrap();
    dataset.id
}

fn answer_second_bank_sense_incorrectly(store: &SqliteStore) {
    let id = store
        .start_collection(
            &CollectionSpec::Custom {
                sense_uids: vec!["bank.2".into()],
            },
            None,
        )
        .unwrap()
        .collection_id;
    let question = store.next_question(&id).unwrap().unwrap();
    let wrong = question
        .options
        .iter()
        .find(|item| item.sense_uid != "bank.2")
        .unwrap();
    store
        .submit_answer(&id, &question.question_id, &wrong.option_id, None)
        .unwrap();
}

#[test]
fn an_existing_installation_repairs_legacy_counts_without_sync_or_restore() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let dataset_id = import_bank_senses(&store);
    answer_second_bank_sense_incorrectly(&store);
    let session = store
        .start_collection(&CollectionSpec::Dataset { dataset_id }, None)
        .unwrap();
    let id = session.collection_id;
    let question = store.next_question(&id).unwrap().unwrap();
    store
        .submit_answer(&id, &question.question_id, "bank.1", None)
        .unwrap();
    drop(store);
    let user = Connection::open(fixture.directory.path().join("user.db")).unwrap();
    user.execute_batch(
        "DELETE FROM schema_meta WHERE key = 'word_statistics';
         UPDATE study_session SET new_word_count = 1;
         UPDATE daily_stat SET unique_word_count = 2;",
    )
    .unwrap();
    drop(fixture.store());
    let counts: (u32, u32, u32) = user
        .query_row(
            "SELECT (SELECT SUM(new_word_count) FROM study_session),
                (SELECT MAX(unique_word_count) FROM daily_stat), COUNT(*) FROM review_event",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(counts, (1, 1, 2));
}

#[test]
fn csv_senses_share_word_progress_without_losing_entries_or_export_rows() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let dataset_id = import_bank_senses(&store);
    let path = fixture.directory.path().join("bank.csv");
    assert_eq!(
        store
            .export_dataset(&dataset_id, path.to_str().unwrap())
            .unwrap(),
        2
    );
    assert_eq!(store.search_lexicon("bank", 10).unwrap().len(), 2);
    let listed = store
        .list_datasets()
        .unwrap()
        .into_iter()
        .find(|row| row.id == dataset_id)
        .unwrap();
    assert_eq!(listed.word_count, 1);
    store.add_to_my_vocabulary("bank.1").unwrap();
    answer_second_bank_sense_incorrectly(&store);
    for dataset_id in [dataset_id.as_str(), NOTEBOOK_DATASET_ID] {
        let home = store.get_home(dataset_id).unwrap();
        assert_eq!(home.dataset.word_count, 1);
        assert_eq!((home.progress.total, home.progress.answered), (1, 1));
        let words = store.list_wrong_words(Some(dataset_id), 1, false).unwrap();
        assert_eq!(words[0].sense_uid, "bank.1");
    }
    let session = store
        .start_collection(&CollectionSpec::Dataset { dataset_id }, None)
        .unwrap();
    assert_eq!(session.total_count, 1);
    let question = store
        .next_question(&session.collection_id)
        .unwrap()
        .unwrap();
    assert_eq!(question.sense_uid, "bank.1");
    let result = store
        .submit_answer(
            &session.collection_id,
            &question.question_id,
            &question.sense_uid,
            None,
        )
        .unwrap();
    assert!(!result.was_new);
}

#[test]
fn updating_a_shared_lemma_preserves_other_senses_and_their_reading_sources() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let dataset = store.create_dataset("Dictionary").unwrap();
    Connection::open(fixture.content_path())
        .unwrap()
        .execute(
            "INSERT INTO sense VALUES (10, 'shared', 1, 1, 'verb', 'first', 'first', '', 'A1')",
            [],
        )
        .unwrap();
    store
        .save_capture(&reading_capture("original", "base1"))
        .unwrap();
    store
        .import_dataset(
            &dataset.id,
            &DatasetImportPlan {
                entries: vec![imported_sense("shared", "renamed", "edited")],
            },
            DatasetImportStrategy::UpdateExisting,
        )
        .unwrap();
    let page = store.list_vocabulary(0).unwrap();
    assert_eq!(page.items[0].entry.as_ref().unwrap().lemma, "base1");
    assert_eq!(
        store.search_lexicon("renamed", 1).unwrap()[0].sense_uid,
        "shared"
    );
    assert!(store.list_captures(Some("shared")).unwrap().is_empty());
    assert_eq!(store.list_captures(Some("base1.n.01")).unwrap().len(), 1);
}

#[test]
fn imported_questions_deduplicate_lemmas_across_senses() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let dataset = store.create_dataset("Dictionary").unwrap();
    let entries = vec![
        imported_sense("walk", "walk", "walking"),
        imported_sense("talk.1", "talk", "speak"),
        imported_sense("talk.2", "Talk", "say"),
        imported_sense("talk.3", "talk", "chat"),
    ];
    store
        .import_dataset(
            &dataset.id,
            &DatasetImportPlan { entries },
            DatasetImportStrategy::AddOnly,
        )
        .unwrap();
    let session = store
        .start_collection(
            &CollectionSpec::Custom {
                sense_uids: vec!["walk".into()],
            },
            None,
        )
        .unwrap();
    let question = store
        .next_question(&session.collection_id)
        .unwrap()
        .unwrap();
    assert!(!question.self_assessment);
    let words: std::collections::HashSet<_> = question
        .options
        .iter()
        .map(|option| option.lemma.to_lowercase())
        .collect();
    assert_eq!(words.len(), 4);

    // Existing databases may already contain three edges for the same spelling.
    Connection::open(fixture.content_path())
        .unwrap()
        .execute_batch(
            "DELETE FROM distractor_edge WHERE prompt_sense_uid='walk';
             INSERT INTO distractor_edge SELECT 'walk', uid, 1, 'legacy'
             FROM sense WHERE uid LIKE 'talk.%';",
        )
        .unwrap();
    assert!(
        store
            .next_question(&session.collection_id)
            .unwrap()
            .unwrap()
            .self_assessment
    );
}

#[test]
fn insufficient_distractors_allow_local_entry_enrichment_and_self_assessment() {
    let fixture = Fixture::new();
    Connection::open(fixture.content_path())
        .unwrap()
        .execute("DELETE FROM sense WHERE id > 1", [])
        .unwrap();
    let store = fixture.store();
    store
        .save_capture(&reading_capture("new", "neologism"))
        .unwrap();
    let mut entry = store.list_vocabulary(0).unwrap().items[0]
        .editable_entry
        .clone()
        .unwrap();
    entry.quiz_prompt_zh = "new expression".into();
    store.update_entry(&entry).unwrap();
    let session = store
        .start_collection(&CollectionSpec::MyVocabulary, None)
        .unwrap();
    let question = store
        .next_question(&session.collection_id)
        .unwrap()
        .unwrap();
    assert_eq!(question.sense_uid, entry.sense_uid);
    assert!(question.self_assessment);
    let answer = store
        .submit_answer(
            &session.collection_id,
            &question.question_id,
            &question.options[1].option_id,
            None,
        )
        .unwrap();
    assert!(!answer.correct);
    assert_eq!(answer.selected_sense_uid, entry.sense_uid);
    let selected: String = Connection::open(fixture.directory.path().join("user.db"))
        .unwrap()
        .query_row(
            "SELECT selected_sense_uid FROM review_event WHERE correct=0",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(selected, entry.sense_uid);
}

#[test]
fn reading_favorite_is_a_live_dataset_with_persistent_learning_and_sources() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let capture = reading_capture("first", "base1");
    let record = store.save_capture(&capture).unwrap();
    assert_eq!(record.capture.sense_uid.as_deref(), Some("base1.n.01"));
    assert!(store.list_captures(None).unwrap().is_empty());
    assert_eq!(
        store.get_home(NOTEBOOK_DATASET_ID).unwrap().progress.total,
        1
    );
    let mut other = capture.clone();
    other.request_id = "second".into();
    other.title = "Another article".into();
    store.save_capture(&other).unwrap();
    assert_eq!(store.list_vocabulary(0).unwrap().total, 1);
    assert_eq!(store.list_captures(Some("base1.n.01")).unwrap().len(), 2);
    let session = store
        .start_collection(
            &CollectionSpec::Dataset {
                dataset_id: NOTEBOOK_DATASET_ID.into(),
            },
            None,
        )
        .unwrap();
    let question = store
        .next_question(&session.collection_id)
        .unwrap()
        .unwrap();
    store
        .submit_answer(
            &session.collection_id,
            &question.question_id,
            &question.sense_uid,
            None,
        )
        .unwrap();
    store.finish_session(&session.session_id).unwrap();
    drop(store);
    let store = fixture.store();
    assert_eq!(
        store
            .get_home(NOTEBOOK_DATASET_ID)
            .unwrap()
            .progress
            .answered,
        1
    );
    store.remove_from_my_vocabulary("base1.n.01").unwrap();
    store.save_capture(&capture).unwrap();
    assert_eq!(
        store.list_vocabulary(0).unwrap().total,
        0,
        "an old retry must not undo removal"
    );
    let mut recapture = capture;
    recapture.request_id = "new-intent".into();
    store.save_capture(&recapture).unwrap();
    assert_eq!(store.list_vocabulary(0).unwrap().total, 1);
    assert_eq!(
        store
            .get_home(NOTEBOOK_DATASET_ID)
            .unwrap()
            .progress
            .answered,
        1
    );
}

#[test]
fn incomplete_words_are_canonical_entries_and_old_pending_records_migrate_once() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let record = store
        .save_capture(&reading_capture("unknown", "neologism"))
        .unwrap();
    let uid = record.capture.sense_uid.unwrap();
    let page = store.list_vocabulary(0).unwrap();
    assert_eq!(page.total, 1);
    assert!(
        page.items[0].entry.as_ref().unwrap().zh_gloss.is_empty(),
        "do not fabricate a definition"
    );
    let session = store
        .start_collection(
            &CollectionSpec::Dataset {
                dataset_id: NOTEBOOK_DATASET_ID.into(),
            },
            None,
        )
        .unwrap();
    let question = store
        .next_question(&session.collection_id)
        .unwrap()
        .unwrap();
    assert!(question.self_assessment);
    assert_eq!(question.sense_uid, uid);
    let mut enriched = page.items[0].editable_entry.clone().unwrap();
    enriched.gloss_zh = "新词".into();
    enriched.quiz_prompt_zh = "新造的词".into();
    enriched.part_of_speech = "noun".into();
    store.update_entry(&enriched).unwrap();
    assert_eq!(store.list_vocabulary(0).unwrap().items[0].sense_uid, uid);
    assert_eq!(
        store.list_vocabulary(0).unwrap().items[0]
            .entry
            .as_ref()
            .unwrap()
            .zh_gloss,
        "新词"
    );
    let mut bundled = enriched.clone();
    bundled.sense_uid = "base1.n.01".into();
    bundled.lemma = "base1".into();
    assert!(
        store.update_entry(&bundled).is_err(),
        "enrichment must not overwrite bundled dictionaries"
    );
    let legacy = ReadingRecord {
        id: "legacy".into(),
        capture: reading_capture("legacy-request", "base2"),
        created_at: "2026-01-01T00:00:00Z".into(),
    };
    Connection::open(fixture.directory.path().join("user.db"))
        .unwrap()
        .execute(
            "INSERT INTO reading_capture VALUES (?1, ?2, 'legacy-fingerprint', NULL, ?3)",
            params![
                legacy.id,
                legacy.capture.request_id,
                serde_json::to_string(&legacy).unwrap()
            ],
        )
        .unwrap();
    drop(store);
    let store = fixture.store();
    assert!(store.list_captures(None).unwrap().is_empty());
    assert_eq!(store.list_vocabulary(0).unwrap().total, 2);
    assert_eq!(
        store.list_captures(Some("base2.n.01")).unwrap()[0]
            .capture
            .sentence,
        legacy.capture.sentence
    );
    assert!(
        fixture
            .directory
            .path()
            .join("user.db.reading-backup")
            .is_file()
    );
    store.remove_from_my_vocabulary("base2.n.01").unwrap();
    drop(store);
    assert_eq!(
        fixture.store().list_vocabulary(0).unwrap().total,
        1,
        "migration must not resurrect removals"
    );
}

#[test]
fn dataset_crud_and_import_are_persisted() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let created = store.create_dataset("Travel").unwrap();
    let plan = DatasetImportPlan {
        entries: vec![imported_sense("travel.v.01", "travel", "旅行")],
    };

    let first = store
        .import_dataset(&created.id, &plan, DatasetImportStrategy::AddOnly)
        .unwrap();
    let second = store
        .import_dataset(&created.id, &plan, DatasetImportStrategy::UpdateExisting)
        .unwrap();
    store.rename_dataset(&created.id, "Travel English").unwrap();

    assert_eq!(first.inserted_senses, 1);
    assert_eq!(second.updated_senses, 1);
    let dataset = store
        .list_datasets()
        .unwrap()
        .into_iter()
        .find(|dataset| dataset.id == created.id)
        .unwrap();
    assert_eq!(dataset.name, "Travel English");
    assert_eq!(dataset.word_count, 1);
    let export_path = fixture.directory.path().join("travel.csv");
    assert_eq!(
        store
            .export_dataset(&created.id, export_path.to_str().unwrap())
            .unwrap(),
        1
    );
    let exported = std::fs::read_to_string(export_path).unwrap();
    assert!(exported.contains("sense_uid,lemma,pos,quiz_prompt_zh"));
    assert!(exported.contains("travel.v.01,travel,verb"));
    store.delete_dataset(&created.id).unwrap();
    assert!(
        store
            .list_datasets()
            .unwrap()
            .iter()
            .all(|dataset| dataset.id != created.id)
    );
}

#[test]
fn import_strategies_add_update_and_replace_as_requested() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let dataset = store.create_dataset("Lifecycle").unwrap();
    let original = DatasetImportPlan {
        entries: vec![imported_sense("shared.v.01", "share", "原始")],
    };
    store
        .import_dataset(&dataset.id, &original, DatasetImportStrategy::AddOnly)
        .unwrap();
    let changed = DatasetImportPlan {
        entries: vec![imported_sense("shared.v.01", "share", "更新")],
    };

    store
        .import_dataset(&dataset.id, &changed, DatasetImportStrategy::AddOnly)
        .unwrap();
    assert_eq!(gloss(&fixture.content_path(), "shared.v.01"), "原始");
    store
        .import_dataset(&dataset.id, &changed, DatasetImportStrategy::UpdateExisting)
        .unwrap();
    assert_eq!(gloss(&fixture.content_path(), "shared.v.01"), "更新");
    let replacement = DatasetImportPlan {
        entries: vec![imported_sense("new.v.01", "renew", "替换")],
    };
    store
        .import_dataset(
            &dataset.id,
            &replacement,
            DatasetImportStrategy::ReplaceDataset,
        )
        .unwrap();

    let summary = store
        .list_datasets()
        .unwrap()
        .into_iter()
        .find(|candidate| candidate.id == dataset.id)
        .unwrap();
    assert_eq!(summary.word_count, 1);
}

#[test]
fn dataset_order_is_persisted_in_user_data() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let first = store.create_dataset("First").unwrap();
    let second = store.create_dataset("Second").unwrap();

    store
        .reorder_datasets(&[second.id.clone(), first.id.clone()])
        .unwrap();

    let ids: Vec<String> = store
        .list_datasets()
        .unwrap()
        .into_iter()
        .map(|dataset| dataset.id)
        .collect();
    assert_eq!(
        ids,
        [
            second.id.clone(),
            first.id.clone(),
            NOTEBOOK_DATASET_ID.into()
        ]
    );
    drop(store);
    let reopened_ids: Vec<String> = fixture
        .store()
        .list_datasets()
        .unwrap()
        .into_iter()
        .map(|dataset| dataset.id)
        .collect();
    assert_eq!(
        reopened_ids,
        [second.id, first.id, NOTEBOOK_DATASET_ID.into()]
    );
}

#[test]
fn dataset_order_rejects_incomplete_lists() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let first = store.create_dataset("First").unwrap();
    store.create_dataset("Second").unwrap();

    assert!(store.reorder_datasets(&[first.id]).is_err());
}

#[test]
fn my_vocabulary_can_be_snapshotted_as_a_dataset() {
    let fixture = Fixture::new();
    let store = fixture.store();
    store.add_to_my_vocabulary("base1.n.01").unwrap();
    store.add_to_my_vocabulary("base3.n.01").unwrap();

    let dataset = store
        .create_dataset_from_vocabulary("My Vocabulary Practice")
        .unwrap();

    assert_eq!(dataset.word_count, 2);
    let count: u32 = Connection::open(fixture.content_path())
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM dataset_item WHERE dataset_id = ?1",
            [&dataset.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 2);
}

#[test]
fn empty_vocabulary_cannot_create_a_dataset() {
    let fixture = Fixture::new();
    let store = fixture.store();

    assert_eq!(
        store.create_dataset_from_vocabulary("Empty"),
        Err(ApplicationError::Conflict(
            "my vocabulary is empty".to_owned()
        ))
    );
}

fn gloss(path: &std::path::Path, sense_uid: &str) -> String {
    Connection::open(path)
        .unwrap()
        .query_row(
            "SELECT zh_gloss FROM sense WHERE uid = ?1",
            [sense_uid],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn missing_dataset_rolls_back_the_complete_import() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let plan = DatasetImportPlan {
        entries: vec![imported_sense("rollback.v.01", "rollback", "回滚")],
    };

    assert!(
        store
            .import_dataset("missing", &plan, DatasetImportStrategy::UpdateExisting)
            .is_err()
    );

    let connection = Connection::open(fixture.content_path()).unwrap();
    let inserted: u32 = connection
        .query_row(
            "SELECT COUNT(*) FROM sense WHERE uid = 'rollback.v.01'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(inserted, 0);
}

fn imported_sense(uid: &str, lemma: &str, gloss: &str) -> ImportedSense {
    ImportedSense {
        sense_uid: uid.to_owned(),
        lemma: lemma.to_owned(),
        part_of_speech: "verb".to_owned(),
        quiz_prompt_zh: gloss.to_owned(),
        gloss_zh: gloss.to_owned(),
        ipa_us: String::new(),
        ipa_uk: String::new(),
        example_en: format!("We {lemma} today."),
        example_zh: "示例。".to_owned(),
    }
}

struct Fixture {
    directory: TempDir,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        create_content(&directory.path().join("content.db"));
        Self { directory }
    }

    fn content_path(&self) -> std::path::PathBuf {
        self.directory.path().join("content.db")
    }

    fn store(&self) -> SqliteStore {
        SqliteStore::open(&DatabasePaths {
            content: self.content_path(),
            user: self.directory.path().join("user.db"),
        })
        .unwrap()
    }
}

fn create_content(path: &std::path::Path) {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(
        "CREATE TABLE source(id INTEGER PRIMARY KEY, name TEXT, license TEXT, url TEXT, attribution TEXT);
         CREATE TABLE dataset(id TEXT PRIMARY KEY, name TEXT, created_at INTEGER, preloaded INTEGER);
         CREATE TABLE word(id INTEGER PRIMARY KEY, uid TEXT UNIQUE, lemma TEXT, frequency_rank INTEGER);
         CREATE TABLE sense(id INTEGER PRIMARY KEY, uid TEXT UNIQUE, word_id INTEGER, source_id INTEGER, pos TEXT, quiz_prompt_zh TEXT, zh_gloss TEXT, en_definition TEXT, cefr TEXT);
         CREATE TABLE pronunciation(id INTEGER PRIMARY KEY, sense_id INTEGER, accent TEXT, ipa TEXT, UNIQUE(sense_id, accent));
         CREATE TABLE example(id INTEGER PRIMARY KEY, sense_id INTEGER, sentence_en TEXT, sentence_zh TEXT, is_primary INTEGER);
         CREATE TABLE dataset_item(dataset_id TEXT, sense_uid TEXT, sequence INTEGER, PRIMARY KEY(dataset_id, sense_uid));
         CREATE TABLE distractor_edge(prompt_sense_uid TEXT, candidate_sense_uid TEXT, score REAL, reason TEXT, PRIMARY KEY(prompt_sense_uid, candidate_sense_uid));
         INSERT INTO source VALUES (1, 'Fixture', 'CC0-1.0', NULL, 'Fixture');",
    ).unwrap();
    for index in 1..=4 {
        connection
            .execute(
                "INSERT INTO word VALUES (?1, ?2, ?3, ?1)",
                params![index, format!("base{index}.word"), format!("base{index}")],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO sense VALUES (?1, ?2, ?1, 1, 'noun', ?3, ?3, '', 'A1')",
                params![index, format!("base{index}.n.01"), format!("基础{index}")],
            )
            .unwrap();
    }
}
