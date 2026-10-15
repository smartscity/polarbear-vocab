use crate::{ApplicationError, LexiconService};
use polarbear_vocab_domain::{LexiconEntryDto, ReadingCapture, ReadingRecord, VocabularyPage};
use std::sync::Arc;

pub trait ReadingRepository: Send + Sync {
    fn update_entry(
        &self,
        entry: &polarbear_vocab_domain::ImportedSense,
    ) -> Result<(), ApplicationError>;
    fn list_vocabulary(&self, offset: u32) -> Result<VocabularyPage, ApplicationError>;
    fn save_capture(&self, capture: &ReadingCapture) -> Result<ReadingRecord, ApplicationError>;
    fn list_captures(
        &self,
        sense_uid: Option<&str>,
    ) -> Result<Vec<ReadingRecord>, ApplicationError>;
    fn resolve_capture(&self, id: &str, sense_uid: &str) -> Result<(), ApplicationError>;
}

#[derive(Clone)]
pub struct ReadingService {
    repository: Arc<dyn ReadingRepository>,
    lexicon: LexiconService,
}

impl ReadingService {
    pub fn update_entry(
        &self,
        entry: &polarbear_vocab_domain::ImportedSense,
    ) -> Result<(), ApplicationError> {
        let fields = [
            &entry.sense_uid,
            &entry.lemma,
            &entry.part_of_speech,
            &entry.quiz_prompt_zh,
            &entry.gloss_zh,
            &entry.ipa_us,
            &entry.ipa_uk,
            &entry.example_en,
            &entry.example_zh,
        ];
        if entry.sense_uid.is_empty()
            || entry.lemma.trim().is_empty()
            || fields
                .iter()
                .any(|field| field.contains('\0') || field.chars().count() > 2000)
        {
            return Err(ApplicationError::InvalidInput(
                "invalid vocabulary entry".into(),
            ));
        }
        self.repository.update_entry(entry)
    }
    pub fn vocabulary(&self, offset: u32) -> Result<VocabularyPage, ApplicationError> {
        self.repository.list_vocabulary(offset)
    }

    pub fn new(repository: Arc<dyn ReadingRepository>, lexicon: LexiconService) -> Self {
        Self {
            repository,
            lexicon,
        }
    }

    pub fn lookup(&self, text: &str) -> Result<Vec<LexiconEntryDto>, ApplicationError> {
        let query = text.trim().to_lowercase();
        if query.is_empty() || query.chars().count() > 80 || query.contains('\0') {
            return Err(ApplicationError::InvalidInput(
                "invalid reading query".into(),
            ));
        }
        let mut entries = Vec::new();
        for candidate in lookup_candidates(&query) {
            for entry in self.lexicon.search(&candidate)? {
                if entry.lemma.to_lowercase() == candidate
                    && !entries
                        .iter()
                        .any(|item: &LexiconEntryDto| item.sense_uid == entry.sense_uid)
                {
                    entries.push(entry);
                }
            }
            if !entries.is_empty() {
                break;
            }
        }
        Ok(entries)
    }

    pub fn save(&self, capture: &ReadingCapture) -> Result<ReadingRecord, ApplicationError> {
        validate_capture(capture)?;
        self.repository.save_capture(capture)
    }

    pub fn list(&self, sense_uid: Option<&str>) -> Result<Vec<ReadingRecord>, ApplicationError> {
        self.repository.list_captures(sense_uid)
    }

    pub fn remove(&self, sense_uid: &str) -> Result<(), ApplicationError> {
        self.lexicon.remove_from_my_vocabulary(sense_uid)
    }

    pub fn resolve(&self, id: &str, sense_uid: &str) -> Result<(), ApplicationError> {
        if id.is_empty() || id.len() > 200 || sense_uid.is_empty() || sense_uid.len() > 200 {
            return Err(ApplicationError::InvalidInput(
                "invalid reading reference".into(),
            ));
        }
        self.repository.resolve_capture(id, sense_uid)
    }
}

pub(crate) fn validate_capture(capture: &ReadingCapture) -> Result<(), ApplicationError> {
    let fields = [
        (capture.request_id.as_str(), 64),
        (capture.selected_text.as_str(), 80),
        (capture.sentence.as_str(), 2000),
        (capture.title.as_str(), 300),
        (capture.heading.as_str(), 300),
        (capture.file_path.as_deref().unwrap_or_default(), 4096),
        (capture.sense_uid.as_deref().unwrap_or_default(), 200),
    ];
    if capture.request_id.is_empty()
        || capture.selected_text.trim().is_empty()
        || fields
            .iter()
            .any(|(text, max)| text.chars().count() > *max || text.contains('\0'))
    {
        return Err(ApplicationError::InvalidInput(
            "invalid reading capture".into(),
        ));
    }
    Ok(())
}

// Storage resolves these candidates against the canonical dictionary before insertion.
pub fn lookup_candidates(word: &str) -> Vec<String> {
    let mut candidates = vec![word.to_owned()];
    if !word.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return candidates;
    }
    for (suffix, replacement) in [
        ("ies", "y"),
        ("ied", "y"),
        ("ing", ""),
        ("ing", "e"),
        ("ed", ""),
        ("ed", "e"),
        ("es", ""),
        ("s", ""),
    ] {
        if let Some(stem) = word.strip_suffix(suffix).filter(|stem| stem.len() > 2) {
            candidates.push(format!("{stem}{replacement}"));
            if replacement.is_empty() && matches!(suffix, "ing" | "ed") {
                let bytes = stem.as_bytes();
                if bytes[bytes.len() - 1] == bytes[bytes.len() - 2] {
                    candidates.push(stem[..stem.len() - 1].to_owned());
                }
            }
        }
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::lookup_candidates;
    #[test]
    fn preserves_phrases_and_suggests_dictionary_validated_inflections() {
        assert_eq!(lookup_candidates("look after"), vec!["look after"]);
        assert!(lookup_candidates("running").contains(&"run".to_owned()));
        assert!(lookup_candidates("studied").contains(&"study".to_owned()));
        assert_eq!(lookup_candidates("日本"), vec!["日本"]);
    }
}
