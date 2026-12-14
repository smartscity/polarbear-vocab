use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use chrono::{SecondsFormat, Utc};
use polarbear_vocab_application::{ApplicationError, BackupRepository};
use polarbear_vocab_domain::{BackupManifest, BackupStatusDto, BackupVersionDto, RestoreResultDto};
use rusqlite::{Connection, MAIN_DB, OptionalExtension, params};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{SqliteStore, backup_restore, backup_versions, database_error};

const BACKUP_FORMAT: &str = "polarbear-vocab-backup";
const BACKUP_SCHEMA_VERSION: u32 = 1;
const MAX_DATABASE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

impl BackupRepository for SqliteStore {
    fn backup_status(&self) -> Result<BackupStatusDto, ApplicationError> {
        let user = self.user()?;
        let value = user
            .query_row(
                "SELECT value_json FROM setting WHERE key = 'last_backup_at'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(database_error)?;
        Ok(BackupStatusDto {
            last_backup_at: value.and_then(|json| serde_json::from_str(&json).ok()),
        })
    }

    fn ensure_automatic_backup(
        &self,
        app_version: &str,
    ) -> Result<Vec<BackupVersionDto>, ApplicationError> {
        let versions = backup_versions::list(&self.paths.user)?;
        if backup_versions::automatic_due(&versions) {
            let path = backup_versions::new_path(&self.paths.user, "automatic")?;
            self.export_backup(&path.to_string_lossy(), app_version)?;
            backup_versions::prune(&self.paths.user, &path)?;
            return backup_versions::list(&self.paths.user);
        }
        Ok(versions)
    }

    fn list_backup_versions(&self) -> Result<Vec<BackupVersionDto>, ApplicationError> {
        backup_versions::list(&self.paths.user)
    }

    fn export_backup(
        &self,
        path: &str,
        app_version: &str,
    ) -> Result<BackupStatusDto, ApplicationError> {
        let snapshot = snapshot_databases(&*self.content()?, &*self.user()?)?;
        let created_at = save_snapshot(&snapshot, Path::new(path), app_version)?;
        record_last_backup(&*self.user()?, &created_at)?;
        Ok(BackupStatusDto {
            last_backup_at: Some(created_at),
        })
    }

    fn import_backup(
        &self,
        path: &str,
        app_version: &str,
    ) -> Result<RestoreResultDto, ApplicationError> {
        let extracted = tempfile::tempdir().map_err(io_error)?;
        extract_archive(Path::new(path), &extracted)?;
        backup_restore::validate(extracted.path())?;
        // No local writes can slip between the safety snapshot and the restore or rollback.
        let mut content = self.content()?;
        let mut user = self.user()?;
        backup_restore::prepare(extracted.path(), &content, &user)?;
        let automatic_path = backup_versions::new_path(&self.paths.user, "pre-restore")?;
        self.with_safety_copy(
            &mut content,
            &mut user,
            &automatic_path,
            app_version,
            |content, user| backup_restore::restore(content, user, extracted.path()),
        )?;
        Ok(RestoreResultDto {
            automatic_backup_path: automatic_path.to_string_lossy().into_owned(),
        })
    }

    fn restore_backup_version(
        &self,
        id: &str,
        app_version: &str,
    ) -> Result<RestoreResultDto, ApplicationError> {
        let path = backup_versions::resolve(&self.paths.user, id)?;
        self.import_backup(&path.to_string_lossy(), app_version)
    }
}

impl SqliteStore {
    // Both database locks stay held from the snapshot through commit or rollback, so
    // a failed operation cannot undo a successful concurrent reading-bridge save.
    pub(super) fn with_safety_copy<T>(
        &self,
        content: &mut Connection,
        user: &mut Connection,
        path: &Path,
        app_version: &str,
        operation: impl FnOnce(&mut Connection, &mut Connection) -> Result<T, ApplicationError>,
    ) -> Result<T, ApplicationError> {
        let safety = snapshot_databases(content, user)?;
        let created_at = save_snapshot(&safety, path, app_version)?;
        backup_versions::prune(&self.paths.user, path)?;
        let result = operation(content, user).and_then(|value| {
            record_last_backup(user, &created_at)?;
            Ok(value)
        });
        if let Err(error) = &result {
            backup_restore::restore(content, user, safety.path()).map_err(|rollback| {
                ApplicationError::Infrastructure(format!(
                    "import failed ({error}); rollback failed ({rollback}); safety backup is {}",
                    path.display()
                ))
            })?;
        }
        result
    }
}

fn snapshot_databases(
    content: &Connection,
    user: &Connection,
) -> Result<TempDir, ApplicationError> {
    let snapshot = tempfile::tempdir().map_err(io_error)?;
    for (connection, name) in [(content, "content.db"), (user, "user.db")] {
        let path = snapshot.path().join(name);
        connection
            .backup(MAIN_DB, &path, None)
            .map_err(database_error)?;
        if path.metadata().map_err(io_error)?.len() > MAX_DATABASE_BYTES {
            return Err(invalid_backup("database exceeds the restore size limit"));
        }
    }
    Ok(snapshot)
}

fn save_snapshot(
    snapshot: &TempDir,
    path: &Path,
    app_version: &str,
) -> Result<String, ApplicationError> {
    let manifest = BackupManifest {
        format: BACKUP_FORMAT.to_owned(),
        schema_version: BACKUP_SCHEMA_VERSION,
        app_version: app_version.to_owned(),
        created_at: now(),
    };
    write_archive(
        path,
        &manifest,
        &snapshot.path().join("content.db"),
        &snapshot.path().join("user.db"),
    )?;
    Ok(manifest.created_at)
}

fn record_last_backup(user: &Connection, created_at: &str) -> Result<(), ApplicationError> {
    user.execute(
        "INSERT INTO setting(key, value_json, updated_at) VALUES ('last_backup_at', ?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json,
            updated_at = excluded.updated_at",
        params![
            serde_json::to_string(created_at).map_err(json_error)?,
            Utc::now().timestamp_millis()
        ],
    )
    .map_err(database_error)?;
    Ok(())
}

fn write_archive(
    destination: &Path,
    manifest: &BackupManifest,
    content: &Path,
    user: &Path,
) -> Result<(), ApplicationError> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(io_error)?;
    }
    let temporary =
        tempfile::NamedTempFile::new_in(destination.parent().unwrap_or_else(|| Path::new(".")))
            .map_err(io_error)?;
    let file = temporary.reopen().map_err(io_error)?;
    let mut archive = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    archive
        .start_file("manifest.json", options)
        .map_err(zip_error)?;
    archive
        .write_all(&serde_json::to_vec_pretty(manifest).map_err(json_error)?)
        .map_err(io_error)?;
    write_file(&mut archive, "content.db", content, options)?;
    write_file(&mut archive, "user.db", user, options)?;
    archive
        .finish()
        .map_err(zip_error)?
        .sync_all()
        .map_err(io_error)?;
    temporary
        .persist(destination)
        .map_err(|error| io_error(error.error))?;
    Ok(())
}

