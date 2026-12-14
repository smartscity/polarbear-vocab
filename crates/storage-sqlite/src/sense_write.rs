//! Shared sense writes for CSV import, reading captures and cross-device merges.
use polarbear_vocab_domain::ImportedSense;
use rusqlite::{OptionalExtension, Transaction, params};
use uuid::Uuid;

pub(crate) fn ensure_import_source(transaction: &Transaction<'_>) -> rusqlite::Result<i64> {
    let existing = transaction
        .query_row(
            "SELECT id FROM source WHERE name = 'User CSV Import'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        return Ok(id);
    }
    transaction.execute(
        "INSERT INTO source(name, license, url, attribution)
         VALUES ('User CSV Import', 'User supplied', NULL, 'Imported locally by the user')",
        [],
    )?;
    Ok(transaction.last_insert_rowid())
}

pub(crate) fn upsert_sense(
    transaction: &Transaction<'_>,
    entry: &ImportedSense,
    source_id: i64,
) -> rusqlite::Result<bool> {
    let existing_word: Option<(i64, String)> = transaction
        .query_row(
            "SELECT w.id, w.lemma FROM sense s JOIN word w ON w.id=s.word_id WHERE s.uid=?1",
            [&entry.sense_uid],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let inserted = existing_word.is_none();
    if let Some((id, lemma)) = existing_word {
        let word_id = if lemma == entry.lemma {
            id
        } else {
            rename_sense_word(transaction, id, entry)?
        };
        transaction.execute(
            "UPDATE sense SET source_id = ?2, pos = ?3, quiz_prompt_zh = ?4,
                              zh_gloss = ?5, word_id = ?6 WHERE uid = ?1",
            params![
                entry.sense_uid,
                source_id,
                entry.part_of_speech,
                entry.quiz_prompt_zh,
                entry.gloss_zh,
                word_id
            ],
        )?;
    } else {
        let word_id = insert_word(transaction, entry)?;
        transaction.execute(
            "INSERT INTO sense(
                uid, word_id, source_id, pos, quiz_prompt_zh, zh_gloss,
                en_definition, cefr
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, '', 'UNSPECIFIED')",
            params![
                entry.sense_uid,
                word_id,
                source_id,
                entry.part_of_speech,
                entry.quiz_prompt_zh,
                entry.gloss_zh
            ],
        )?;
    }
    let sense_id: i64 = transaction.query_row(
        "SELECT id FROM sense WHERE uid = ?1",
        [&entry.sense_uid],
        |row| row.get(0),
    )?;
    upsert_pronunciation(transaction, sense_id, entry)?;
    upsert_example(transaction, sense_id, entry)?;
    Ok(inserted)
}

fn rename_sense_word(
    transaction: &Transaction<'_>,
    word_id: i64,
    entry: &ImportedSense,
) -> rusqlite::Result<i64> {
    // A CSV update may rename one sense of a word shared by several datasets.
    let shared: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM sense WHERE word_id=?1 AND uid<>?2)",
        params![word_id, entry.sense_uid],
        |row| row.get(0),
    )?;
    if shared {
        return insert_word(transaction, entry);
    }
    transaction.execute(
        "UPDATE word SET lemma = ?2 WHERE id = ?1",
        params![word_id, entry.lemma],
    )?;
    Ok(word_id)
}

fn insert_word(transaction: &Transaction<'_>, entry: &ImportedSense) -> rusqlite::Result<i64> {
    transaction.execute(
        "INSERT INTO word(uid, lemma, frequency_rank) VALUES (?1, ?2, NULL)",
        params![Uuid::new_v4().to_string(), entry.lemma],
    )?;
    Ok(transaction.last_insert_rowid())
}

fn upsert_pronunciation(
    transaction: &Transaction<'_>,
    sense_id: i64,
    entry: &ImportedSense,
) -> rusqlite::Result<()> {
    for (accent, ipa) in [("en-US", &entry.ipa_us), ("en-GB", &entry.ipa_uk)] {
        transaction.execute(
            "INSERT INTO pronunciation(sense_id, accent, ipa) VALUES (?1, ?2, ?3)
             ON CONFLICT(sense_id, accent) DO UPDATE SET ipa = excluded.ipa",
            params![sense_id, accent, ipa],
        )?;
    }
    Ok(())
}

fn upsert_example(
    transaction: &Transaction<'_>,
    sense_id: i64,
    entry: &ImportedSense,
) -> rusqlite::Result<()> {
    let updated = transaction.execute(
        "UPDATE example SET sentence_en = ?2, sentence_zh = ?3
         WHERE sense_id = ?1 AND is_primary = 1",
        params![sense_id, entry.example_en, entry.example_zh],
    )?;
    if updated == 0 {
        transaction.execute(
            "INSERT INTO example(sense_id, sentence_en, sentence_zh, is_primary)
             VALUES (?1, ?2, ?3, 1)",
            params![sense_id, entry.example_en, entry.example_zh],
        )?;
    }
    Ok(())
}
