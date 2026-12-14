use polarbear_vocab_application::{ApplicationError, MistakeQueryPort};
use polarbear_vocab_collection_engine::resolve_collection;
use polarbear_vocab_domain::{CollectionSpec, WrongWordDto};

use crate::{SqliteStore, database_error, read_model};

impl MistakeQueryPort for SqliteStore {
    fn list_wrong_words(
        &self,
        dataset_id: Option<&str>,
        min_wrong_count: u32,
        last_wrong_only: bool,
    ) -> Result<Vec<WrongWordDto>, ApplicationError> {
        let progress = self.load_progress()?;
        let content = self.content()?;
        let candidates = match dataset_id {
            Some(id) => self.dataset_words(&content, id)?,
            None => read_model::all_sense_uids(&content).map_err(database_error)?,
        };
        let spec = CollectionSpec::Wrong {
            dataset_id: dataset_id.map(str::to_owned),
            min_wrong_count: min_wrong_count.max(1),
        };
        let mut words = resolve_collection(&spec, candidates, &progress);
        if last_wrong_only {
            words.retain(|uid| progress[uid].last_result.as_deref() == Some("wrong"));
        }
        let mut details = read_model::sense_details(&content, &words).map_err(database_error)?;
        Ok(words
            .into_iter()
            .filter_map(|sense_uid| {
                let stat = progress.get(&sense_uid)?;
                let detail = details.remove(&sense_uid)?;
                Some(WrongWordDto {
                    sense_uid,
                    lemma: detail.lemma,
                    ipa: detail.ipa,
                    zh_gloss: detail.zh_gloss,
                    wrong_count: stat.wrong_count,
                    correct_count: stat.correct_count,
                    last_result: stat.last_result.clone()?,
                })
            })
            .collect())
    }
}
