//! 歷屆試題例句 (#643): sentences that really stood in 學測／統測 English papers among the
//! platform materials. Search, text and source are code only; no model is asked.

mod matching;
mod papers;
mod sentences;
mod units;

use serde::Serialize;
use sqlx::PgPool;

use matching::{Found, Part, Query};
use papers::Paper;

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

fn run(papers: &[Paper], asked: &Asked, lex: Option<&Lexicon>) -> Results {
    let mut out = Results {
        papers: papers.len(),
        message: None,
        groups: Vec::new(),
    };
    if papers.is_empty() {
        out.message = Some(MSG_NO_PAPERS.to_string());
        return out;
    }
    match asked {
        Asked::Words(words) => {
            out.groups = words
                .iter()
                .map(|w| group(papers, &Query::word(w), Some(w.clone()), WORD_HITS))
                .collect();
        }
        Asked::Pattern(pattern) => match Query::pattern(pattern, lex) {
            Some(query) => out.groups = vec![group(papers, &query, None, PATTERN_HITS)],
            None => out.message = Some(MSG_NO_FIXED_WORDS.to_string()),
        },
    }
    out
}

async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("exam search: {e}")))
}

/// Searches every paper.
pub async fn search(
    db: &PgPool,
    lex: Option<std::sync::Arc<Lexicon>>,
    asked: Asked,
) -> AppResult<Results> {
    let rows = papers::rows(db, None).await?;
    off_thread(move || run(&papers::read(rows), &asked, lex.as_deref())).await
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
    let ids: Vec<i64> = unknown.iter().map(|&i| picks[i].material_id).collect();
    let rows = papers::rows(db, Some(&ids)).await?;
    let lex = if unknown.iter().any(|&i| picks[i].word.is_none()) {
        vocabulary::load_lexicon(db).await?
    } else {
        None
    };
    let asked: Vec<RealExample> = unknown.iter().map(|&i| picks[i].clone()).collect();
    let pattern = pattern.map(str::to_string);
    let found = off_thread(move || {
        let papers = papers::read(rows);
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
