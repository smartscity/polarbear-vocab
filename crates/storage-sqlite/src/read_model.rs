use std::collections::HashMap;

use polarbear_lexicon::SenseDetail;
use polarbear_vocab_domain::{DatasetSummary, QuestionOption, QuizQuestionDto};
use rusqlite::{Connection, OptionalExtension};

use crate::session_random;

pub fn list_datasets(connection: &Connection) -> rusqlite::Result<Vec<DatasetSummary>> {
    dataset_summaries(connection, None)
}

pub fn dataset_summary(
    connection: &Connection,
    dataset_id: &str,
) -> rusqlite::Result<Option<DatasetSummary>> {
    Ok(dataset_summaries(connection, Some(dataset_id))?.pop())
}

// Imported senses can have separate word rows. Match the notebook's case-insensitive
// spelling for counts and practice, while preserving individual sense UIDs in storage.
fn dataset_summaries(
    connection: &Connection,
    dataset_id: Option<&str>,
) -> rusqlite::Result<Vec<DatasetSummary>> {
    let mut statement = connection.prepare(
        "SELECT d.id, d.name, d.created_at, d.updated_at, d.preloaded,
                COUNT(DISTINCT lower(w.lemma))
         FROM dataset d
         LEFT JOIN dataset_item di ON di.dataset_id = d.id
         LEFT JOIN sense s ON s.uid = di.sense_uid
         LEFT JOIN word w ON w.id = s.word_id
         WHERE ?1 IS NULL OR d.id = ?1
         GROUP BY d.id
         ORDER BY d.preloaded DESC, d.created_at, d.name",
    )?;
    let rows = statement.query_map([dataset_id], |row| {
        Ok(DatasetSummary {
            id: row.get(0)?,
            name: row.get(1)?,
            created_at: row.get(2)?,
            updated_at: row.get(3)?,
            preloaded: row.get(4)?,
            word_count: row.get::<_, u32>(5)?,
        })
    })?;
    rows.collect()
}

pub fn dataset_sense_uids(
    connection: &Connection,
    dataset_id: &str,
) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT uid FROM (
           SELECT s.uid, di.sequence,
             ROW_NUMBER() OVER (
               PARTITION BY lower(w.lemma) ORDER BY di.sequence, s.uid
             ) AS word_rank
           FROM dataset_item di
           JOIN sense s ON s.uid = di.sense_uid
           JOIN word w ON w.id = s.word_id
           WHERE di.dataset_id = ?1
         ) WHERE word_rank = 1 ORDER BY sequence, uid",
    )?;
    let rows = statement.query_map([dataset_id], |row| row.get(0))?;
    rows.collect()
}

pub fn all_sense_uids(connection: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT MIN(s.uid) FROM sense s JOIN word w ON w.id=s.word_id
         GROUP BY lower(w.lemma) ORDER BY MIN(s.uid)",
    )?;
    let rows = statement.query_map([], |row| row.get(0))?;
    rows.collect()
}

