use super::*;
use polarbear_vocab_application::{ArticleRepository, HomeQueryPort, SyncRepository};
use polarbear_vocab_domain::{ReadingCapture, ReadingRecord};

const VERSION: &str = "0.1.0";

fn snapshot(fixture: &Fixture, store: &SqliteStore) -> String {
    let path = fixture
        .directory
        .path()
        .join("manual.polarbear-vocab-backup");
    let path = path.to_str().unwrap();
    store.export_backup(path, VERSION).unwrap();
    path.into()
}

fn changes(fixture: &Fixture, store: &SqliteStore, name: &str) -> String {
    let path = fixture
        .directory
        .path()
        .join(format!("{name}.polarbear-vocab-sync"));
    let path = path.to_str().unwrap();
    store.export_sync(path, VERSION).unwrap();
    path.into()
}

#[test]
fn restoring_another_installation_keeps_the_receiver_identity() {
    let source_fixture = Fixture::new();
    let target_fixture = Fixture::new();
    let peer_fixture = Fixture::new();
    let source = source_fixture.store();
    let target = target_fixture.store();
    let peer_package = changes(&peer_fixture, &peer_fixture.store(), "peer");
    source.import_sync(&peer_package, VERSION).unwrap();
    let target_id = target.sync_status().unwrap().device_id;
    let backup = snapshot(&source_fixture, &source);
    target.import_backup(&backup, VERSION).unwrap();

    let status = target.sync_status().unwrap();
    assert_eq!(status.device_id, target_id);
    assert_eq!(status.peer_count, 0);
    assert!(status.last_sync_at.is_none());
    source.save_article("After backup", "Fresh text.").unwrap();
    let next = changes(&source_fixture, &source, "next");
    assert_eq!(target.import_sync(&next, VERSION).unwrap().article_count, 1);
    assert_eq!(
        target_fixture.store().sync_status().unwrap().device_id,
        target_id
    );
}

#[test]
fn restoring_an_older_snapshot_never_reuses_exported_revisions() {
    let source_fixture = Fixture::new();
    let target_fixture = Fixture::new();
    let source = source_fixture.store();
    let target = target_fixture.store();
    let source_id = source.sync_status().unwrap().device_id;
    let backup = snapshot(&source_fixture, &source);
    source.create_dataset("Before rollback").unwrap();
    source.save_article("Before rollback", "One.").unwrap();
    let first = changes(&source_fixture, &source, "first");
    target.import_sync(&first, VERSION).unwrap();
    let ack = changes(&target_fixture, &target, "acknowledge");
    source.import_sync(&ack, VERSION).unwrap();
    assert_eq!(source.sync_status().unwrap().pending_change_count, 0);

    // A second restore sees empty journals with nonzero sequence high-water marks.
    source.import_backup(&backup, VERSION).unwrap();
    source.import_backup(&backup, VERSION).unwrap();
    assert_eq!(source.sync_status().unwrap().device_id, source_id);
    source.create_dataset("After rollback").unwrap();
    source.save_article("After rollback", "Two.").unwrap();
    assert_eq!(source.sync_status().unwrap().pending_change_count, 2);
    let next = changes(&source_fixture, &source, "next");
    let merged = target.import_sync(&next, VERSION).unwrap();
    assert_eq!((merged.dataset_count, merged.article_count), (1, 1));
    assert_eq!(target.list_articles().unwrap().len(), 2);
}

#[test]
fn older_snapshot_cannot_reenable_replay_of_a_stale_peer_revision() {
    let sender_fixture = Fixture::new();
    let receiver_fixture = Fixture::new();
    let sender = sender_fixture.store();
    let receiver = receiver_fixture.store();
    receiver.sync_status().unwrap();
    let backup = snapshot(&receiver_fixture, &receiver);
    let article = sender.save_article("Deleted", "Old text.").unwrap();
    let delayed = changes(&sender_fixture, &sender, "delayed");
    sender.delete_article(&article.id).unwrap();
    let latest = changes(&sender_fixture, &sender, "latest");
    receiver.import_sync(&latest, VERSION).unwrap();

    receiver.import_backup(&backup, VERSION).unwrap();
    receiver.import_sync(&delayed, VERSION).unwrap();
    assert!(receiver.list_articles().unwrap().is_empty());
}

fn legacy_backup(fixture: &Fixture, corrupt: bool) -> String {
    let store = fixture.store();
    let record = ReadingRecord {
        id: "legacy".into(),
        capture: ReadingCapture {
            request_id: "legacy-request".into(),
            selected_text: "neologism".into(),
            sense_uid: None,
            sentence: "A new word.".into(),
            title: "Example".into(),
            file_path: None,
            heading: String::new(),
            line: None,
        },
        created_at: "2026-01-01T00:00:00Z".into(),
    };
    let payload = if corrupt {
        "broken".into()
    } else {
        serde_json::to_string(&record).unwrap()
    };
    let user = Connection::open(fixture.directory.path().join("user.db")).unwrap();
    user.execute_batch(
        "DROP TABLE reading_request; UPDATE schema_meta SET value='8' WHERE key='version'",
    )
    .unwrap();
    user.execute(
        "INSERT INTO reading_capture VALUES ('legacy', 'legacy-request', 'fingerprint', NULL, ?1)",
        [payload],
    )
    .unwrap();
    snapshot(fixture, &store)
}

