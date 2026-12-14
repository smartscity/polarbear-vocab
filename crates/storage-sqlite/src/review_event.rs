//! The immutable row shared by local answers and device imports.
use rusqlite::{OptionalExtension, ToSql, Transaction, params};

use crate::sync_models::SyncReviewEvent;

pub(crate) struct ReviewEvent<'a> {
    pub id: &'a str,
    pub session_id: &'a str,
    pub dataset_id: Option<&'a str>,
    pub sense_uid: &'a str,
    pub collection_type: &'a str,
    pub answered_at: i64,
    pub correct: bool,
    pub selected_sense_uid: Option<&'a str>,
    pub latency_ms: Option<u32>,
    pub options_json: &'a str,
}

impl ReviewEvent<'_> {
    fn values(&self) -> [&dyn ToSql; 10] {
        [
            &self.id,
            &self.session_id,
            &self.dataset_id,
            &self.sense_uid,
            &self.collection_type,
            &self.answered_at,
            &self.correct,
            &self.selected_sense_uid,
            &self.latency_ms,
            &self.options_json,
        ]
    }

    pub fn append(&self, tx: &Transaction<'_>) -> rusqlite::Result<()> {
        tx.prepare_cached(
            "INSERT INTO review_event(
               id, session_id, dataset_id, sense_uid, collection_type, answered_at,
               correct, selected_sense_uid, latency_ms, options_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?
        .execute(self.values())?;
        Ok(())
    }

    pub fn is_replay(&self, tx: &Transaction<'_>) -> rusqlite::Result<bool> {
        let identical: Option<bool> = tx
            .prepare_cached(
                "SELECT session_id = ?2 AND dataset_id IS ?3 AND sense_uid = ?4
               AND collection_type = ?5 AND answered_at = ?6 AND correct = ?7
               AND selected_sense_uid IS ?8 AND latency_ms IS ?9 AND options_json = ?10
             FROM review_event WHERE id = ?1",
            )?
            .query_row(self.values(), |row| row.get(0))
            .optional()?;
        match identical {
            None => Ok(false),
            Some(true) => Ok(true),
            Some(false) => Err(rusqlite::Error::ToSqlConversionFailure(
                "conflicting data for an immutable review event".into(),
            )),
        }
    }
}

pub fn merge(tx: &Transaction<'_>, event: &SyncReviewEvent) -> rusqlite::Result<bool> {
    let answer = ReviewEvent {
        id: &event.id,
        session_id: &event.session_id,
        dataset_id: event.dataset_id.as_deref(),
        sense_uid: &event.sense_uid,
        collection_type: &event.collection_type,
        answered_at: event.answered_at,
        correct: event.correct,
        selected_sense_uid: event.selected_sense_uid.as_deref(),
        latency_ms: event.latency_ms,
        options_json: &event.options_json,
    };
    if answer.is_replay(tx)? {
        return Ok(false);
    }
    tx.prepare_cached(
        "INSERT INTO study_session(
           id, dataset_id, collection_type, collection_spec_json, started_at, ended_at
         ) VALUES (?1, ?2, ?3, '{}', ?4, ?4) ON CONFLICT(id) DO NOTHING",
    )?
    .execute(params![
        event.session_id,
        event.dataset_id,
        event.collection_type,
        event.answered_at
    ])?;
    answer.append(tx)?;
    Ok(true)
}