fn write_file(
    archive: &mut ZipWriter<File>,
    name: &str,
    path: &Path,
    options: SimpleFileOptions,
) -> Result<(), ApplicationError> {
    archive.start_file(name, options).map_err(zip_error)?;
    std::io::copy(&mut File::open(path).map_err(io_error)?, archive).map_err(io_error)?;
    Ok(())
}

fn extract_archive(source: &Path, directory: &TempDir) -> Result<BackupManifest, ApplicationError> {
    let (mut archive, manifest) = open_archive(source)?;
    for name in ["content.db", "user.db"] {
        extract_database(&mut archive, name, directory.path())?;
    }
    Ok(manifest)
}

pub(super) fn open_archive(
    source: &Path,
) -> Result<(ZipArchive<File>, BackupManifest), ApplicationError> {
    let mut archive = ZipArchive::new(File::open(source).map_err(io_error)?).map_err(zip_error)?;
    let expected = ["manifest.json", "content.db", "user.db"];
    if archive.len() != expected.len()
        || expected
            .iter()
            .any(|name| archive.index_for_name(name).is_none())
    {
        return Err(invalid_backup(
            "archive must contain only manifest.json, content.db, and user.db",
        ));
    }
    let manifest_bytes = read_entry(&mut archive, "manifest.json", MAX_MANIFEST_BYTES)?;
    let manifest: BackupManifest = serde_json::from_slice(&manifest_bytes).map_err(json_error)?;
    if manifest.format != BACKUP_FORMAT || manifest.schema_version != BACKUP_SCHEMA_VERSION {
        return Err(invalid_backup(
            "unsupported backup format or schema version",
        ));
    }
    if manifest.app_version.trim().is_empty()
        || chrono::DateTime::parse_from_rfc3339(&manifest.created_at).is_err()
    {
        return Err(invalid_backup(
            "backup manifest version or creation time is invalid",
        ));
    }
    Ok((archive, manifest))
}

