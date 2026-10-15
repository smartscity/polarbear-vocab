//! A live dataset projection over the existing vocabulary membership, never a second word list.
use polarbear_vocab_application::ApplicationError;
use polarbear_vocab_domain::{DatasetSummary, NOTEBOOK_DATASET_ID};
use rusqlite::{Connection, OptionalExtension};

use crate::{SqliteStore, database_error, read_model};

impl SqliteStore {
    pub(crate) fn word_senses(&self, uid: &str) -> Result<Vec<String>, ApplicationError> {
        let content = self.content()?;
        let mut statement = content.prepare(
            "SELECT s.uid FROM sense s JOIN word w ON w.id=s.word_id
             WHERE lower(w.lemma)=(SELECT lower(w2.lemma) FROM sense s2 JOIN word w2 ON w2.id=s2.word_id WHERE s2.uid=?1)",
        ).map_err(database_error)?;
        let rows = statement
            .query_map([uid], |row| row.get(0))
            .map_err(database_error)?;
        let mut uids = rows
            .collect::<rusqlite::Result<Vec<String>>>()
            .map_err(database_error)?;
        if uids.is_empty() {
            uids.push(uid.to_owned());
        }
        Ok(uids)
    }

    pub(crate) fn notebook_members(
        &self,
        content: &Connection,
    ) -> Result<Vec<(String, i64)>, ApplicationError> {
        let rows = {
            let user = self.user()?;
            let mut statement = user
                .prepare("SELECT sense_uid, added_at FROM my_vocabulary ORDER BY added_at, rowid")
                .map_err(database_error)?;
            let rows = statement
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(database_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(database_error)?
        };
        // Keep the first saved sense stable when later articles contribute another sense.
        let mut identities = std::collections::HashSet::new();
        let mut members = Vec::new();
        let mut query = content
            .prepare(
                "SELECT lower(w.lemma) FROM sense s JOIN word w ON w.id=s.word_id WHERE s.uid=?1",
            )
            .map_err(database_error)?;
        for (uid, added_at) in rows {
            let lemma: Option<String> = query
                .query_row([&uid], |row| row.get(0))
                .optional()
                .map_err(database_error)?;
            if identities.insert(lemma.unwrap_or_else(|| format!("missing:{uid}"))) {
                members.push((uid, added_at));
            }
        }
        members.sort_by_key(|(_, added_at)| std::cmp::Reverse(*added_at));
        Ok(members)
    }

    pub(crate) fn dataset_words(
        &self,
        content: &Connection,
        id: &str,
    ) -> Result<Vec<String>, ApplicationError> {
        if id == NOTEBOOK_DATASET_ID {
            self.available_vocabulary_uids(content)
        } else {
            read_model::dataset_sense_uids(content, id).map_err(database_error)
        }
    }

    pub(crate) fn notebook_summary(&self) -> Result<DatasetSummary, ApplicationError> {
        let count = self
            .dataset_words(&*self.content()?, NOTEBOOK_DATASET_ID)?
            .len() as u32;
        let (created_at, updated_at) = self
            .user()?
            .query_row(
                "SELECT COALESCE(MIN(added_at),0), COALESCE(MAX(added_at),0) FROM my_vocabulary",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(database_error)?;
        Ok(DatasetSummary {
            id: NOTEBOOK_DATASET_ID.into(),
            name: "My Vocabulary Notebook".into(),
            created_at,
            updated_at,
            preloaded: false,
            word_count: count,
        })
    }
}
