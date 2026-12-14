use chrono::Utc;
use polarbear_vocab_application::ApplicationError;
use polarbear_vocab_domain::DatasetSummary;
use rusqlite::{Transaction, params};
use uuid::Uuid;

use crate::{SqliteStore, database_error, notebook_dataset::NotebookMember, schema};

impl SqliteStore {
    pub(crate) fn snapshot_vocabulary_as_dataset(
        &self,
        name: &str,
    ) -> Result<DatasetSummary, ApplicationError> {
        let mut content = self.content()?;
        let mut members = self.notebook_members(&content)?;
        if members.is_empty() {
            return Err(ApplicationError::Conflict(
                "my vocabulary is empty".to_owned(),
            ));
        }
        // Snapshot exports keep their original oldest-first order.
        members.sort_by_key(|member| member.added_at);
        let vocabulary_uids: Vec<_> = members
            .into_iter()
            .filter_map(NotebookMember::available_uid)
            .collect();
        if vocabulary_uids.is_empty() {
            return Err(ApplicationError::Conflict(
                "my vocabulary has no available words".to_owned(),
            ));
        }
        let id = Uuid::new_v4().to_string();
        let created_at = Utc::now().timestamp_millis();
        let word_count = schema::in_immediate_transaction(&mut content, |transaction| {
            create_dataset(transaction, &id, name, created_at, &vocabulary_uids)
        })
        .map_err(database_error)?;
        Ok(DatasetSummary {
            id,
            name: name.to_owned(),
            created_at,
            updated_at: created_at,
            preloaded: false,
            word_count,
        })
    }
}

fn create_dataset(
    transaction: &Transaction<'_>,
    id: &str,
    name: &str,
    created_at: i64,
    vocabulary_uids: &[String],
) -> rusqlite::Result<u32> {
    transaction.execute(
        "INSERT INTO dataset(id, name, created_at, updated_at, preloaded)
         VALUES (?1, ?2, ?3, ?3, 0)",
        params![id, name, created_at],
    )?;
    for (sequence, sense_uid) in vocabulary_uids.iter().enumerate() {
        transaction.execute(
            "INSERT INTO dataset_item(dataset_id, sense_uid, sequence) VALUES (?1, ?2, ?3)",
            params![id, sense_uid, sequence as u32],
        )?;
    }
    schema::record_sync_change(transaction, "dataset", id, "upsert", created_at)?;
    Ok(vocabulary_uids.len() as u32)
}