fn read_entry(
    archive: &mut ZipArchive<File>,
    name: &str,
    maximum: u64,
) -> Result<Vec<u8>, ApplicationError> {
    let file = archive.by_name(name).map_err(zip_error)?;
    if file.size() > maximum || file.is_dir() {
        return Err(invalid_backup("backup entry is invalid or too large"));
    }
    let mut bytes = Vec::new();
    file.take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| invalid_backup("cannot read backup manifest"))?;
    if bytes.len() as u64 > maximum {
        return Err(invalid_backup("backup entry is too large"));
    }
    Ok(bytes)
}

fn extract_database(
    archive: &mut ZipArchive<File>,
    name: &str,
    directory: &Path,
) -> Result<(), ApplicationError> {
    let file = archive.by_name(name).map_err(zip_error)?;
    if file.size() > MAX_DATABASE_BYTES || file.is_dir() {
        return Err(invalid_backup("database entry is invalid or too large"));
    }
    let mut destination = File::create(directory.join(name)).map_err(io_error)?;
    let copied = std::io::copy(&mut file.take(MAX_DATABASE_BYTES + 1), &mut destination)
        .map_err(io_error)?;
    if copied > MAX_DATABASE_BYTES {
        return Err(invalid_backup("database entry is too large"));
    }
    destination.sync_all().map_err(io_error)
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub(super) fn invalid_backup(message: &str) -> ApplicationError {
    ApplicationError::InvalidInput(format!("invalid backup: {message}"))
}

fn io_error(error: std::io::Error) -> ApplicationError {
    ApplicationError::Infrastructure(error.to_string())
}

fn zip_error(error: zip::result::ZipError) -> ApplicationError {
    ApplicationError::InvalidInput(format!("invalid backup archive: {error}"))
}

fn json_error(error: serde_json::Error) -> ApplicationError {
    ApplicationError::InvalidInput(format!("invalid backup manifest: {error}"))
}

#[cfg(test)]
#[test]
fn retention_preserves_the_current_safety_copy_even_after_clock_rollback() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user.db");
    std::fs::write(&user, b"fixture").unwrap();
    let mut manifest = BackupManifest {
        format: BACKUP_FORMAT.into(),
        schema_version: BACKUP_SCHEMA_VERSION,
        app_version: "0.1.0".into(),
        created_at: "2099-01-01T00:00:00Z".into(),
    };
    for _ in 0..10 {
        let path = backup_versions::new_path(&user, "automatic").unwrap();
        write_archive(&path, &manifest, &user, &user).unwrap();
    }
    assert!(backup_versions::automatic_due(
        &backup_versions::list(&user).unwrap()
    ));
    manifest.created_at = now();
    let safety = backup_versions::new_path(&user, "pre-sync").unwrap();
    write_archive(&safety, &manifest, &user, &user).unwrap();
    backup_versions::prune(&user, &safety).unwrap();
    assert!(safety.exists());
    assert_eq!(backup_versions::list(&user).unwrap().len(), 10);
}
