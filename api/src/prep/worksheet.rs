//! Creating a worksheet from a prep turn (做學習單／設計評量).

use serde_json::Value;

use super::activity::teacher_request;
use super::run::{TurnInput, MSG_MATERIAL_GONE};
use super::store::{self};
use super::{
    output_of, warmup_ideas, ActivityPlan, KIND_ACTIVITY, KIND_ASSESSMENT, KIND_TIERED,
    KIND_WORKSHEET,
};
use crate::application::worksheets::{CreateOverrides, CreateWorksheet, WorksheetService};
use crate::error::{AppError, AppResult};
use crate::text::clip_chars;
use crate::worksheet::ai::{self as ws_ai};
use crate::worksheet::assemble::project;
use crate::worksheet::store::{self as ws_store};
use crate::worksheet::{
    Audience, Level, Settings, FMT_BLANK, FMT_CHOICE, FMT_MATCHING, FMT_SHORT, FMT_TRUE_FALSE,
    GEN_OBJECTIVES,
};
use crate::AppState;

/// The settings of an assessment: comprehension, vocabulary and grammar, closed formats plus
/// short answers, objectives shown, no warm-up, the standard version.
pub fn assessment_settings() -> Settings {
    Settings {
        material_types: Vec::new(),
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
    let kind = input.turn.kind.as_str();
    let assessment = kind == KIND_ASSESSMENT;
    // The template the turn recorded when it started (the session's then).
    let template_id = if kind == KIND_WORKSHEET {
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
        }
    } else {
        CreateOverrides {
            warmup: if kind == KIND_WORKSHEET && template_id.is_none() {
                plan_warmup(db, session.id).await?
            } else {
                Vec::new()
            },
            prep_session_id: Some(session.id),
            ..CreateOverrides::default()
        }
    };
    let mut request = teacher_request(db, input).await?;
    let mut settings = session
        .options
        .0
        .settings_patch(output_of(kind), !assessment);
    if let (KIND_TIERED, Some(source_id)) = (kind, input.worksheet_id) {
        let source = ws_store::owned(db, source_id, teacher_id).await?;
        let current = ws_store::latest(db, source_id).await?;
        let sheet = project(
            &source.title,
            &current.content,
            Level::Standard,
            Audience::Student,
        );
        let questions: Vec<_> = sheet
            .blocks
            .iter()
            .flat_map(|block| block.items.iter().map(|item| item.prompt.trim()))
            .filter(|prompt| !prompt.is_empty())
            .collect();
        if questions.is_empty() {
            return Err(AppError::Conflict(
                "來源學習單的一般版沒有題目。".to_string(),
            ));
        }
        let guidance = format!(
            "以這份已完成的一般版為基礎，延續學習重點與作答任務，為基礎版與進階版調整支持。以下是一般版的題目：\n{}",
            questions.join("\n")
        );
        request = clip_chars(
            &format!("{}\n{}", clip_chars(&request, 500), guidance),
            super::MAX_REQUEST_CHARS - 1,
        );
        let settings = settings.get_or_insert_with(Default::default);
        if source.settings.content_objective.is_some() {
            settings.content_objective = Some(source.settings.content_objective);
        }
        if source.settings.language_objective.is_some() {
            settings.language_objective = Some(source.settings.language_objective);
        }
    }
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
