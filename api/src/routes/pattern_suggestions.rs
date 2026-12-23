//! `POST /api/pattern-suggestions` and `POST /api/pattern-rule` (docs/api/worksheets.md): what
//! the home page asks before a 句型學習單. The text is named as for the word suggestions; nothing
//! is stored but the usual record of an AI call.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::audit::log_usage;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppError, AppResult};
use crate::materials::PastedMaterial;
use crate::prep::is_bare_label;
use crate::teaching_context::owned_class;
use crate::validation::max_chars_400;
use crate::worksheet::material::{self, Material};
use crate::worksheet::pattern_suggest::{self, Asked, Rule, Suggestions};
use crate::worksheet::{PatternAsk, MSG_NEED_PATTERN};
use crate::AppState;

const MSG_NEEDS_MATERIAL: &str = "挑句型需要教材：請上傳檔案、從教材庫選，或貼上課文。";
const MSG_USE_PICKS: &str = "這篇文章裡沒有這個句型，會用你選的歷屆試題句子。";
const MAX_REQUEST_CHARS: usize = 2000;

/// The fields that name the text and the class.
#[derive(Debug, Deserialize)]
pub struct Source {
    /// One of the teacher's (or a platform) library materials with text; wins over `material`.
    pub material_id: Option<i64>,
    /// Pasted text: used for this question only, not stored.
    pub material: Option<PastedMaterial>,
    /// With `material_id`, only these paragraphs (ids) are read.
    pub paragraph_ids: Option<Vec<String>>,
    pub class_id: Option<i64>,
}

impl Source {
    async fn read(&self, state: &AppState, teacher: &AuthTeacher) -> AppResult<Material> {
        if let Some(class_id) = self.class_id {
            owned_class(&state.db, class_id, teacher.id()).await?;
        }
        material::requested(
            &state.db,
            teacher.id(),
            self.material_id,
            self.material.as_ref(),
            self.paragraph_ids.as_deref(),
            MSG_NEEDS_MATERIAL,
        )
        .await
    }

    /// What the usage record says of the question; no text of the teacher's.
    fn logged(&self, material: &Material) -> serde_json::Value {
        json!({
            "material_id": self.material_id, "paragraphs": material.paragraphs.len(),
            "selected": self.paragraph_ids.as_ref().is_some_and(|ids| !ids.is_empty()),
            "class_id": self.class_id,
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct SuggestPatterns {
    #[serde(flatten)]
    pub source: Source,
    /// 「教師的要求」; a bare chip or tool label is none.
    pub request: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AskRule {
    #[serde(flatten)]
    pub source: Source,
    #[serde(default)]
    pub pattern: String,
    /// The textbook's sentences.
    #[serde(default)]
    pub examples: Vec<String>,
    /// How many past exam sentences are picked.
    #[serde(default)]
    pub real_examples: u32,
}

pub async fn suggest(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SuggestPatterns>,
) -> AppResult<Json<Suggestions>> {
    let request = req.request.as_deref().unwrap_or_default().trim();
    max_chars_400("內容", request, MAX_REQUEST_CHARS)?;
    let request = if is_bare_label(request) { "" } else { request };
    let material = req.source.read(&state, &teacher).await?;
    let asked = Asked {
        teacher_id: teacher.id(),
        track: teacher.track(),
        material: &material,
        class_id: req.source.class_id,
    };
    let (result, interaction_id) = pattern_suggest::suggest(&state, &asked, request).await?;
    let mut entry = req.source.logged(&material);
    entry["status"] = json!(result.status);
    entry["interaction_id"] = json!(interaction_id);
    entry["shown"] = json!(result.patterns.len());
    log_usage(&state.db, teacher.id(), "patterns_suggested", entry).await?;
    Ok(Json(result))
}

pub async fn rule(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<AskRule>,
) -> AppResult<Json<Rule>> {
    // The same trimming and limits as the settings.
    let ask = PatternAsk {
        pattern: req.pattern,
        examples: req.examples,
        ..PatternAsk::default()
    }
    .normalised()
    .map_err(AppError::bad_request)?;
    if !ask.pattern.chars().any(|c| c.is_ascii_alphabetic()) {
        return Err(AppError::bad_request(MSG_NEED_PATTERN));
    }
    let material = req.source.read(&state, &teacher).await?;
    let asked = Asked {
        teacher_id: teacher.id(),
        track: teacher.track(),
        material: &material,
        class_id: req.source.class_id,
    };
    let (mut result, interaction_id) =
        pattern_suggest::rule(&state, &asked, &ask.pattern, &ask.examples).await?;
    if req.real_examples > 0 && result.status == "shown" && !result.in_article {
        result.message = Some(MSG_USE_PICKS.to_string());
    }
    let mut entry = req.source.logged(&material);
    entry["status"] = json!(result.status);
    entry["interaction_id"] = json!(interaction_id);
    entry["in_article"] = json!(result.in_article);
    log_usage(&state.db, teacher.id(), "pattern_rule_asked", entry).await?;
    Ok(Json(result))
}
