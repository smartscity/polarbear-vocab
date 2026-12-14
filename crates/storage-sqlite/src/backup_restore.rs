//! Full restores reconcile installation metadata on the extracted copy.
//! Internal rollback uses the exact safety snapshot and bypasses this reconciliation.
use std::path::Path;

use polarbear_vocab_application::ApplicationError;
use rusqlite::{Connection, MAIN_DB, OptionalExtension, Transaction, params};

use crate::{
    DatabasePaths, SqliteStore, backup::invalid_backup, database_error, history_stats, schema,
    sync_models::SyncCursor, sync_peer,
};

pub(super) fn prepare(
    directory: &Path,
    content: &Connection,
    user: &Connection,
) -> Result<(), ApplicationError> {
    let staged = SqliteStore::open_databases(&DatabasePaths {
        content: directory.join("content.db"),
        user: directory.join("user.db"),
    })?;
    reconcile_installation(&staged, content, user)?;
    // Legacy captures can generate new vocabulary revisions. Allocate them above
    // every revision the current installation could already have sent.
    staged.migrate_reading_entries()?;
    let staged_content = staged.content()?;
    let mut staged_user = staged.user()?;
    schema::in_immediate_transaction(&mut staged_user, |tx| {
        history_stats::rebuild_statistics(tx, &staged_content)
    })
    .map_err(database_error)
}

fn reconcile_installation(
    staged: &SqliteStore,
    content: &Connection,
    user: &Connection,
) -> Result<(), ApplicationError> {
    let other_device = schema::in_immediate_transaction(&mut *staged.user()?, |tx| {
        keep_revision_floor(tx, user)?;
        let other_device = keep_device_identity(tx, user)?;
        keep_peer_cursors(tx, user)?;
        if other_device {
            // A donor's journal includes revisions already removed by its own peers.
            // Only the extracted copy is rebased, leaving the source archive intact.
            tx.execute("DELETE FROM sync_change", [])?;
            schema::bootstrap_user_changes(tx)?;
        }
        Ok(other_device)
    })
    .map_err(database_error)?;
    schema::in_immediate_transaction(&mut *staged.content()?, |tx| {
        keep_revision_floor(tx, content)?;
        if other_device {
            tx.execute("DELETE FROM sync_change", [])?;
            crate::bootstrap_content_changes(tx)?;
        }
        Ok(())
    })
    .map_err(database_error)
}

fn keep_revision_floor(staged: &Connection, current: &Connection) -> rusqlite::Result<()> {
    // Empty restored journals can still have allocated revisions on the next restore.
    let floor: i64 = current.query_row(
        "SELECT MAX(COALESCE((SELECT MAX(seq) FROM sync_change), 0),
                    COALESCE((SELECT MAX(seq) FROM sqlite_sequence WHERE name = 'sync_change'), 0))",
        [],
        |row| row.get(0),
    )?;
    if floor == 0 {
        return Ok(());
    }
    let changed = staged.execute(
        "UPDATE sqlite_sequence SET seq = MAX(seq, ?1) WHERE name = 'sync_change'",
        [floor],
    )?;
    if changed == 0 {
        staged.execute(
            "INSERT INTO sqlite_sequence(name, seq) VALUES ('sync_change', ?1)",
            [floor],
        )?;
    }
    Ok(())
}

fn identity(connection: &Connection) -> rusqlite::Result<Option<(String, i64)>> {
    connection
        .query_row(
            "SELECT value_json, updated_at FROM setting WHERE key = 'sync_device_id'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
}

fn keep_device_identity(staged: &Connection, current: &Connection) -> rusqlite::Result<bool> {
    let local = identity(current)?;
    let source = identity(staged)?;
    if local.as_ref().map(|(id, _)| id) == source.as_ref().map(|(id, _)| id) {
        return Ok(false);
    }
    // Peer acknowledgements and applied package IDs belong to the sender's installation.
    staged.execute_batch(
        "DELETE FROM sync_peer;
         DELETE FROM sync_package;
         DELETE FROM setting WHERE key IN ('sync_device_id', 'last_sync_at');",
    )?;
    if let Some((id, updated_at)) = local {
        staged.execute(
            "INSERT INTO setting(key, value_json, updated_at) VALUES ('sync_device_id', ?1, ?2)",
            params![id, updated_at],
        )?;
    }
    Ok(true)
}

fn keep_peer_cursors(staged: &Transaction<'_>, current: &Connection) -> rusqlite::Result<()> {
    let mut peers = current.prepare(
        "SELECT device_id, received_content_cursor, received_user_cursor,
                acknowledged_content_cursor, acknowledged_user_cursor, updated_at
         FROM sync_peer",
    )?;
    let mut rows = peers.query([])?;
    while let Some(row) = rows.next()? {
        sync_peer::merge_cursors(
            staged,
            &row.get::<_, String>(0)?,
            SyncCursor {
                content: row.get(1)?,
                user: row.get(2)?,
            },
            SyncCursor {
                content: row.get(3)?,
                user: row.get(4)?,
            },
            row.get(5)?,
        )?;
    }
    Ok(())
}

pub(super) fn restore(
    content: &mut Connection,
    user: &mut Connection,
    directory: &Path,
) -> Result<(), ApplicationError> {
    for (connection, name) in [(content, "content.db"), (user, "user.db")] {
        connection
            .restore(MAIN_DB, directory.join(name), None::<fn(_)>)
            .map_err(database_error)?;
        check_integrity(connection)?;
    }
    Ok(())
}

pub(super) fn validate(directory: &Path) -> Result<(), ApplicationError> {
    let content = Connection::open(directory.join("content.db")).map_err(database_error)?;
    check_integrity(&content)?;
    let content_version = schema_version(&content)?;
    if content_version != "2" && content_version != "3" && content_version != "4" {
        return Err(invalid_backup("unsupported content database schema"));
    }
    check_required_tables(&content, &["dataset", "dataset_item", "word", "sense"])?;
    let user = Connection::open(directory.join("user.db")).map_err(database_error)?;
    check_integrity(&user)?;
    let user_version = schema_version(&user)?.parse::<u32>().unwrap_or_default();
    if user_version == 0 || user_version > 9 {
        return Err(invalid_backup("unsupported user database schema"));
    }
    check_required_tables(&user, &["study_session", "review_event", "setting"])?;
    Ok(())
}

fn check_required_tables(connection: &Connection, names: &[&str]) -> Result<(), ApplicationError> {
    for name in names {
        let exists = connection
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [name],
                |_| Ok(()),
            )
            .optional()
            .map_err(database_error)?
            .is_some();
        if !exists {
            return Err(invalid_backup("required database table is missing"));
        }
    }
    Ok(())
}

fn check_integrity(connection: &Connection) -> Result<(), ApplicationError> {
    let result: String = connection
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(database_error)?;
    if result != "ok" {
        return Err(invalid_backup("database integrity check failed"));
    }
    let violations: i64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .map_err(database_error)?;
    if violations > 0 {
        return Err(invalid_backup("database foreign-key check failed"));
    }
    Ok(())
}

fn schema_version(connection: &Connection) -> Result<String, ApplicationError> {
    connection
        .query_row(
            "SELECT value FROM schema_meta WHERE key = 'version'",
            [],
            |row| row.get(0),
        )
        .map_err(database_error)
}
