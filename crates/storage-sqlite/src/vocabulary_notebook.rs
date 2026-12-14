use crate::{SqliteStore, database_error, lexicon_search::vocabulary_entry};
use polarbear_vocab_application::ApplicationError;
use polarbear_vocab_domain::{VocabularyItem, VocabularyPage};

const PAGE_SIZE: u32 = 50;

impl SqliteStore {
    pub(crate) fn vocabulary_page(
        &self,
        requested_offset: u32,
    ) -> Result<VocabularyPage, ApplicationError> {
        // Match the content-then-user lock order used by the existing lexicon reader.
        let content = self.content()?;
        let members = self.notebook_members(&content)?;
        let user = self.user()?;
        let total = members.len() as u32;
        let offset = requested_offset.min(total.saturating_sub(1) / PAGE_SIZE * PAGE_SIZE);
        let mut items = Vec::new();
        for member in members
            .into_iter()
            .skip(offset as usize)
            .take(PAGE_SIZE as usize)
        {
            let sense_uid = member.uid;
            let entry = vocabulary_entry(&content, &user, &sense_uid).map_err(database_error)?;
            items.push(VocabularyItem {
                editable_entry: crate::notebook_edit::editable_entry(&content, &sense_uid)
                    .map_err(database_error)?,
                sense_uid,
                added_at: member.added_at,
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
