//! Edit locally created dictionary entries without mutating shared bundled senses or their identity.
use crate::{SqliteStore, database_error, distractor_index, schema, sense_write};
use polarbear_vocab_application::ApplicationError;
use polarbear_vocab_domain::ImportedSense;
use rusqlite::{Connection, OptionalExtension};

pub(crate) fn editable_entry(
    content: &Connection,
    uid: &str,
) -> rusqlite::Result<Option<ImportedSense>> {
    content.query_row(
        "SELECT s.uid, w.lemma, s.pos, s.quiz_prompt_zh, s.zh_gloss,
            COALESCE(us.ipa,''), COALESCE(uk.ipa,''), COALESCE(e.sentence_en,''), COALESCE(e.sentence_zh,'')
         FROM sense s JOIN word w ON w.id=s.word_id JOIN source src ON src.id=s.source_id
         LEFT JOIN pronunciation us ON us.sense_id=s.id AND us.accent='en-US'
         LEFT JOIN pronunciation uk ON uk.sense_id=s.id AND uk.accent='en-GB'
         LEFT JOIN example e ON e.sense_id=s.id AND e.is_primary=1
         WHERE s.uid=?1 AND src.name='User Reading Capture'", [uid], |row| Ok(ImportedSense {
            sense_uid: row.get(0)?, lemma: row.get(1)?, part_of_speech: row.get(2)?,
            quiz_prompt_zh: row.get(3)?, gloss_zh: row.get(4)?, ipa_us: row.get(5)?, ipa_uk: row.get(6)?,
            example_en: row.get(7)?, example_zh: row.get(8)?,
        }),
    ).optional()
}

impl SqliteStore {
    pub(crate) fn update_notebook_entry(
        &self,
        entry: &ImportedSense,
    ) -> Result<(), ApplicationError> {
        let mut content = self.content()?;
        let original = editable_entry(&content, &entry.sense_uid)
            .map_err(database_error)?
            .ok_or_else(|| {
                ApplicationError::InvalidInput("bundled dictionary entries are read-only".into())
            })?;
        if original.lemma != entry.lemma {
            return Err(ApplicationError::InvalidInput(
                "an entry's word identity cannot change".into(),
            ));
        }
        schema::in_immediate_transaction(&mut content, |tx| {
            let source = tx.query_row(
                "SELECT source_id FROM sense WHERE uid=?1",
                [&entry.sense_uid],
                |row| row.get(0),
            )?;
            sense_write::upsert_sense(tx, entry, source)?;
            distractor_index::refresh_for(tx, std::slice::from_ref(&entry.sense_uid))?;
            Ok(())
        })
        .map_err(database_error)
    }
}
