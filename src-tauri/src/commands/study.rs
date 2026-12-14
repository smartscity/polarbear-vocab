use polarbear_vocab_domain::{
    AnswerResultDto, CollectionSession, CollectionSpec, QuizQuestionDto, WrongWordDto,
};
use tauri::State;

use crate::state::AppRuntime;

#[tauri::command]
pub fn start_collection(
    runtime: State<'_, AppRuntime>,
    spec: CollectionSpec,
    limit: Option<u32>,
) -> Result<CollectionSession, String> {
    runtime
        .study
        .start_collection(&spec, limit)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn next_question(
    runtime: State<'_, AppRuntime>,
    collection_id: String,
) -> Result<Option<QuizQuestionDto>, String> {
    runtime
        .study
        .next_question(&collection_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_resumable_session(
    runtime: State<'_, AppRuntime>,
) -> Result<Option<CollectionSession>, String> {
    runtime
        .study
        .resumable_session()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn submit_answer(
    runtime: State<'_, AppRuntime>,
    collection_id: String,
    question_id: String,
    selected_option_id: String,
    latency_ms: Option<u32>,
) -> Result<AnswerResultDto, String> {
    runtime
        .study
        .submit_answer(
            &collection_id,
            &question_id,
            &selected_option_id,
            latency_ms,
        )
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn finish_session(runtime: State<'_, AppRuntime>, session_id: String) -> Result<(), String> {
    runtime
        .study
        .finish_session(&session_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn list_wrong_words(
    runtime: State<'_, AppRuntime>,
    dataset_id: Option<String>,
    min_wrong_count: Option<u32>,
    last_wrong_only: Option<bool>,
) -> Result<Vec<WrongWordDto>, String> {
    runtime
        .mistakes
        .list_wrong_words(
            dataset_id.as_deref(),
            min_wrong_count.unwrap_or(1),
            last_wrong_only.unwrap_or(false),
        )
        .map_err(|error| error.to_string())
}
