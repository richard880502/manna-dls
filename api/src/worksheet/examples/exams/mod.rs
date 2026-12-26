//! The shelf of the past exams (#643): sentences that really stood in 學測／統測 English papers
//! among the platform materials.

mod index;
mod matching;
mod papers;
mod sentences;
mod units;

use std::collections::BTreeSet;
use std::sync::Arc;

use sqlx::PgPool;

use matching::Found;
use papers::Paper;
pub use papers::{sync, sync_as, Row};
pub(in crate::worksheet) use units::{options_of, stem_of, OPTION};

use super::lookup::Lookup;
use super::query::{self, Query};
use super::{off_thread, queries, Asked, Hit, Shelf, ShelfHits, MOST_HITS};
use crate::error::AppResult;
use crate::vocabulary::Lexicon;
use crate::worksheet::{RealExample, RealSource};

const MSG_NO_PAPERS: &str = "平台教材裡還沒有學測或統測的英文試題。";

fn hit_of(paper: &Paper, found: Found) -> Hit {
    Hit {
        source: RealSource::Exam,
        material_id: paper.material_id,
        key: String::new(),
        parts: query::parts(&found.text, &found.ranges),
        text: found.text,
        kind: found.kind,
        blank: found.blank,
        label: paper.label.clone(),
        no: found.no,
        credit: None,
        level: None,
        before: None,
        after: None,
    }
}

/// The shelf of one query; `searched` is how many papers there are at all.
fn shelf(searched: usize, papers: &[Paper], query: &Query) -> ShelfHits {
    let mut found = matching::search(papers, query);
    let more = found.len().saturating_sub(MOST_HITS);
    found.truncate(MOST_HITS);
    ShelfHits {
        shelf: Shelf::Exam,
        message: (searched == 0).then(|| MSG_NO_PAPERS.to_string()),
        more,
        hits: found
            .into_iter()
            .map(|f| hit_of(&papers[f.paper], f))
            .collect(),
    }
}

/// The same search over materials as they are, without the index: what [`search`] must give.
pub fn scan(rows: Vec<Row>, lex: Option<&Lexicon>, asked: &Asked) -> Vec<ShelfHits> {
    let papers = papers::read(rows);
    queries(asked, lex)
        .into_iter()
        .map(|(_, query)| shelf(papers.len(), &papers, &query))
        .collect()
}

/// Searches every paper through the index: of each word or pattern, only the entries that could
/// match it are loaded and compared. One shelf for each query of `asked`.
pub async fn search(
    db: &PgPool,
    lex: Option<Arc<Lexicon>>,
    asked: Asked,
) -> AppResult<Vec<ShelfHits>> {
    sync(db).await?;
    let (shelved, words): (Vec<Paper>, Vec<Vec<String>>) =
        papers::shelf(db, None).await?.into_iter().unzip();
    let papers = papers::without_ocr_copies(shelved);
    let ids: Vec<i64> = papers.iter().map(|p| p.material_id).collect();
    let (lex_too, asked_too) = (lex.clone(), asked.clone());
    let wanted = off_thread(move || {
        let vocabulary: BTreeSet<&str> = words.iter().flatten().map(String::as_str).collect();
        let vocabulary = Lookup::new(vocabulary);
        queries(&asked_too, lex_too.as_deref())
            .iter()
            .map(|(_, query)| query.wanted(&vocabulary))
            .collect::<Vec<_>>()
    })
    .await?;
    let mut entries = Vec::new();
    for sets in wanted {
        entries.push(index::candidates(db, &ids, sets).await?);
    }
    off_thread(move || {
        queries(&asked, lex.as_deref())
            .into_iter()
            .zip(entries)
            .map(|((_, query), entries)| {
                shelf(papers.len(), &papers::filled(&papers, entries), &query)
            })
            .collect()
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
    let query = Query::of_pick(pick.word.as_deref(), pattern, lex)?;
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
        ..RealExample::default()
    })
}

/// Each of `asked` as its paper has it, `None` when it is not there.
pub(super) async fn resolve(
    db: &PgPool,
    asked: Vec<RealExample>,
    pattern: Option<String>,
    lex: Option<Arc<Lexicon>>,
) -> AppResult<Vec<Option<RealExample>>> {
    sync(db).await?;
    let ids: Vec<i64> = asked.iter().map(|p| p.material_id).collect();
    // Every copy: one read by OCR may have been picked before the other copy came.
    let papers: Vec<Paper> = papers::shelf(db, Some(&ids))
        .await?
        .into_iter()
        .map(|(paper, _)| paper)
        .collect();
    let entries = index::entries(db, &ids).await?;
    off_thread(move || {
        let papers = papers::filled(&papers, entries);
        asked
            .iter()
            .map(|pick| {
                let paper: Vec<Paper> = papers
                    .iter()
                    .filter(|p| p.material_id == pick.material_id)
                    .cloned()
                    .collect();
                found_in(&paper, pick, pattern.as_deref(), lex.as_deref())
            })
            .collect()
    })
    .await
}

#[cfg(test)]
mod tests;
