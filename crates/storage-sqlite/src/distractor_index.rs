use rusqlite::{Transaction, params};

#[derive(Clone, Debug)]
struct Candidate {
    sense_uid: String,
    lemma: String,
    part_of_speech: String,
    prompt_zh: String,
    gloss_zh: String,
}

pub fn refresh_for(
    transaction: &Transaction<'_>,
    prompt_sense_uids: &[String],
) -> rusqlite::Result<()> {
    if prompt_sense_uids.is_empty() {
        return Ok(());
    }
    let candidates = load_candidates(transaction)?;
    let by_uid: std::collections::HashMap<_, _> = candidates
        .iter()
        .map(|candidate| (candidate.sense_uid.as_str(), candidate))
        .collect();
    for prompt_uid in prompt_sense_uids {
        let Some(prompt) = by_uid.get(prompt_uid.as_str()) else {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        };
        transaction.execute(
            "DELETE FROM distractor_edge WHERE prompt_sense_uid = ?1",
            [prompt_uid],
        )?;
        // With fewer than three choices, the study engine uses self-assessment.
        for (index, candidate) in best_choices(prompt, &candidates).enumerate() {
            transaction.execute(
                "INSERT INTO distractor_edge(
                    prompt_sense_uid, candidate_sense_uid, score, reason
                 ) VALUES (?1, ?2, ?3, 'lexical-shape-v1')",
                params![prompt_uid, candidate.sense_uid, 1.0 - index as f64 / 10.0],
            )?;
        }
    }
    Ok(())
}

fn best_choices<'a>(
    prompt: &Candidate,
    candidates: &'a [Candidate],
) -> impl Iterator<Item = &'a Candidate> {
    // Keep only the best three distinct words instead of sorting the whole lexicon per prompt.
    let mut best = Vec::with_capacity(4);
    for candidate in candidates {
        let rank = (
            candidate.part_of_speech != prompt.part_of_speech,
            candidate.lemma.len().abs_diff(prompt.lemma.len()),
            candidate.sense_uid.as_str(),
        );
        let index = best.partition_point(|(other_rank, _)| *other_rank < rank);
        if index == 3 || !eligible(prompt, candidate) {
            continue;
        }
        if let Some(previous) = best.iter().position(|(_, other): &(_, &Candidate)| {
            other.lemma.eq_ignore_ascii_case(&candidate.lemma)
        }) {
            if previous < index {
                continue;
            }
            best.remove(previous);
        }
        best.insert(index, (rank, candidate));
        best.truncate(3);
    }
    best.into_iter().map(|(_, candidate)| candidate)
}

fn load_candidates(transaction: &Transaction<'_>) -> rusqlite::Result<Vec<Candidate>> {
    let mut statement = transaction.prepare(
        "SELECT s.uid, w.lemma, s.pos, s.quiz_prompt_zh, s.zh_gloss
         FROM sense s JOIN word w ON w.id = s.word_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Candidate {
            sense_uid: row.get(0)?,
            lemma: row.get(1)?,
            part_of_speech: row.get(2)?,
            prompt_zh: row.get(3)?,
            gloss_zh: row.get(4)?,
        })
    })?;
    rows.collect()
}

fn eligible(prompt: &Candidate, candidate: &Candidate) -> bool {
    prompt.sense_uid != candidate.sense_uid
        && !prompt.lemma.eq_ignore_ascii_case(&candidate.lemma)
        && prompt.prompt_zh != candidate.prompt_zh
        && !meaning_overlaps(&prompt.gloss_zh, &candidate.gloss_zh)
}

fn meaning_overlaps(left: &str, right: &str) -> bool {
    let left = left.trim();
    let right = right.trim();
    !left.is_empty()
        && !right.is_empty()
        && (left == right || left.contains(right) || right.contains(left))
}
