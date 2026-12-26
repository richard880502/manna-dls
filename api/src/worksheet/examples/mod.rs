//! 例句 (#643, #674): sentences from the 學測／統測 English papers among the platform materials
//! and from openly licensed corpora. Search, text and source are code only; no model is asked.

mod corpus;
pub mod exams;
pub mod hidden;
pub mod literal;
mod lookup;
mod query;

use std::sync::{Arc, LazyLock};

use serde::Serialize;
use sqlx::PgPool;
use tokio::sync::Semaphore;

pub use corpus::phrases::CommonPhrase;
pub use query::Part;
use query::Query;

use crate::error::{AppError, AppResult};
use crate::vocabulary::{self, Lexicon};
use crate::worksheet::checks::phrases::{AlsoFits, Pair};
use crate::worksheet::{Credit, ExampleKind, RealExample, RealSource};

pub const MSG_GONE: &str = "有例句找不到原文了，請重新找一次。";
const MSG_NO_FIXED_WORDS: &str = "這個句型沒有固定的字可以找，例如 so … that。";
/// Hits listed on a shelf.
const MOST_HITS: usize = 24;

/// Where teachers read an example comes from: the corpora are grouped by what they read like.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Shelf {
    Exam,
    Daily,
    Articles,
    Stories,
}

