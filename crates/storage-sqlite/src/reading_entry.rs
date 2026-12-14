//! Reading captures reference canonical senses, including locally supplied incomplete entries.
use polarbear_vocab_application::{ApplicationError, lookup_candidates};
use polarbear_vocab_domain::{ImportedSense, ReadingCapture};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::{SqliteStore, database_error, schema, sense_write};

impl SqliteStore {
    pub(crate) fn reading_entry(
        &self,
        capture: &ReadingCapture,
    ) -> Result<String, ApplicationError> {
        if let Some(uid) = &capture.sense_uid {
            self.validate_reading_sense(uid)?;
            return Ok(uid.clone());
        }
        let lemma = capture.selected_text.trim().to_lowercase();
        let mut content = self.content()?;
        schema::in_immediate_transaction(&mut content, |tx| {
            for candidate in lookup_candidates(&lemma) {
                let existing: Option<String> = tx.query_row(
                    "SELECT s.uid FROM sense s JOIN word w ON w.id=s.word_id
                     WHERE lower(w.lemma)=?1 ORDER BY (s.zh_gloss != '') DESC, s.uid LIMIT 1",
                    [&candidate], |row| row.get(0),
                ).optional()?;
                if let Some(uid) = existing { return Ok(uid); }
            }
            let source: Option<i64> = tx.query_row(
                "SELECT id FROM source WHERE name='User Reading Capture'", [], |row| row.get(0),
            ).optional()?;
            let source = match source {
                Some(id) => id,
                None => {
                    tx.execute("INSERT INTO source(name, license, url, attribution)
                        VALUES ('User Reading Capture', 'User supplied', NULL, 'Saved locally while reading')", [])?;
                    tx.last_insert_rowid()
                }
            };
            let entry = ImportedSense {
                sense_uid: Uuid::new_v4().to_string(), lemma,
                part_of_speech: String::new(), quiz_prompt_zh: String::new(),
                gloss_zh: String::new(), ipa_us: String::new(), ipa_uk: String::new(),
                example_en: String::new(), example_zh: String::new(),
            };
            sense_write::upsert_sense(tx, &entry, source)?;
            Ok(entry.sense_uid)
        }).map_err(database_error)
    }

    pub(crate) fn migrate_reading_entries(&self) -> Result<(), ApplicationError> {
        let pending = {
            let user = self.user()?;
            let mut statement = user
                .prepare("SELECT id, payload FROM reading_capture WHERE sense_uid IS NULL")
                .map_err(database_error)?;
            let rows = statement
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(database_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(database_error)?
        };
        if pending.is_empty() {
            return Ok(());
        }
        // Both databases are backed up before the retry-safe data migration begins.
        let content_backup = self.paths.content.with_extension("db.reading-backup");
        let user_backup = self.paths.user.with_extension("db.reading-backup");
        self.content()?
            .backup(rusqlite::MAIN_DB, &content_backup, None)
            .map_err(database_error)?;
        self.user()?
            .backup(rusqlite::MAIN_DB, &user_backup, None)
            .map_err(database_error)?;
        let result = (|| {
            for (id, payload) in pending {
                let mut record: polarbear_vocab_domain::ReadingRecord =
                    serde_json::from_str(&payload)
                        .map_err(|error| ApplicationError::Infrastructure(error.to_string()))?;
                let uid = self.reading_entry(&record.capture)?;
                record.capture.sense_uid = Some(uid.clone());
                let payload = serde_json::to_string(&record)
                    .map_err(|error| ApplicationError::Infrastructure(error.to_string()))?;
                schema::in_immediate_transaction(&mut *self.user()?, |tx| {
                    crate::reading::add_vocabulary(tx, &uid)?;
                    tx.execute("UPDATE reading_capture SET sense_uid=?2, payload=?3 WHERE id=?1 AND sense_uid IS NULL",
                        params![id, uid, payload])?;
                    Ok(())
                }).map_err(database_error)?;
            }
            Ok(())
        })();
        if result.is_err() {
            self.content()?
                .restore(rusqlite::MAIN_DB, &content_backup, None::<fn(_)>)
                .map_err(database_error)?;
            self.user()?
                .restore(rusqlite::MAIN_DB, &user_backup, None::<fn(_)>)
                .map_err(database_error)?;
        }
        // Keep the pre-migration snapshots for recovery; they contain no new user writes.
        result
    }
}
