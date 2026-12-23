//! 歷屆試題例句 (#643): sentences that really stood in 學測／統測 English papers among the
//! platform materials. Search, text and source are code only; no model is asked.

mod index;
mod matching;
mod papers;
mod sentences;
mod units;

use std::collections::BTreeSet;
use std::sync::Arc;

use serde::Serialize;
use sqlx::PgPool;

use matching::{Found, Part, Query};
use papers::Paper;
pub use papers::{sync, sync_as, Row};

use crate::error::{AppError, AppResult};
use crate::vocabulary::{self, Lexicon};
use crate::worksheet::{ExampleKind, RealExample, RealSource};

const MSG_NO_PAPERS: &str = "平台教材裡還沒有學測或統測的英文試題。";
const MSG_NO_FIXED_WORDS: &str = "這個句型沒有固定的字可以找，例如 so … that。";
pub const MSG_GONE: &str = "有歷屆試題的句子找不到原文了，請重新找一次。";
/// Hits listed per word and for a pattern.
const WORD_HITS: usize = 8;
const PATTERN_HITS: usize = 20;

#[derive(Debug, Serialize)]
pub struct Hit {
    pub material_id: i64,
    pub text: String,
    /// The text cut at what was searched for; joined it is `text`.
    pub parts: Vec<Part>,
    pub kind: ExampleKind,
    pub blank: bool,
    pub label: String,
    pub no: String,
}

#[derive(Debug, Serialize)]
pub struct Group {
    /// `None` for a pattern search.
    pub word: Option<String>,
    /// Hits not listed.
    pub more: usize,
    pub hits: Vec<Hit>,
}

#[derive(Debug, Serialize)]
pub struct Results {
    /// Exam papers searched.
    pub papers: usize,
    pub message: Option<String>,
    pub groups: Vec<Group>,
}

/// What to look for.
#[derive(Debug, Clone)]
pub enum Asked {
    Words(Vec<String>),
    Pattern(String),
}

fn hit_of(paper: &Paper, found: Found) -> Hit {
    Hit {
        material_id: paper.material_id,
        parts: matching::parts(&found.text, &found.ranges),
        text: found.text,
        kind: found.kind,
        blank: found.blank,
        label: paper.label.clone(),
        no: found.no,
    }
}

fn group(papers: &[Paper], query: &Query, word: Option<String>, most: usize) -> Group {
    let mut found = matching::search(papers, query);
    let more = found.len().saturating_sub(most);
    found.truncate(most);
    Group {
        word,
        more,
        hits: found
            .into_iter()
            .map(|f| hit_of(&papers[f.paper], f))
            .collect(),
    }
}

/// What was asked for as queries, each with the word it is listed under and the most hits
/// listed; none for a pattern without fixed words.
fn queries<'a>(asked: &Asked, lex: Option<&'a Lexicon>) -> Vec<(Option<String>, Query<'a>, usize)> {
    match asked {
        Asked::Words(words) => words
            .iter()
            .map(|w| (Some(w.clone()), Query::word(w), WORD_HITS))
            .collect(),
        Asked::Pattern(pattern) => Query::pattern(pattern, lex)
            .map(|q| (None, q, PATTERN_HITS))
            .into_iter()
            .collect(),
    }
}

/// `groups`, or why there are none.
fn results(papers: usize, asked: &Asked, groups: Vec<Group>) -> Results {
    let message = if papers == 0 {
        Some(MSG_NO_PAPERS)
    } else if groups.is_empty() && matches!(asked, Asked::Pattern(_)) {
        Some(MSG_NO_FIXED_WORDS)
    } else {
        None
    };
    Results {
        papers,
        message: message.map(str::to_string),
        groups: if papers == 0 { Vec::new() } else { groups },
    }
}

async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("exam search: {e}")))
}

/// The same search over materials as they are, without the index: what [`search`] must give.
pub fn scan(rows: Vec<Row>, lex: Option<&Lexicon>, asked: &Asked) -> Results {
    let papers = papers::read(rows);
    let groups = queries(asked, lex)
        .into_iter()
        .map(|(word, query, most)| group(&papers, &query, word, most))
        .collect();
    results(papers.len(), asked, groups)
}

