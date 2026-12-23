//! Creating a worksheet from a prep turn (做學習單／設計評量).

use serde_json::Value;

use super::activity::teacher_request;
use super::run::{TurnInput, MSG_MATERIAL_GONE};
use super::store::{self};
use super::{warmup_ideas, ActivityPlan, TurnKind, KIND_ACTIVITY};
use crate::application::worksheets::{CreateOverrides, CreateWorksheet, WorksheetService};
use crate::error::{AppError, AppResult};
use crate::worksheet::ai::{self as ws_ai};
use crate::worksheet::{
    Level, Settings, FMT_BLANK, FMT_CHOICE, FMT_MATCHING, FMT_SHORT, FMT_TRUE_FALSE, GEN_OBJECTIVES,
};
use crate::AppState;

/// The settings of an assessment: comprehension, vocabulary and grammar, closed formats plus
/// short answers, objectives shown, no warm-up, the standard version.
pub fn assessment_settings() -> Settings {
    Settings {
        student_tasks: ["理解內容", "字彙練習", "文法／句型練習"]
            .map(String::from)
            .to_vec(),
        answer_formats: [
            FMT_CHOICE,
            FMT_TRUE_FALSE,
            FMT_BLANK,
            FMT_MATCHING,
            FMT_SHORT,
        ]
        .map(String::from)
        .to_vec(),
        generation: vec![GEN_OBJECTIVES.to_string()],
        levels: vec![Level::Standard],
        minutes: None,
        ..Settings::default()
    }
}

/// The 引起動機 ideas of the session's latest done activity plan.
async fn plan_warmup(db: &sqlx::PgPool, session_id: i64) -> AppResult<Vec<String>> {
    let result: Option<Value> = sqlx::query_scalar(
        "SELECT result FROM prep_turns
          WHERE session_id = $1 AND kind = $2 AND status = 'done' AND result IS NOT NULL
          ORDER BY seq DESC LIMIT 1",
    )
    .bind(session_id)
    .bind(KIND_ACTIVITY)
    .fetch_optional(db)
    .await?;
    Ok(result
        .and_then(|r| serde_json::from_value::<ActivityPlan>(r).ok())
        .map(|p| warmup_ideas(&p))
        .unwrap_or_default())
}

/// Creates the worksheet of a turn that makes one and starts its generation. The session's
/// options and 「教師的要求」 go into its settings and request; a 閱讀理解題／差異化學習單／教學套件
/// worksheet is made per Bloom level, without the session's template (templates only make the
/// full worksheet) and without warm-up ideas (it has no warm-up).
pub(super) async fn start_worksheet(state: &AppState, input: &TurnInput) -> AppResult<()> {
    let db = &state.db;
    let session = &input.session;
    let teacher_id = session.teacher_id;
    let Some(material_id) = session.material_id else {
        return Err(AppError::bad_request(MSG_MATERIAL_GONE));
    };
    let kind = input.turn.kind;
    let assessment = kind == TurnKind::Assessment;
    // The template the turn recorded when it started (the session's then).
    let template_id = if kind == TurnKind::Worksheet {
        input.turn.template_id
    } else {
        None
    };
    let overrides = if assessment {
        let title: String = sqlx::query_scalar("SELECT title FROM materials WHERE id = $1")
            .bind(material_id)
            .fetch_optional(db)
            .await?
            .unwrap_or_default();
        let title = title.trim();
        CreateOverrides {
            title: Some(if title.is_empty() {
                "評量".to_string()
            } else {
                format!("評量：{title}")
            }),
            settings: Some(assessment_settings()),
            warmup: Vec::new(),
            prep_session_id: Some(session.id),
            known_examples: Vec::new(),
        }
    } else {
        CreateOverrides {
            warmup: if kind == TurnKind::Worksheet && template_id.is_none() {
                plan_warmup(db, session.id).await?
            } else {
                Vec::new()
            },
            prep_session_id: Some(session.id),
            known_examples: session.options.0.real_examples.clone(),
            ..CreateOverrides::default()
        }
    };
    let request = teacher_request(db, input).await?;
    let settings = session.options.0.settings_patch(kind.output(), !assessment);
    let req = CreateWorksheet {
        class_id: session.class_id,
        material_id: Some(material_id),
        paragraph_ids: Some(session.options.0.paragraph_ids.clone()),
        template_id,
        // An assessment keeps its own answer formats.
        settings,
        request: Some(request),
        ..CreateWorksheet::default()
    };
    let worksheet_id = WorksheetService::new(db)
        .create(teacher_id, req, overrides)
        .await?;
    store::set_worksheet(db, input.turn.id, worksheet_id).await?;
    let run = WorksheetService::new(&state.db)
        .prepare_generation(teacher_id, &input.track, worksheet_id)
        .await?;
    ws_ai::start_generation(state, run).await
}
