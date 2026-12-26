//! `POST /api/word-suggestions` (docs/api/worksheets.md): 「請 Manna 從文章挑」 the words of a
//! 單字學習單. The text is named as for the objective drafts; nothing is stored but the usual
//! record of an AI call.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::audit::log_usage;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppError, AppResult};
use crate::materials::PastedMaterial;
use crate::prep::own_request;
use crate::worksheet::material::AskedText;
use crate::worksheet::pattern_suggest::Asked;
use crate::worksheet::word_suggest::{self, Suggestions};
use crate::AppState;

const MSG_NEEDS_MATERIAL: &str = "挑單字需要教材：請上傳檔案、從教材庫選，或貼上課文。";
const MSG_COUNT: &str = "要挑的字數要在 1 到 30 之間。";
const DEFAULT_COUNT: usize = 8;

fn pick_count(count: Option<usize>) -> AppResult<usize> {
    match count {
        None => Ok(DEFAULT_COUNT),
        Some(c) if (1..=30).contains(&c) => Ok(c),
        Some(_) => Err(AppError::bad_request(MSG_COUNT)),
    }
}

#[derive(Debug, Deserialize)]
pub struct SuggestWords {
    /// One of the teacher's (or a platform) library materials with text; wins over `material`.
    pub material_id: Option<i64>,
    /// Pasted text: used for the suggestions only, not stored.
    pub material: Option<PastedMaterial>,
    /// With `material_id`, only these paragraphs (ids) are read.
    pub paragraph_ids: Option<Vec<String>>,
    pub class_id: Option<i64>,
    /// 「教師的要求」; a bare chip or tool label is none.
    pub request: Option<String>,
    /// How many words to pick (1–30, default 8).
    pub count: Option<usize>,
}

pub async fn suggest(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SuggestWords>,
) -> AppResult<Json<Suggestions>> {
    let db = &state.db;
    let request = own_request(req.request.as_deref())?;
    let count = pick_count(req.count)?;
    // Not flattened into the request: the error for a wrongly typed field would lose its path.
    let source = AskedText {
        material_id: req.material_id,
        material: req.material,
        paragraph_ids: req.paragraph_ids,
        class_id: req.class_id,
    };
    let material = source.read(db, teacher.id(), MSG_NEEDS_MATERIAL).await?;
    let asked = Asked {
        teacher_id: teacher.id(),
        track: teacher.track(),
        material: &material,
        class_id: req.class_id,
    };
    let (result, interaction_id) = word_suggest::suggest(&state, &asked, request, count).await?;
    let mut entry = source.logged(&material);
    entry["status"] = json!(result.status);
    entry["interaction_id"] = json!(interaction_id);
    entry["shown"] = json!(result.words.len());
    log_usage(db, teacher.id(), "words_suggested", entry).await?;
    Ok(Json(result))
}
