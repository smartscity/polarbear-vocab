use crate::{SqliteStore, database_error, schema};
use chrono::Utc;
use polarbear_vocab_application::{ApplicationError, ReadingRepository};
use polarbear_vocab_domain::{ReadingCapture, ReadingRecord};
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

impl ReadingRepository for SqliteStore {
    fn list_vocabulary(
        &self,
        offset: u32,
    ) -> Result<polarbear_vocab_domain::VocabularyPage, ApplicationError> {
        self.vocabulary_page(offset)
    }

    fn save_capture(&self, capture: &ReadingCapture) -> Result<ReadingRecord, ApplicationError> {
        if let Some(uid) = &capture.sense_uid {
            self.validate_reading_sense(uid)?;
        }
        let mut identity = capture.clone();
        identity.request_id.clear();
        let fingerprint = format!("{:x}", Sha256::digest(encode(&identity)?.as_bytes()));
        let record = ReadingRecord {
            id: Uuid::new_v4().to_string(),
            capture: capture.clone(),
            created_at: Utc::now().to_rfc3339(),
        };
        let json = encode(&record)?;
        let mut user = self.user()?;
        schema::in_immediate_transaction(&mut user, |tx| {
            let existing: Option<String> = tx
                .query_row(
                    "SELECT payload FROM reading_capture WHERE request_id = ?1 OR fingerprint = ?2
                     ORDER BY CASE WHEN request_id = ?1 THEN 0 ELSE 1 END LIMIT 1",
                    params![capture.request_id, fingerprint],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(existing) = existing {
                let saved: ReadingRecord =
                    serde_json::from_str(&existing).map_err(|_| rusqlite::Error::InvalidQuery)?;
                let mut original = saved.capture.clone();
                // Sense resolution is receiver-owned state, not a changed incoming payload.
                if capture.sense_uid.is_none() {
                    original.sense_uid = None;
                }
                if saved.capture.request_id == capture.request_id && original != *capture {
                    return Err(rusqlite::Error::InvalidQuery);
                }
                if let Some(uid) = &saved.capture.sense_uid {
                    add_vocabulary(tx, uid)?;
                }
                return Ok(existing);
            }
            if let Some(uid) = &capture.sense_uid {
                add_vocabulary(tx, uid)?;
            }
            tx.execute(
                "INSERT INTO reading_capture(id, request_id, fingerprint, sense_uid, payload)
                VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    record.id,
                    capture.request_id,
                    fingerprint,
                    capture.sense_uid,
                    json
                ],
            )?;
            Ok(json)
        })
        .map_err(database_error)
        .and_then(|json| decode(&json))
    }

    fn list_captures(
        &self,
        sense_uid: Option<&str>,
    ) -> Result<Vec<ReadingRecord>, ApplicationError> {
        let user = self.user()?;
        let mut query = user
            .prepare(
                "SELECT payload FROM reading_capture
            WHERE sense_uid IS ?1 ORDER BY rowid DESC LIMIT 100",
            )
            .map_err(database_error)?;
        let rows = query
            .query_map([sense_uid], |row| row.get::<_, String>(0))
            .map_err(database_error)?;
        rows.map(|row| row.map_err(database_error).and_then(|json| decode(&json)))
            .collect()
    }

    fn resolve_capture(&self, id: &str, sense_uid: &str) -> Result<(), ApplicationError> {
        self.validate_reading_sense(sense_uid)?;
        let mut user = self.user()?;
        schema::in_immediate_transaction(&mut user, |tx| {
            let json: String = tx.query_row(
                "SELECT payload FROM reading_capture WHERE id = ?1",
                [id],
                |row| row.get(0),
            )?;
            let mut record: ReadingRecord =
                serde_json::from_str(&json).map_err(|_| rusqlite::Error::InvalidQuery)?;
            record.capture.sense_uid = Some(sense_uid.to_owned());
            let json = serde_json::to_string(&record).map_err(|_| rusqlite::Error::InvalidQuery)?;
            add_vocabulary(tx, sense_uid)?;
            tx.execute(
                "UPDATE reading_capture SET sense_uid = ?1, payload = ?2 WHERE id = ?3",
                params![sense_uid, json, id],
            )?;
            Ok(())
        })
        .map_err(database_error)
    }
}

impl SqliteStore {
    fn validate_reading_sense(&self, uid: &str) -> Result<(), ApplicationError> {
        let exists = self
            .content()?
            .query_row("SELECT 1 FROM sense WHERE uid = ?1", [uid], |_| Ok(()))
            .optional()
            .map_err(database_error)?
            .is_some();
        if exists {
            Ok(())
        } else {
            Err(ApplicationError::NotFound(uid.into()))
        }
    }
}

pub(crate) fn add_vocabulary(tx: &Transaction<'_>, uid: &str) -> rusqlite::Result<()> {
    let now = Utc::now().timestamp_millis();
    if tx.execute(
        "INSERT OR IGNORE INTO my_vocabulary(sense_uid, added_at) VALUES (?1, ?2)",
        params![uid, now],
    )? > 0
    {
        schema::record_sync_change(tx, "vocabulary", uid, "upsert", now)?;
    }
    Ok(())
}

fn encode(value: &impl serde::Serialize) -> Result<String, ApplicationError> {
    serde_json::to_string(value)
        .map_err(|error| ApplicationError::Infrastructure(error.to_string()))
}

fn decode(json: &str) -> Result<ReadingRecord, ApplicationError> {
    serde_json::from_str(json).map_err(|error| ApplicationError::Infrastructure(error.to_string()))
}
