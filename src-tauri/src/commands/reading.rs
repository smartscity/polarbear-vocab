use crate::state::AppRuntime;
use polarbear_vocab_domain::{LexiconEntryDto, ReadingRecord};
use tauri::{Emitter, State};

pub(crate) fn notify_vocabulary_changed(app: &tauri::AppHandle) {
    let _ = app.emit("vocabulary-changed", ());
}

#[tauri::command]
pub fn update_vocabulary_entry(
    app: tauri::AppHandle,
    runtime: State<'_, AppRuntime>,
    entry: polarbear_vocab_domain::ImportedSense,
) -> Result<(), String> {
    runtime
        .reading
        .update_entry(&entry)
        .map_err(|error| error.to_string())?;
    notify_vocabulary_changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn import_reading_words(app: tauri::AppHandle, path: String) -> Result<usize, String> {
    use std::io::Read;
    use tauri::Manager;
    tauri::async_runtime::spawn_blocking(move || {
        let path = crate::local_path::from_dialog(&path)?;
        let file = std::fs::File::open(path).map_err(|_| "readingImportFailed")?;
        let limit = polarbear_vocab_application::MAX_READING_TRANSFER_BYTES;
        let mut bytes = Vec::new();
        file.take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "readingImportFailed")?;
        let imported = app
            .state::<AppRuntime>()
            .reading
            .import_transfer(&bytes)
            .map_err(|_| "readingImportFailed".to_owned())?;
        notify_vocabulary_changed(&app);
        Ok(imported)
    })
    .await
    .map_err(|_| "readingImportFailed".to_owned())?
}

#[tauri::command]
pub fn list_my_vocabulary(
    runtime: State<'_, AppRuntime>,
    offset: u32,
) -> Result<polarbear_vocab_domain::VocabularyPage, String> {
    runtime
        .reading
        .vocabulary(offset)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn lookup_reading_word(
    runtime: State<'_, AppRuntime>,
    text: String,
) -> Result<Vec<LexiconEntryDto>, String> {
    runtime
        .reading
        .lookup(&text)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_reading_sources(
    runtime: State<'_, AppRuntime>,
    sense_uid: Option<String>,
) -> Result<Vec<ReadingRecord>, String> {
    runtime
        .reading
        .list(sense_uid.as_deref())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn resolve_reading_source(
    app: tauri::AppHandle,
    runtime: State<'_, AppRuntime>,
    id: String,
    sense_uid: String,
) -> Result<(), String> {
    runtime
        .reading
        .resolve(&id, &sense_uid)
        .map_err(|error| error.to_string())?;
    notify_vocabulary_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn open_reading_source(
    runtime: State<'_, AppRuntime>,
    sense_uid: Option<String>,
    id: String,
) -> Result<(), String> {
    let record = runtime
        .reading
        .list(sense_uid.as_deref())
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|record| record.id == id)
        .ok_or("sourceMissing")?;
    let path = record.capture.file_path.ok_or("sourceMissing")?;
    let path = std::path::Path::new(&path);
    if !path.is_absolute()
        || !path.is_file()
        || !path.extension().is_some_and(|ext| {
            ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
        })
    {
        return Err("sourceMissing".into());
    }
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("/usr/bin/open")
            .args(["-b", "dev.polarbear.app"])
            .arg(path)
            .status()
            .map_err(|_| "openFailed")?;
        if status.success() {
            Ok(())
        } else {
            Err("openFailed".into())
        }
    }
    #[cfg(not(target_os = "macos"))]
    Err("unsupportedPlatform".into())
}
