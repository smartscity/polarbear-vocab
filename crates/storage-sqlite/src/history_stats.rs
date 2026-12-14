//! Rebuild derived counts from immutable answers using the same word identity as study.
use rusqlite::{Connection, Transaction};

use crate::{read_model, schema};

// Run under the startup migration backup. An installation that never exchanges
// packages must also receive the correction for historical multi-sense counts.
pub(super) fn upgrade(user: &mut Connection, content: &Connection) -> rusqlite::Result<()> {
    let current: bool = user.query_row(
        "SELECT EXISTS(SELECT 1 FROM schema_meta WHERE key='word_statistics' AND value='1')",
        [],
        |row| row.get(0),
    )?;
    if current {
        return Ok(());
    }
    schema::in_immediate_transaction(user, |tx| {
        if tx.query_row("SELECT EXISTS(SELECT 1 FROM review_event)", [], |r| {
            r.get::<_, bool>(0)
        })? {
            rebuild_statistics(tx, content)?;
        }
        tx.execute(
            "INSERT INTO schema_meta(key,value) VALUES('word_statistics','1')
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [],
        )?;
        Ok(())
    })
}

pub fn rebuild_statistics(tx: &Transaction<'_>, content: &Connection) -> rusqlite::Result<()> {
    let lemmas = serde_json::to_string(&read_model::sense_lemmas(content)?)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    // The temporary lookup never stores content database integer IDs in user history.
    tx.execute_batch(
        "CREATE TEMP TABLE review_word(uid TEXT PRIMARY KEY, lemma TEXT NOT NULL) WITHOUT ROWID;",
    )?;
    tx.execute(
        "INSERT INTO temp.review_word SELECT key, value FROM json_each(?1)",
        [lemmas],
    )?;
    tx.execute_batch(
        "DELETE FROM word_stat;
         INSERT INTO word_stat(
           sense_uid, attempt_count, correct_count, wrong_count, last_result,
           first_answered_at, last_answered_at, last_correct_at, last_wrong_at
         ) SELECT event.sense_uid, COUNT(*), SUM(event.correct), SUM(NOT event.correct),
           (SELECT CASE WHEN latest.correct = 1 THEN 'correct' ELSE 'wrong' END
            FROM review_event latest WHERE latest.sense_uid = event.sense_uid
            ORDER BY latest.answered_at DESC, latest.id DESC LIMIT 1),
           MIN(event.answered_at), MAX(event.answered_at),
           MAX(CASE WHEN event.correct = 1 THEN event.answered_at END),
           MAX(CASE WHEN event.correct = 0 THEN event.answered_at END)
         FROM review_event event GROUP BY event.sense_uid;
         CREATE TEMP VIEW review_attempt AS
           SELECT e.id, e.session_id, e.correct, e.answered_at,
               COALESCE('word:' || w.lemma, 'missing:' || e.sense_uid) AS identity_key
           FROM main.review_event e LEFT JOIN temp.review_word w ON e.sense_uid = w.uid;
         DELETE FROM daily_stat;
         INSERT INTO daily_stat(
           local_date, attempt_count, correct_count, wrong_count,
           unique_word_count, last_activity_at
         ) SELECT date(answered_at / 1000, 'unixepoch', 'localtime'), COUNT(*),
           SUM(correct), SUM(NOT correct), COUNT(DISTINCT identity_key), MAX(answered_at)
         FROM temp.review_attempt GROUP BY date(answered_at / 1000, 'unixepoch', 'localtime');",
    )?;
    rebuild_session_counts(tx)?;
    tx.execute_batch("DROP VIEW temp.review_attempt; DROP TABLE temp.review_word;")
}

fn rebuild_session_counts(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(
        "WITH attempts AS (
           SELECT session_id, correct,
             ROW_NUMBER() OVER (PARTITION BY identity_key ORDER BY answered_at, id) AS ordinal
           FROM temp.review_attempt
         ), totals AS (
           SELECT session_id, COUNT(*) AS attempts, SUM(correct) AS correct,
             SUM(ordinal = 1) AS new_words
           FROM attempts GROUP BY session_id
         )
         UPDATE study_session SET
           attempt_count = totals.attempts,
           correct_count = totals.correct,
           wrong_count = totals.attempts - totals.correct,
           new_word_count = totals.new_words
         FROM totals WHERE study_session.id = totals.session_id;",
    )
}
