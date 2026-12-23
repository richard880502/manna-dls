//! `POST /api/exam-sentences` (docs/api/worksheets.md「歷屆試題例句」): 「找歷屆試題」. No AI.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::audit::log_usage;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppError, AppResult};
use crate::vocabulary;
use crate::worksheet::exam_sentences::{self, Asked, Results};
use crate::worksheet::{normalise_words, PatternAsk};
use crate::AppState;

const MSG_NEEDS_ONE: &str = "請先填要教的字或句型。";

#[derive(Debug, Deserialize)]
pub struct SearchExams {
    #[serde(default)]
    pub words: Option<Vec<String>>,
    #[serde(default)]
    pub pattern: Option<String>,
}

impl SearchExams {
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

pub async fn search(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SearchExams>,
) -> AppResult<Json<Results>> {
    let asked = req.asked()?;
    let lex = vocabulary::active(&state).await?;
    // Numbers only: what was searched for is the teacher's own.
    let (words, pattern) = match &asked {
        Asked::Words(w) => (w.len(), false),
        Asked::Pattern(_) => (0, true),
    };
    let results = exam_sentences::search(&state.db, lex, asked).await?;
    let hits: usize = results.groups.iter().map(|g| g.hits.len() + g.more).sum();
    log_usage(
        &state.db,
        teacher.id(),
        "exam_sentences_searched",
        json!({ "words": words, "pattern": pattern, "papers": results.papers, "hits": hits }),
    )
    .await?;
    Ok(Json(results))
}
