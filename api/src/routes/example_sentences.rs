//! `POST /api/example-sentences` (docs/api/worksheets.md「例句」): 「找例句」, and the knowledge
//! managers' list of hidden sentences. No AI.

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::audit::log_usage;
use crate::auth::{AuthTeacher, Capability};
use crate::error::{ApiJson, AppError, AppResult};
use crate::vocabulary;
use crate::worksheet::examples::{self, hidden, Asked, Results, Shelf};
use crate::worksheet::{normalise_words, PatternAsk};
use crate::AppState;

const MSG_NEEDS_ONE: &str = "請先填要教的字或句型。";

#[derive(Debug, Deserialize)]
pub struct SearchExamples {
    #[serde(default)]
    pub words: Option<Vec<String>>,
    #[serde(default)]
    pub pattern: Option<String>,
}

impl SearchExamples {
    /// Exactly one of the two, within the sheets' own limits.
    fn asked(self) -> AppResult<Asked> {
        let words =
            normalise_words(&self.words.unwrap_or_default()).map_err(AppError::bad_request)?;
        let pattern = PatternAsk {
            pattern: self.pattern.unwrap_or_default(),
            ..PatternAsk::default()
        }
        .normalised()
        .map_err(AppError::bad_request)?
        .pattern;
        match (words.is_empty(), pattern.is_empty()) {
            (false, true) => Ok(Asked::Words(words)),
            (true, false) => Ok(Asked::Pattern(pattern)),
            _ => Err(AppError::bad_request(MSG_NEEDS_ONE)),
        }
    }
}

/// How many sentences a shelf has for what was asked, listed or not.
fn hits_on(results: &Results, shelf: Shelf) -> usize {
    results
        .groups
        .iter()
        .flat_map(|g| &g.shelves)
        .filter(|s| s.shelf == shelf)
        .map(|s| s.hits.len() + s.more)
        .sum()
}

pub async fn search(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SearchExamples>,
) -> AppResult<Json<Results>> {
    let asked = req.asked()?;
    let lex = vocabulary::active(&state).await?;
    // Numbers only: what was searched for is the teacher's own.
    let (words, pattern) = match &asked {
        Asked::Words(w) => (w.len(), false),
        Asked::Pattern(_) => (0, true),
    };
    let results = examples::search(&state.db, lex, asked).await?;
    log_usage(
        &state.db,
        teacher.id(),
        "example_sentences_searched",
        json!({
            "words": words,
            "pattern": pattern,
            "exam": hits_on(&results, Shelf::Exam),
            "daily": hits_on(&results, Shelf::Daily),
            "articles": hits_on(&results, Shelf::Articles),
            "stories": hits_on(&results, Shelf::Stories),
        }),
    )
    .await?;
    Ok(Json(results))
}

#[derive(Debug, Serialize)]
pub struct HiddenList {
    pub items: Vec<hidden::Hidden>,
}

pub async fn hidden_list(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<HiddenList>> {
    teacher.require(Capability::ManageKnowledge)?;
    Ok(Json(HiddenList {
        items: hidden::list(&state.db).await?,
    }))
}

#[derive(Debug, Deserialize)]
pub struct SetHidden {
    pub key: String,
    pub hidden: bool,
}

pub async fn set_hidden(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SetHidden>,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::ManageKnowledge)?;
    hidden::set(&state.db, &req.key, req.hidden, teacher.id()).await?;
    Ok(Json(json!({ "key": req.key, "hidden": req.hidden })))
}