/// Searches every paper through the index: of each word or pattern, only the entries that could
/// match it are loaded and compared.
pub async fn search(db: &PgPool, lex: Option<Arc<Lexicon>>, asked: Asked) -> AppResult<Results> {
    sync(db).await?;
    let (shelf, words): (Vec<Paper>, Vec<Vec<String>>) =
        papers::shelf(db, None).await?.into_iter().unzip();
    let papers = papers::without_ocr_copies(shelf);
    let ids: Vec<i64> = papers.iter().map(|p| p.material_id).collect();
    let (lex_too, asked_too) = (lex.clone(), asked.clone());
    let wanted = off_thread(move || {
        let vocabulary: BTreeSet<&str> = words.iter().flatten().map(String::as_str).collect();
        let vocabulary: Vec<&str> = vocabulary.into_iter().collect();
        queries(&asked_too, lex_too.as_deref())
            .iter()
            .map(|(_, query, _)| query.wanted(&vocabulary))
            .collect::<Vec<_>>()
    })
    .await?;
    let mut entries = Vec::new();
    for sets in wanted {
        entries.push(index::candidates(db, &ids, sets).await?);
    }
    off_thread(move || {
        let groups = queries(&asked, lex.as_deref())
            .into_iter()
            .zip(entries)
            .map(|((word, query, most), entries)| {
                group(&papers::filled(&papers, entries), &query, word, most)
            })
            .collect();
        results(papers.len(), &asked, groups)
    })
    .await
}

/// The pick with its source, when `paper` really has this text for its word or the pattern.
fn found_in(
    paper: &[Paper],
    pick: &RealExample,
    pattern: Option<&str>,
    lex: Option<&Lexicon>,
) -> Option<RealExample> {
    let query = match &pick.word {
        Some(word) => Query::word(word),
        None => Query::pattern(pattern?, lex)?,
    };
    let found = matching::all(paper, &query)
        .into_iter()
        .find(|f| f.text == pick.text)?;
    Some(RealExample {
        material_id: pick.material_id,
        text: found.text,
        kind: found.kind,
        blank: found.blank,
        label: paper[found.paper].label.clone(),
        no: found.no,
        word: pick.word.clone(),
        source: RealSource::Exam,
    })
}

/// Fills in what only the server says of each pick, by reading its paper again. A pick already
/// in `known` is taken from there, so a paper deleted since does not block saving. What the
/// client says about the source is never used.
pub async fn resolve(
    db: &PgPool,
    picks: &mut [RealExample],
    known: &[RealExample],
    pattern: Option<&str>,
) -> AppResult<()> {
    let mut unknown = Vec::new();
    for (i, pick) in picks.iter_mut().enumerate() {
        match known.iter().find(|k| k.same_pick(pick)) {
            Some(k) => *pick = k.clone(),
            None => unknown.push(i),
        }
    }
    if unknown.is_empty() {
        return Ok(());
    }
    sync(db).await?;
    let ids: Vec<i64> = unknown.iter().map(|&i| picks[i].material_id).collect();
    // Every copy: one read by OCR may have been picked before the other copy came.
    let papers: Vec<Paper> = papers::shelf(db, Some(&ids))
        .await?
        .into_iter()
        .map(|(paper, _)| paper)
        .collect();
    let entries = index::entries(db, &ids).await?;
    let lex = if unknown.iter().any(|&i| picks[i].word.is_none()) {
        vocabulary::load_lexicon(db).await?
    } else {
        None
    };
    let asked: Vec<RealExample> = unknown.iter().map(|&i| picks[i].clone()).collect();
    let pattern = pattern.map(str::to_string);
    let found = off_thread(move || {
        let papers = papers::filled(&papers, entries);
        asked
            .iter()
            .map(|pick| {
                let paper: Vec<Paper> = papers
                    .iter()
                    .filter(|p| p.material_id == pick.material_id)
                    .cloned()
                    .collect();
                found_in(&paper, pick, pattern.as_deref(), lex.as_ref())
            })
            .collect::<Vec<_>>()
    })
    .await?;
    for (i, filled) in unknown.into_iter().zip(found) {
        picks[i] = filled.ok_or_else(|| AppError::bad_request(MSG_GONE))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
