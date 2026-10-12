use crate::{ApplicationError, ReadingService};
use polarbear_vocab_domain::ReadingCapture;
use serde::Deserialize;

pub const MAX_READING_TRANSFER_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadingTransfer {
    schema_version: u32,
    captures: Vec<ReadingCapture>,
}

/// Validates an entire offline transfer before writing any capture.
pub fn parse_reading_transfer(bytes: &[u8]) -> Result<Vec<ReadingCapture>, ApplicationError> {
    let invalid = || ApplicationError::InvalidInput("invalid reading transfer".into());
    if bytes.len() as u64 > MAX_READING_TRANSFER_BYTES {
        return Err(invalid());
    }
    let transfer: ReadingTransfer = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if transfer.schema_version != 1 || transfer.captures.is_empty() || transfer.captures.len() > 100
    {
        return Err(invalid());
    }
    let mut requests = std::collections::BTreeSet::new();
    for capture in &transfer.captures {
        crate::reading::validate_capture(capture)?;
        if uuid::Uuid::parse_str(&capture.request_id).is_err()
            || capture.sense_uid.is_some()
            || capture.file_path.is_some()
            || capture.line.is_some()
            || !requests.insert(capture.request_id.clone())
        {
            return Err(invalid());
        }
    }
    Ok(transfer.captures)
}

impl ReadingService {
    /// Keeps unknown or ambiguous words pending; the user chooses the dictionary sense later.
    /// Existing request IDs make retrying a partially completed import idempotent.
    pub fn import_transfer(&self, bytes: &[u8]) -> Result<usize, ApplicationError> {
        let captures = parse_reading_transfer(bytes)?;
        for capture in &captures {
            self.save(capture)?;
        }
        Ok(captures.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn capture() -> serde_json::Value {
        serde_json::json!({"requestId": uuid::Uuid::new_v4().to_string(), "selectedText":"resilient", "senseUid":null,
            "sentence":"A resilient team.","title":"Reading.md","heading":"","filePath":null,"line":null})
    }
    #[test]
    fn accepts_reader_v1_records_without_local_paths() {
        let bytes =
            serde_json::to_vec(&serde_json::json!({"schemaVersion":1,"captures":[capture()]}))
                .unwrap();
        assert_eq!(parse_reading_transfer(&bytes).unwrap().len(), 1);
    }
    #[test]
    fn rejects_unknown_versions_duplicate_ids_and_source_paths() {
        let item = capture();
        for value in [
            serde_json::json!({"schemaVersion":2,"captures":[item.clone()]}),
            serde_json::json!({"schemaVersion":1,"captures":[item.clone(),item.clone()]}),
            serde_json::json!({"schemaVersion":1,"captures":[]}),
        ] {
            assert!(parse_reading_transfer(&serde_json::to_vec(&value).unwrap()).is_err());
        }
        let mut item = item;
        item["filePath"] = "/private/document.md".into();
        assert!(
            parse_reading_transfer(
                &serde_json::to_vec(&serde_json::json!({"schemaVersion":1,"captures":[item]}))
                    .unwrap()
            )
            .is_err()
        );
        assert!(
            parse_reading_transfer(&vec![b' '; MAX_READING_TRANSFER_BYTES as usize + 1]).is_err()
        );
    }
}
