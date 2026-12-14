use polarbear_vocab_domain::{
    BackupStatusDto, BackupVersionDto, RestoreResultDto, SyncExportResultDto, SyncImportResultDto,
    SyncStatusDto,
};
use tauri::State;

use crate::{local_path, state::AppRuntime};

#[tauri::command]
pub fn get_backup_status(runtime: State<'_, AppRuntime>) -> Result<BackupStatusDto, String> {
    runtime.backup.status().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn ensure_automatic_backup(
    runtime: State<'_, AppRuntime>,
) -> Result<Vec<BackupVersionDto>, String> {
    runtime
        .backup
        .ensure_automatic()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_backup_versions(
    runtime: State<'_, AppRuntime>,
) -> Result<Vec<BackupVersionDto>, String> {
    runtime.backup.versions().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn export_backup(
    runtime: State<'_, AppRuntime>,
    path: String,
) -> Result<BackupStatusDto, String> {
    let path = local_path::string_from_dialog(&path)?;
    runtime
        .backup
        .export(&path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn import_backup(
    runtime: State<'_, AppRuntime>,
    path: String,
) -> Result<RestoreResultDto, String> {
    let path = local_path::string_from_dialog(&path)?;
    runtime
        .backup
        .import(&path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn restore_backup_version(
    runtime: State<'_, AppRuntime>,
    id: String,
) -> Result<RestoreResultDto, String> {
    runtime
        .backup
        .restore_version(&id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_sync_status(runtime: State<'_, AppRuntime>) -> Result<SyncStatusDto, String> {
    runtime.sync.status().map_err(|error| error.to_string())
}

#[tauri::command]
pub fn export_sync(
    runtime: State<'_, AppRuntime>,
    path: String,
) -> Result<SyncExportResultDto, String> {
    let path = local_path::string_from_dialog(&path)?;
    runtime
        .sync
        .export(&path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn import_sync(
    runtime: State<'_, AppRuntime>,
    path: String,
) -> Result<SyncImportResultDto, String> {
    let path = local_path::string_from_dialog(&path)?;
    runtime
        .sync
        .import(&path)
        .map_err(|error| error.to_string())
}
