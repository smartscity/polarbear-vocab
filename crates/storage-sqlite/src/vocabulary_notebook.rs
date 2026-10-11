use crate::{SqliteStore, database_error, lexicon_search::vocabulary_entry};
use polarbear_vocab_application::ApplicationError;
use polarbear_vocab_domain::{VocabularyItem, VocabularyPage};
use rusqlite::params;

const PAGE_SIZE: u32 = 50;

impl SqliteStore {
    pub(crate) fn vocabulary_page(
        &self,
        requested_offset: u32,
    ) -> Result<VocabularyPage, ApplicationError> {
        // Match the content-then-user lock order used by the existing lexicon reader.
        let content = self.content()?;
        let user = self.user()?;
        let total: u32 = user
            .query_row("SELECT count(*) FROM my_vocabulary", [], |row| row.get(0))
            .map_err(database_error)?;
        let offset = requested_offset.min(total.saturating_sub(1) / PAGE_SIZE * PAGE_SIZE);
        let mut statement = user
            .prepare(
                "SELECT sense_uid, added_at FROM my_vocabulary ORDER BY added_at DESC, sense_uid
             LIMIT ?1 OFFSET ?2",
            )
            .map_err(database_error)?;
        let members = statement
            .query_map(params![PAGE_SIZE, offset], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(database_error)?;
        let mut items = Vec::new();
        for member in members {
            let (sense_uid, added_at) = member.map_err(database_error)?;
            let entry = vocabulary_entry(&content, &user, &sense_uid).map_err(database_error)?;
            items.push(VocabularyItem {
                sense_uid,
                added_at,
                entry,
            });
        }
        Ok(VocabularyPage {
            has_more: offset + (items.len() as u32) < total,
            items,
            total,
            offset,
            page_size: PAGE_SIZE,
        })
    }
}
