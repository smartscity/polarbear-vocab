//! A live dataset projection over the existing vocabulary membership, never a second word list.
use polarbear_vocab_application::ApplicationError;
use polarbear_vocab_domain::{DatasetSummary, NOTEBOOK_DATASET_ID};
use rusqlite::Connection;

use crate::{SqliteStore, database_error, read_model};

pub(crate) struct NotebookMember {
    pub uid: String,
    pub added_at: i64,
    available: bool,
}

impl NotebookMember {
    pub fn available_uid(self) -> Option<String> {
        self.available.then_some(self.uid)
    }
}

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
    ) -> Result<Vec<NotebookMember>, ApplicationError> {
        // Pass the membership snapshot across the two connections in a single bound value.
        let saved: String = self
            .user()?
            .query_row(
                "SELECT json_group_array(json_array(sense_uid, added_at) ORDER BY added_at, rowid)
             FROM my_vocabulary",
                [],
                |row| row.get(0),
            )
            .map_err(database_error)?;
        let mut query = content
            .prepare(
                "SELECT m.value->>0, m.value->>1, lower(w.lemma)
             FROM json_each(?1) m
             LEFT JOIN sense s ON s.uid=(m.value->>0)
             LEFT JOIN word w ON w.id=s.word_id ORDER BY m.key",
            )
            .map_err(database_error)?;
        let mut rows = query.query([saved]).map_err(database_error)?;
        // Keep the first saved sense stable when later articles contribute another sense.
        let mut identities = std::collections::HashSet::new();
        let mut members = Vec::new();
        while let Some(row) = rows.next().map_err(database_error)? {
            let lemma: Option<String> = row.get(2).map_err(database_error)?;
            let available = lemma.is_some();
            if lemma.is_none_or(|lemma| identities.insert(lemma)) {
                members.push(NotebookMember {
                    uid: row.get(0).map_err(database_error)?,
                    added_at: row.get(1).map_err(database_error)?,
                    available,
                });
            }
        }
        members
            .sort_unstable_by(|a, b| b.added_at.cmp(&a.added_at).then_with(|| a.uid.cmp(&b.uid)));
        Ok(members)
    }

    pub(crate) fn available_vocabulary_uids(
        &self,
        content: &Connection,
    ) -> Result<Vec<String>, ApplicationError> {
        Ok(self
            .notebook_members(content)?
            .into_iter()
            .filter_map(NotebookMember::available_uid)
            .collect())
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