#[test]
fn restoring_history_recovers_missing_statistics_without_rewriting_events() {
    let source = Fixture::new();
    let destination = Fixture::new();
    let original = source.store();
    let user = Connection::open(source.directory.path().join("user.db")).unwrap();
    user.execute_batch(
        "INSERT INTO study_session(id, collection_type, collection_spec_json, started_at)
           VALUES ('session', 'custom', '{}', 1);
         INSERT INTO review_event(id, session_id, sense_uid, collection_type, answered_at,
                                  correct, latency_ms, options_json)
           VALUES ('answer', 'session', 'old-sense', 'custom', 1000, 0, 750, '[]');
         DROP TABLE word_stat;
         DROP TABLE daily_stat;
         UPDATE schema_meta SET value='8' WHERE key='version';",
    )
    .unwrap();
    let backup = snapshot(&source, &original);
    destination.store().import_backup(&backup, VERSION).unwrap();
    let restored = Connection::open(destination.directory.path().join("user.db")).unwrap();
    let counts: (i64, i64, i64, i64, i64) = restored
        .query_row(
            "SELECT (SELECT COUNT(*) FROM review_event WHERE id='answer' AND latency_ms=750),
                (SELECT wrong_count FROM word_stat WHERE sense_uid='old-sense'),
                (SELECT SUM(attempt_count) FROM daily_stat),
                attempt_count, new_word_count FROM study_session WHERE id='session'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(counts, (1, 1, 1, 1, 1));
}

#[test]
fn legacy_pending_reading_is_available_immediately_after_restore() {
    let source = Fixture::new();
    let destination = Fixture::new();
    let store = destination.store();
    store
        .import_backup(&legacy_backup(&source, false), VERSION)
        .unwrap();
    assert!(store.list_captures(None).unwrap().is_empty());
    let page = store.list_vocabulary(0).unwrap();
    assert_eq!(page.total, 1);
    let uid = &page.items[0].sense_uid;
    assert_eq!(store.list_captures(Some(uid)).unwrap()[0].id, "legacy");
    drop(store);
    assert_eq!(destination.store().list_vocabulary(0).unwrap().total, 1);
}

#[test]
fn failed_legacy_reading_migration_leaves_both_live_databases_untouched() {
    let source = Fixture::new();
    let destination = Fixture::new();
    let store = destination.store();
    let original = store.create_dataset("Keep me").unwrap();
    store.save_article("Keep article", "My text.").unwrap();
    let status = store.sync_status().unwrap();
    assert!(
        store
            .import_backup(&legacy_backup(&source, true), VERSION)
            .is_err()
    );
    assert_eq!(store.sync_status().unwrap(), status);
    assert_eq!(store.list_articles().unwrap()[0].title, "Keep article");
    assert!(
        store
            .list_datasets()
            .unwrap()
            .iter()
            .any(|item| item.id == original.id)
    );
}

#[test]
fn foreign_restore_exports_live_objects_without_replaying_the_donor_journal() {
    let source_fixture = Fixture::new();
    let target_fixture = Fixture::new();
    let peer_fixture = Fixture::new();
    let source = source_fixture.store();
    let target = target_fixture.store();
    let peer = peer_fixture.store();
    let deleted = source.save_article("Removed", "By peer.").unwrap();
    let sent = changes(&source_fixture, &source, "initial");
    peer.import_sync(&sent, VERSION).unwrap();
    peer.delete_article(&deleted.id).unwrap();
    let response = changes(&peer_fixture, &peer, "deleted");
    source.import_sync(&response, VERSION).unwrap();
    assert!(source.list_articles().unwrap().is_empty());
    source.save_article("Kept", "Live text.").unwrap();
    source.create_dataset("From backup").unwrap();

    target.create_dataset("Already acknowledged").unwrap();
    target.save_article("Local", "Old text.").unwrap();
    let previous = changes(&target_fixture, &target, "before");
    peer.import_sync(&previous, VERSION).unwrap();
    let ack = changes(&peer_fixture, &peer, "ack");
    target.import_sync(&ack, VERSION).unwrap();
    assert_eq!(target.sync_status().unwrap().pending_change_count, 0);

    let backup = snapshot(&source_fixture, &source);
    target.import_backup(&backup, VERSION).unwrap();
    let path = target_fixture
        .directory
        .path()
        .join("recovered.polarbear-vocab-sync");
    let result = target.export_sync(path.to_str().unwrap(), VERSION).unwrap();
    assert_eq!((result.dataset_count, result.article_count), (1, 1));
    let received = peer.import_sync(path.to_str().unwrap(), VERSION).unwrap();
    assert_eq!((received.dataset_count, received.article_count), (1, 1));
}
