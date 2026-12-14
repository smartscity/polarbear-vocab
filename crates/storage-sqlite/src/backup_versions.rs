use std::path::{Path, PathBuf};

use chrono::{Duration, Utc};
use polarbear_vocab_application::ApplicationError;
use polarbear_vocab_domain::BackupVersionDto;
use uuid::Uuid;

use crate::backup;

const BACKUP_EXTENSION: &str = ".polarbear-vocab-backup";
const MANAGED_BACKUP_LIMIT: usize = 10;

pub fn new_path(user_path: &Path, reason: &str) -> Result<PathBuf, ApplicationError> {
    let directory = directory(user_path);
    std::fs::create_dir_all(&directory).map_err(io_error)?;
    Ok(directory.join(format!(
        "{reason}-{}-{}{BACKUP_EXTENSION}",
        Utc::now().format("%Y%m%d-%H%M%S"),
        Uuid::new_v4()
    )))
}

pub fn resolve(user_path: &Path, id: &str) -> Result<PathBuf, ApplicationError> {
    if id.is_empty()
        || id.len() > 160
        || id.contains(['/', '\\'])
        || !id.ends_with(BACKUP_EXTENSION)
    {
        return Err(ApplicationError::InvalidInput(
            "backup version id is invalid".to_owned(),
        ));
    }
    let path = directory(user_path).join(id);
    if !path.is_file() {
        return Err(ApplicationError::NotFound(id.to_owned()));
    }
    Ok(path)
}

pub fn list(user_path: &Path) -> Result<Vec<BackupVersionDto>, ApplicationError> {
    let directory = directory(user_path);
    if !directory.exists() {
        return Ok(Vec::new());
    }
    let mut versions = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        if !entry.file_type().map_err(io_error)?.is_file() {
            continue;
        }
        match read_version(&entry.path()) {
            Ok(Some(version)) => versions.push(version),
            // Leave damaged archives on disk without blocking recovery from healthy ones.
            Ok(None) | Err(ApplicationError::InvalidInput(_)) => continue,
            Err(error) => return Err(error),
        }
    }
    versions.sort_by(|left, right| right.created_at.cmp(&left.created_at));
    Ok(versions)
}

pub fn automatic_due(versions: &[BackupVersionDto]) -> bool {
    let now = Utc::now();
    !versions
        .iter()
        .filter(|version| version.reason == "automatic")
        .filter_map(|version| chrono::DateTime::parse_from_rfc3339(&version.created_at).ok())
        .any(|created_at| {
            (Duration::zero()..Duration::hours(24)).contains(&now.signed_duration_since(created_at))
        })
}

pub fn prune(user_path: &Path, protected: &Path) -> Result<(), ApplicationError> {
    let mut versions = list(user_path)?;
    // Clocks can move backwards and multiple exports can share one timestamp.
    let Some(index) = versions
        .iter()
        .position(|version| protected.ends_with(&version.id))
    else {
        return Err(ApplicationError::Infrastructure(
            "new backup is unavailable".into(),
        ));
    };
    versions.remove(index);
    for version in versions.into_iter().skip(MANAGED_BACKUP_LIMIT - 1) {
        let path = resolve(user_path, &version.id)?;
        std::fs::remove_file(path).map_err(io_error)?;
    }
    Ok(())
}

fn directory(user_path: &Path) -> PathBuf {
    user_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups")
}

fn read_version(path: &Path) -> Result<Option<BackupVersionDto>, ApplicationError> {
    let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
        return Ok(None);
    };
    let Some(reason) = reason(id) else {
        return Ok(None);
    };
    let (_, manifest) = backup::open_archive(path)?;
    let size_bytes = path.metadata().map_err(io_error)?.len();
    Ok(Some(BackupVersionDto {
        id: id.to_owned(),
        created_at: manifest.created_at,
        size_bytes,
        reason: reason.to_owned(),
    }))
}

fn reason(id: &str) -> Option<&'static str> {
    // Only generated filenames participate in retention, even in the backups directory.
    let stem = id.strip_suffix(BACKUP_EXTENSION)?;
    let (suffix, reason) = [
        ("automatic-", "automatic"),
        ("pre-restore-", "preRestore"),
        ("pre-sync-", "preSync"),
    ]
    .into_iter()
    .find_map(|(prefix, reason)| stem.strip_prefix(prefix).map(|tail| (tail, reason)))?;
    let (timestamp, token) = suffix.split_at_checked(15)?;
    chrono::NaiveDateTime::parse_from_str(timestamp, "%Y%m%d-%H%M%S").ok()?;
    Uuid::parse_str(token.strip_prefix('-')?).ok()?;
    Some(reason)
}

fn io_error(error: std::io::Error) -> ApplicationError {
    ApplicationError::Infrastructure(error.to_string())
}