impl Shelf {
    /// The shelf a dataset's sentences are on.
    fn of(source: RealSource) -> Shelf {
        match source {
            RealSource::Exam => Shelf::Exam,
            RealSource::Tatoeba => Shelf::Daily,
            RealSource::Gum | RealSource::GlobalVoices | RealSource::Voa => Shelf::Articles,
            RealSource::Gutenberg => Shelf::Stories,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Hit {
    pub source: RealSource,
    /// The paper; 0 for a corpus sentence.
    pub material_id: i64,
    /// A corpus sentence's name; "" for an exam's.
    pub key: String,
    pub text: String,
    /// The text cut at what was searched for; joined it is `text`.
    pub parts: Vec<Part>,
    pub kind: ExampleKind,
    pub blank: bool,
    pub label: String,
    pub no: String,
    pub credit: Option<Credit>,
    /// The highest 大考中心 level of a corpus sentence's words.
    pub level: Option<u8>,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ShelfHits {
    pub shelf: Shelf,
    pub message: Option<String>,
    /// Hits not listed.
    pub more: usize,
    pub hits: Vec<Hit>,
}

#[derive(Debug, Serialize)]
pub struct Group {
    /// `None` for a pattern search.
    pub word: Option<String>,
    /// Every shelf, in [`Shelf`]'s order.
    pub shelves: Vec<ShelfHits>,
}

#[derive(Debug, Serialize)]
pub struct Results {
    pub message: Option<String>,
    pub groups: Vec<Group>,
}

/// What to look for.
#[derive(Debug, Clone)]
pub enum Asked {
    Words(Vec<String>),
    Pattern(String),
}

/// What was asked for as queries, each with the word it is listed under; none for a pattern
/// without fixed words.
fn queries<'a>(asked: &Asked, lex: Option<&'a Lexicon>) -> Vec<(Option<String>, Query<'a>)> {
    match asked {
        Asked::Words(words) => words
            .iter()
            .map(|w| (Some(w.clone()), Query::word(w)))
            .collect(),
        Asked::Pattern(pattern) => Query::pattern(pattern, lex)
            .map(|q| (None, q))
            .into_iter()
            .collect(),
    }
}

/// How much of the searching runs at once: when a whole school searches, the rest wait their
/// turn, and one processor is left for every other page.
static AT_ONCE: LazyLock<Semaphore> = LazyLock::new(|| {
    let processors = std::thread::available_parallelism().map_or(2, |n| n.get());
    Semaphore::new(processors.saturating_sub(1).max(1))
});

async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> AppResult<T> {
    let _turn = AT_ONCE.acquire().await;
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("example search: {e}")))
}

/// Searches every shelf for each word, or for the pattern.
pub async fn search(db: &PgPool, lex: Option<Arc<Lexicon>>, asked: Asked) -> AppResult<Results> {
    let hidden = hidden::keys(db).await?;
    let exam = exams::search(db, lex.clone(), asked.clone()).await?;
    off_thread(move || {
        let (words, queries): (Vec<_>, Vec<_>) =
            queries(&asked, lex.as_deref()).into_iter().unzip();
        let message = (words.is_empty() && matches!(asked, Asked::Pattern(_)))
            .then(|| MSG_NO_FIXED_WORDS.to_string());
        let corpora = corpus::search(&queries, lex.as_deref(), &hidden);
        let groups = words
            .into_iter()
            .zip(exam)
            .zip(corpora)
            .map(|((word, exam), corpora)| {
                let mut shelves = vec![exam];
                shelves.extend(corpora);
                Group { word, shelves }
            })
            .collect();
        Results { message, groups }
    })
    .await
}

/// Fills in what only the server says of each pick, by finding its sentence again. A pick
/// already in `known` is taken from there, so a paper deleted or a sentence hidden since does
/// not block saving; only the wish for a source note is the new one. What the client says about
/// the source is never used.
pub async fn resolve(
    db: &PgPool,
    picks: &mut [RealExample],
    known: &[RealExample],
    pattern: Option<&str>,
) -> AppResult<()> {
    let (mut of_exams, mut of_corpora) = (Vec::new(), Vec::new());
    for (i, pick) in picks.iter_mut().enumerate() {
        match known.iter().find(|k| k.same_pick(pick)) {
            Some(k) => {
                *pick = RealExample {
                    note: pick.note,
                    ..k.clone()
                }
            }
            None if pick.source == RealSource::Exam => of_exams.push(i),
            None => of_corpora.push(i),
        }
    }
    if of_exams.is_empty() && of_corpora.is_empty() {
        return Ok(());
    }
    let asked =
        |list: &[usize]| -> Vec<RealExample> { list.iter().map(|&i| picks[i].clone()).collect() };
    let (exam_picks, corpus_picks) = (asked(&of_exams), asked(&of_corpora));
    let lex = if picks.iter().any(|p| p.word.is_none()) {
        vocabulary::load_lexicon(db).await?.map(Arc::new)
    } else {
        None
    };
    let pattern = pattern.map(str::to_string);
    let mut found = Vec::new();
    if !exam_picks.is_empty() {
        let exam = exams::resolve(db, exam_picks, pattern.clone(), lex.clone()).await?;
        found.extend(of_exams.into_iter().zip(exam));
    }
    if !corpus_picks.is_empty() {
        let hidden = hidden::keys(db).await?;
        let corpus = off_thread(move || {
            corpus_picks
                .iter()
                .map(|pick| corpus::found(pick, pattern.as_deref(), lex.as_deref(), &hidden))
                .collect::<Vec<_>>()
        })
        .await?;
        found.extend(of_corpora.into_iter().zip(corpus));
    }
    for (i, filled) in found {
        picks[i] = filled.ok_or_else(|| AppError::bad_request(MSG_GONE))?;
    }
    Ok(())
}

/// The phrase each word is most often used in, with a sentence of the corpora; `None` for a word
/// they have none for.
pub async fn phrases(
    db: &PgPool,
    lex: Option<Arc<Lexicon>>,
    words: Vec<String>,
) -> AppResult<Vec<Option<CommonPhrase>>> {
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let hidden = hidden::keys(db).await?;
    off_thread(move || corpus::phrases::phrases(&words, lex.as_deref(), &hidden)).await
}

/// The words of each set that the corpora have where another word's gap is.
pub async fn also_fit(sets: Vec<Vec<Pair>>) -> AppResult<Vec<AlsoFits>> {
    off_thread(move || corpus::phrases::also_fit(&sets)).await
}

/// Reads the bundled corpora, so that the first teacher does not wait for it.
pub fn warm_up() {
    corpus::warm_up();
}
