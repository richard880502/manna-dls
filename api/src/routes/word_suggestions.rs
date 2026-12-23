//! `POST /api/word-suggestions` (docs/api/worksheets.md): 「請 Manna 從文章挑」 the words of a
//! 單字學習單. The text is named as for the objective drafts; nothing is stored but the usual
//! record of an AI call.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::audit::log_usage;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppResult};
use crate::materials::PastedMaterial;
use crate::prep::is_bare_label;
use crate::teaching_context::owned_class;
use crate::validation::max_chars_400;
use crate::worksheet::material;
use crate::worksheet::word_suggest::{self, Suggestions};
use crate::AppState;

const MSG_NEEDS_MATERIAL: &str = "挑單字需要教材：請上傳檔案、從教材庫選，或貼上課文。";
const MAX_REQUEST_CHARS: usize = 2000;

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
}

pub async fn suggest(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SuggestWords>,
) -> AppResult<Json<Suggestions>> {
    let db = &state.db;
    let request = req.request.as_deref().unwrap_or_default().trim();
    max_chars_400("內容", request, MAX_REQUEST_CHARS)?;
    let request = if is_bare_label(request) { "" } else { request };
    if let Some(class_id) = req.class_id {
        owned_class(db, class_id, teacher.id()).await?;
    }
    let material = material::requested(
        db,
        teacher.id(),
        req.material_id,
        req.material.as_ref(),
        req.paragraph_ids.as_deref(),
        MSG_NEEDS_MATERIAL,
    )
    .await?;
    let (result, interaction_id) = word_suggest::suggest(
        &state,
        teacher.id(),
        teacher.track(),
        &material,
        req.class_id,
        request,
    )
    .await?;
    log_usage(
        db,
        teacher.id(),
        "words_suggested",
        json!({
            "material_id": req.material_id, "paragraphs": material.paragraphs.len(),
            "selected": req.paragraph_ids.as_ref().is_some_and(|ids| !ids.is_empty()),
            "class_id": req.class_id, "status": result.status,
            "interaction_id": interaction_id, "shown": result.words.len(),
        }),
    )
    .await?;
    Ok(Json(result))
}
