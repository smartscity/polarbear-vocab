use std::collections::HashMap;

use chrono::Utc;
use polarbear_vocab_application::{ApplicationError, StudyPort};
use polarbear_vocab_collection_engine::{WordProgress, resolve_collection};
use polarbear_vocab_domain::{AnswerResultDto, CollectionSession, CollectionSpec, QuizQuestionDto};
use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use crate::{SqliteStore, answer_history, database_error, read_model, schema, session_random};

impl StudyPort for SqliteStore {
    fn start_collection(
        &self,
        spec: &CollectionSpec,
        limit: Option<u32>,
    ) -> Result<CollectionSession, ApplicationError> {
        let mut sense_uids = self.resolve_collection(spec)?;
        let session_id = Uuid::new_v4().to_string();
        if !matches!(
            spec,
            CollectionSpec::Wrong { .. } | CollectionSpec::LastWrong { .. }
        ) {
            session_random::shuffle_session_items(&mut sense_uids, &session_id);
        }
        if let Some(limit) = limit {
            sense_uids.truncate(limit as usize);
        }
        if sense_uids.is_empty() {
            return Err(ApplicationError::NotFound("collection is empty".to_owned()));
        }
        let started_at = Utc::now().timestamp_millis();
        let spec_json = serde_json::to_string(spec)
            .map_err(|error| ApplicationError::Infrastructure(error.to_string()))?;
        let mut user = self.user()?;
        schema::in_immediate_transaction(&mut user, |transaction| {
            transaction.execute(
                "INSERT INTO study_session(
                    id, dataset_id, collection_type, collection_spec_json, started_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    session_id,
                    spec.dataset_id(),
                    spec.collection_type(),
                    spec_json,
                    started_at
                ],
            )?;
            let mut insert = transaction.prepare(
                "INSERT INTO session_item(session_id, ordinal, sense_uid)
                 VALUES (?1, ?2, ?3)",
            )?;
            for (ordinal, sense_uid) in sense_uids.iter().enumerate() {
                insert.execute(params![session_id, ordinal as u32, sense_uid])?;
            }
            Ok(())
        })
        .map_err(database_error)?;
        Ok(CollectionSession {
            collection_id: session_id.clone(),
            session_id,
            dataset_id: spec.dataset_id().map(str::to_owned),
            collection_type: spec.collection_type().to_owned(),
            total_count: sense_uids.len() as u32,
            answered_count: 0,
            correct_count: 0,
            wrong_count: 0,
            new_word_count: 0,
            wrong_sense_uids: Vec::new(),
        })
    }

    fn next_question(
        &self,
        collection_id: &str,
    ) -> Result<Option<QuizQuestionDto>, ApplicationError> {
        let next = {
            let user = self.user()?;
            user.query_row(
                "SELECT item.ordinal, item.sense_uid,
                        (SELECT COUNT(*) FROM session_item WHERE session_id = ?1 AND answered = 1),
                        (SELECT COUNT(*) FROM session_item WHERE session_id = ?1)
                 FROM session_item item
                 JOIN study_session session ON session.id = item.session_id
                 WHERE item.session_id = ?1 AND item.answered = 0 AND session.ended_at IS NULL
                 ORDER BY item.ordinal
                 LIMIT 1",
                [collection_id],
                |row| {
                    Ok((
                        row.get::<_, u32>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, u32>(2)?,
                        row.get::<_, u32>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(database_error)?
        };
        let Some((ordinal, sense_uid, answered_count, total_count)) = next else {
            return Ok(None);
        };
        let content = self.content()?;
        read_model::build_question(
            &content,
            collection_id,
            ordinal,
            &sense_uid,
            answered_count,
            total_count,
        )
        .map_err(database_error)
    }

    fn resumable_session(&self) -> Result<Option<CollectionSession>, ApplicationError> {
        let user = self.user()?;
        let session = user
            .query_row(
                "SELECT session.id, session.dataset_id, session.collection_type,
                    COUNT(item.ordinal), session.attempt_count,
                    session.correct_count, session.wrong_count, session.new_word_count
             FROM study_session session
             JOIN session_item item ON item.session_id = session.id
             WHERE session.ended_at IS NULL
               AND EXISTS (
                   SELECT 1 FROM session_item pending
                   WHERE pending.session_id = session.id AND pending.answered = 0
               )
             GROUP BY session.id
             ORDER BY session.started_at DESC LIMIT 1",
                [],
                |row| {
                    let id: String = row.get(0)?;
                    Ok(CollectionSession {
                        collection_id: id.clone(),
                        session_id: id,
                        dataset_id: row.get(1)?,
                        collection_type: row.get(2)?,
                        total_count: row.get(3)?,
                        answered_count: row.get(4)?,
                        correct_count: row.get(5)?,
                        wrong_count: row.get(6)?,
                        new_word_count: row.get(7)?,
                        wrong_sense_uids: Vec::new(),
                    })
                },
            )
            .optional()
            .map_err(database_error)?;
        let Some(mut session) = session else {
            return Ok(None);
        };
        let mut statement = user
            .prepare(
                "SELECT DISTINCT sense_uid FROM review_event
             WHERE session_id = ?1 AND correct = 0 ORDER BY answered_at",
            )
            .map_err(database_error)?;
        session.wrong_sense_uids = statement
            .query_map([&session.session_id], |row| row.get::<_, String>(0))
            .map_err(database_error)?
            .collect::<rusqlite::Result<_>>()
            .map_err(database_error)?;
        Ok(Some(session))
    }

    fn submit_answer(
        &self,
        collection_id: &str,
        question_id: &str,
        selected_option_id: &str,
        latency_ms: Option<u32>,
    ) -> Result<AnswerResultDto, ApplicationError> {
        let pending = self.pending_answer(collection_id, question_id)?;
        let (ordinal, sense_uid, dataset_id, collection_type) = pending;
        let (question, detail, word_senses) = {
            let content = self.content()?;
            let question =
                read_model::build_question(&content, collection_id, ordinal, &sense_uid, 0, 0)
                    .map_err(database_error)?
                    .ok_or_else(|| ApplicationError::NotFound(sense_uid.clone()))?;
            let detail = read_model::sense_detail(&content, &sense_uid)
                .map_err(database_error)?
                .ok_or_else(|| ApplicationError::NotFound(sense_uid.clone()))?;
            let word_senses =
                read_model::word_senses(&content, &sense_uid).map_err(database_error)?;
            (question, detail, word_senses)
        };
        let selected = question
            .options
            .iter()
            .find(|option| option.option_id == selected_option_id)
            .ok_or_else(|| {
                ApplicationError::InvalidInput(
                    "selected option is not part of the question".to_owned(),
                )
            })?;
        // Both self-assessment choices refer to the same sense, with distinct option IDs.
        let correct = selected_option_id == sense_uid;
        let was_new = answer_history::record_answer(
            self,
            answer_history::AnswerWrite {
                collection_id,
                ordinal,
                sense_uid: &sense_uid,
                dataset_id: dataset_id.as_deref(),
                collection_type: &collection_type,
                selected_sense_uid: &selected.sense_uid,
                word_senses: &word_senses,
                latency_ms,
                correct,
                options_json: serde_json::to_string(&question.options)
                    .map_err(|error| ApplicationError::Infrastructure(error.to_string()))?,
            },
        )?;
        Ok(AnswerResultDto {
            correct,
            was_new,
            correct_sense_uid: sense_uid,
            selected_sense_uid: selected.sense_uid.clone(),
            lemma: detail.lemma,
            ipa: detail.ipa,
            zh_gloss: detail.zh_gloss,
            example_en: detail.example_en,
            example_zh: detail.example_zh,
        })
    }

    fn finish_session(&self, session_id: &str) -> Result<(), ApplicationError> {
        let mut user = self.user()?;
        let updated = schema::in_immediate_transaction(&mut user, |transaction| {
            transaction.execute(
                "UPDATE study_session SET ended_at = ?2 WHERE id = ?1 AND ended_at IS NULL",
                params![session_id, Utc::now().timestamp_millis()],
            )
        })
        .map_err(database_error)?;
        if updated == 0 {
            return Err(ApplicationError::NotFound(session_id.to_owned()));
        }
        Ok(())
    }
}

impl SqliteStore {
    fn resolve_collection(&self, spec: &CollectionSpec) -> Result<Vec<String>, ApplicationError> {
        let candidates = {
            let content = self.content()?;
            match spec.dataset_id() {
                Some(dataset_id) => self.dataset_words(&content, dataset_id)?,
                None => match spec {
                    CollectionSpec::Custom { sense_uids } => sense_uids.clone(),
                    CollectionSpec::MyVocabulary => self.available_vocabulary_uids(&content)?,
                    _ => read_model::all_sense_uids(&content).map_err(database_error)?,
                },
            }
        };
        let progress = self.load_progress()?;
        Ok(resolve_collection(spec, candidates, &progress))
    }

    pub(crate) fn load_progress(&self) -> Result<HashMap<String, WordProgress>, ApplicationError> {
        let word_by_sense = {
            let content = self.content()?;
            read_model::sense_lemmas(&content).map_err(database_error)?
        };
        let user = self.user()?;
        let mut statement = user
            .prepare(
                "SELECT sense_uid, attempt_count, correct_count, wrong_count,
                    last_result, last_answered_at, last_wrong_at
                 FROM word_stat",
            )
            .map_err(database_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    WordProgress {
                        attempt_count: row.get(1)?,
                        correct_count: row.get(2)?,
                        wrong_count: row.get(3)?,
                        last_result: row.get(4)?,
                        last_answered_at: row.get(5)?,
                        last_wrong_at: row.get(6)?,
                    },
                ))
            })
            .map_err(database_error)?;
        let stats = rows
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(database_error)?;
        let mut progress_by_word = HashMap::new();
        for (sense_uid, progress) in stats {
            let Some(lemma) = word_by_sense.get(&sense_uid) else {
                continue;
            };
            merge_progress(progress_by_word.entry(lemma.clone()).or_default(), progress);
        }
        Ok(word_by_sense
            .into_iter()
            .filter_map(|(sense_uid, lemma)| {
                progress_by_word
                    .get(&lemma)
                    .cloned()
                    .map(|value| (sense_uid, value))
            })
            .collect())
    }

    fn pending_answer(
        &self,
        collection_id: &str,
        question_id: &str,
    ) -> Result<(u32, String, Option<String>, String), ApplicationError> {
        let user = self.user()?;
        let pending = user
            .query_row(
                "SELECT item.ordinal, item.sense_uid, session.dataset_id,
                        session.collection_type
                 FROM session_item item
                 JOIN study_session session ON session.id = item.session_id
                 WHERE item.session_id = ?1 AND item.answered = 0 AND session.ended_at IS NULL
                 ORDER BY item.ordinal LIMIT 1",
                [collection_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(database_error)?
            .ok_or_else(|| ApplicationError::NotFound(question_id.to_owned()))?;
        let expected_id = format!("{collection_id}:{}", pending.0);
        if question_id != expected_id {
            return Err(ApplicationError::Conflict(
                "question is no longer current".to_owned(),
            ));
        }
        Ok(pending)
    }
}

fn merge_progress(current: &mut WordProgress, incoming: WordProgress) {
    current.attempt_count += incoming.attempt_count;
    current.correct_count += incoming.correct_count;
    current.wrong_count += incoming.wrong_count;
    if incoming.last_answered_at > current.last_answered_at {
        current.last_result = incoming.last_result;
        current.last_answered_at = incoming.last_answered_at;
    }
    current.last_wrong_at = current.last_wrong_at.max(incoming.last_wrong_at);
}
