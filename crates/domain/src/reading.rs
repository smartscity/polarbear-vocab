use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReadingCapture {
    pub request_id: String,
    pub selected_text: String,
    pub sense_uid: Option<String>,
    pub sentence: String,
    pub title: String,
    pub file_path: Option<String>,
    pub heading: String,
    pub line: Option<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingRecord {
    pub id: String,
    pub capture: ReadingCapture,
    pub created_at: String,
}