pub fn sense_lemmas(connection: &Connection) -> rusqlite::Result<HashMap<String, String>> {
    let mut statement = connection.prepare(
        "SELECT sense.uid, lower(word.lemma)
         FROM sense JOIN word ON word.id = sense.word_id",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

pub fn word_senses(content: &Connection, uid: &str) -> rusqlite::Result<Vec<String>> {
    let mut statement = content.prepare(
        "SELECT s.uid FROM sense s JOIN word w ON w.id=s.word_id
         WHERE lower(w.lemma)=(SELECT lower(w2.lemma) FROM sense s2
           JOIN word w2 ON w2.id=s2.word_id WHERE s2.uid=?1)",
    )?;
    let mut uids = statement
        .query_map([uid], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    if uids.is_empty() {
        uids.push(uid.to_owned());
    }
    Ok(uids)
}

pub fn sense_details(
    connection: &Connection,
    sense_uids: &[String],
) -> rusqlite::Result<HashMap<String, SenseDetail>> {
    if sense_uids.is_empty() {
        return Ok(HashMap::new());
    }
    let ids = serde_json::to_string(sense_uids)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    let mut statement = connection.prepare(
        "SELECT s.uid, w.lemma, s.pos, s.quiz_prompt_zh, s.zh_gloss,
                COALESCE(p.ipa, ''), e.sentence_en, e.sentence_zh
         FROM sense s
         JOIN word w ON w.id = s.word_id
         LEFT JOIN pronunciation p ON p.sense_id = s.id AND p.accent = 'en-US'
         LEFT JOIN example e ON e.sense_id = s.id AND e.is_primary = 1
         WHERE s.uid IN (SELECT value FROM json_each(?1))",
    )?;
    let rows = statement.query_map([ids], map_sense_detail)?;
    let mut details = HashMap::new();
    for row in rows {
        let detail = row?;
        details.insert(detail.sense_uid.clone(), detail);
    }
    Ok(details)
}

pub fn sense_detail(
    connection: &Connection,
    sense_uid: &str,
) -> rusqlite::Result<Option<SenseDetail>> {
    connection
        .query_row(
            "SELECT s.uid, w.lemma, s.pos, s.quiz_prompt_zh, s.zh_gloss,
                    COALESCE(p.ipa, ''), e.sentence_en, e.sentence_zh
             FROM sense s
             JOIN word w ON w.id = s.word_id
             LEFT JOIN pronunciation p ON p.sense_id = s.id AND p.accent = 'en-US'
             LEFT JOIN example e ON e.sense_id = s.id AND e.is_primary = 1
             WHERE s.uid = ?1",
            [sense_uid],
            map_sense_detail,
        )
        .optional()
}

pub fn build_question(
    connection: &Connection,
    session_id: &str,
    ordinal: u32,
    sense_uid: &str,
    answered_count: u32,
    total_count: u32,
) -> rusqlite::Result<Option<QuizQuestionDto>> {
    let Some(detail) = sense_detail(connection, sense_uid)? else {
        return Ok(None);
    };
    let mut options = vec![QuestionOption {
        option_id: sense_uid.to_owned(),
        sense_uid: sense_uid.to_owned(),
        lemma: detail.lemma,
    }];
    let mut statement = connection.prepare(
        "SELECT candidate.uid, word.lemma
         FROM distractor_edge edge
         JOIN sense candidate ON candidate.uid = edge.candidate_sense_uid
         JOIN word ON word.id = candidate.word_id
         WHERE edge.prompt_sense_uid = ?1
         ORDER BY edge.score DESC, candidate.uid
         LIMIT 3",
    )?;
    let candidates = statement.query_map([sense_uid], |row| {
        let candidate_uid: String = row.get(0)?;
        Ok(QuestionOption {
            option_id: candidate_uid.clone(),
            sense_uid: candidate_uid,
            lemma: row.get(1)?,
        })
    })?;
    for candidate in candidates {
        let candidate = candidate?;
        if !options
            .iter()
            .any(|option| option.lemma.eq_ignore_ascii_case(&candidate.lemma))
        {
            options.push(candidate);
        }
    }
    let self_assessment = options.len() != 4 || detail.prompt_zh.trim().is_empty();
    let prompt = if self_assessment {
        let lemma = options[0].lemma.clone();
        options.truncate(1);
        options.push(QuestionOption {
            option_id: format!("{sense_uid}:not-recalled"),
            sense_uid: sense_uid.to_owned(),
            lemma: String::new(),
        });
        lemma
    } else {
        detail.prompt_zh
    };
    let question_id = format!("{session_id}:{ordinal}");
    if !self_assessment {
        session_random::shuffle_question_options(&mut options, &question_id);
    }
    Ok(Some(QuizQuestionDto {
        self_assessment,
        question_id,
        sense_uid: sense_uid.to_owned(),
        prompt_zh: prompt,
        options,
        answered_count,
        total_count,
    }))
}

fn map_sense_detail(row: &rusqlite::Row<'_>) -> rusqlite::Result<SenseDetail> {
    Ok(SenseDetail {
        sense_uid: row.get(0)?,
        lemma: row.get(1)?,
        part_of_speech: row.get(2)?,
        prompt_zh: row.get(3)?,
        zh_gloss: row.get(4)?,
        ipa: row.get(5)?,
        example_en: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
        example_zh: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
    })
}
