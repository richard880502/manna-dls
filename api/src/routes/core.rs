//! CoRe (spec §4.1): focuses × Q1–Q8, drafts with per-cell revision history, completion, and the
//! three-level "需要協助" AI assist.

use std::collections::{BTreeMap, HashMap};

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::ai::pipeline::{self, AiResult, ContextList, InteractionMeta};
use crate::ai::LlmRequest;
use crate::audit::scaffold_id;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::preferences::{self, preference_summary, snapshot as pref_snapshot, Hardest};
use crate::prompts;
use crate::teaching_context::{owned_unit, resolved_profile, track_label};
use crate::text::or_blank;
use crate::unit_core::assist::{
    check_core_assist, core_assist_schema, CoreAssistOutput, CORE_ASSIST_SCHEMA_NAME,
};
use crate::unit_core::examples;
use crate::unit_core::questions::{self as core_questions, CoreQuestion, CORE_QUESTIONS};
use crate::unit_core::revision;
use crate::unit_core::rules::{validate_draft, DraftFocus, DraftRequest};
use crate::unit_core::store::{self, CoreResponseOut, CoreVersionOut};
use crate::AppState;

pub async fn questions() -> Json<&'static [CoreQuestion]> {
    Json(&CORE_QUESTIONS)
}

// ---------------------------------------------------------------- read model

pub async fn get_core(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
) -> AppResult<Json<CoreVersionOut>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    let v = store::ensure_pre(&state.db, unit_id).await?;
    Ok(Json(store::load_version(&state.db, v).await?))
}

// ---------------------------------------------------------------- draft

pub async fn save_draft(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
    ApiJson(req): ApiJson<DraftRequest>,
) -> AppResult<Json<CoreVersionOut>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    validate_draft(&req)?;
    let version = store::ensure_pre(&state.db, unit_id).await?;

    let mut tx = state.db.begin().await?;
    store::write_draft(&mut tx, version.id, &req).await?;
    tx.commit().await?;

    let v = store::ensure_pre(&state.db, unit_id).await?;
    Ok(Json(store::load_version(&state.db, v).await?))
}

pub async fn complete(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
) -> AppResult<Json<CoreVersionOut>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    let v = store::ensure_pre(&state.db, unit_id).await?;
    // Blanks are allowed (spec §4.1, §6.4). The first completion time is kept.
    store::mark_completed(&state.db, v.id).await?;
    let v = store::ensure_pre(&state.db, unit_id).await?;
    Ok(Json(store::load_version(&state.db, v).await?))
}

// ---------------------------------------------------------------- post-teaching revision

#[derive(Debug, Serialize)]
pub struct RevisionVersionOut {
    #[serde(flatten)]
    pub core: CoreVersionOut,
    pub headline: String,
    pub headline_skipped: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct LinkOut {
    pub focus_id: i64,
    pub question_id: String,
    pub record_event_id: i64,
}

/// The revision screen: the newest post version, the pre-unit answer of each cell, the unit's ⚠️
/// bookmarks and the ones the teacher ticked. `status`: none (not started), draft, completed.
#[derive(Debug, Serialize)]
pub struct RevisionOut {
    pub status: &'static str,
    pub version: Option<RevisionVersionOut>,
    pub before: BTreeMap<i64, BTreeMap<String, String>>,
    pub bookmarks: Vec<revision::Bookmark>,
    pub links: Vec<LinkOut>,
}

async fn revision_out(db: &PgPool, teacher_id: i64, unit_id: i64) -> AppResult<RevisionOut> {
    let bookmarks = revision::bookmarks(db, teacher_id, unit_id).await?;
    let Some(post) = revision::latest_post(db, unit_id).await? else {
        return Ok(RevisionOut {
            status: "none",
            version: None,
            before: BTreeMap::new(),
            bookmarks,
            links: Vec::new(),
        });
    };
    let row = store::version_row(db, post.id).await?;
    let mut conn = db.acquire().await?;
    let cells = revision::cells(&mut conn, post.id).await?;
    Ok(RevisionOut {
        status: if post.completed_at.is_some() {
            "completed"
        } else {
            "draft"
        },
        version: Some(RevisionVersionOut {
            core: store::load_version(db, row).await?,
            headline: post.headline,
            headline_skipped: post.headline_skipped,
        }),
        before: revision::before_map(&cells),
        bookmarks,
        links: revision::active_link_keys(db, post.id)
            .await?
            .into_iter()
            .map(|(focus_id, question_id, record_event_id)| LinkOut {
                focus_id,
                question_id,
                record_event_id,
            })
            .collect(),
    })
}

pub async fn get_revision(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
) -> AppResult<Json<RevisionOut>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    Ok(Json(revision_out(&state.db, teacher.id(), unit_id).await?))
}

pub async fn start_revision(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
) -> AppResult<Json<RevisionOut>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    revision::start(&state.db, teacher.id(), unit_id).await?;
    Ok(Json(revision_out(&state.db, teacher.id(), unit_id).await?))
}

#[derive(Debug, Deserialize)]
pub struct RevisionDraftRequest {
    pub focuses: Vec<DraftFocus>,
    /// The complete set of ticked bookmarks; ones left out are un-ticked.
    #[serde(default)]
    pub links: Vec<revision::LinkIn>,
}

pub async fn save_revision_draft(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
    ApiJson(req): ApiJson<RevisionDraftRequest>,
) -> AppResult<Json<RevisionOut>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    let draft = DraftRequest {
        focuses: req.focuses,
    };
    validate_draft(&draft)?;
    // One transaction: lock the unit, find the open revision, then write the draft and the ticks.
    let mut tx = state.db.begin().await?;
    store::lock_unit(&mut tx, unit_id).await?;
    let Some(post) = revision::open_post(&mut *tx, unit_id).await? else {
        return Err(AppError::Conflict("這個單元沒有進行中的修訂。".into()));
    };
    store::write_draft(&mut tx, post.id, &draft).await?;
    revision::set_links(&mut tx, teacher.id(), &post, &req.links).await?;
    tx.commit().await?;
    Ok(Json(revision_out(&state.db, teacher.id(), unit_id).await?))
}

#[derive(Debug, Deserialize)]
pub struct RevisionCompleteRequest {
    pub headline: Option<String>,
    /// 略過「這次你多想到了什麼？」; a blank headline is a skip either way.
    pub skipped: Option<bool>,
}

pub async fn complete_revision(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
    ApiJson(req): ApiJson<RevisionCompleteRequest>,
) -> AppResult<Json<RevisionOut>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    revision::complete(
        &state.db,
        teacher.id(),
        unit_id,
        req.headline.as_deref(),
        req.skipped == Some(true),
    )
    .await?;
    Ok(Json(revision_out(&state.db, teacher.id(), unit_id).await?))
}

#[derive(Debug, Serialize)]
pub struct ChangesOut {
    pub version_id: i64,
    pub completed_at: Option<DateTime<Utc>>,
    pub headline: String,
    pub cells: Vec<revision::Cell>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ChangesQuery {
    /// `home`: opened from the home page's 「你多想到了這些」 card (logged as research data).
    pub from: Option<String>,
}

/// Every changed cell of the newest revision, for 「看其他改動」.
pub async fn revision_changes(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<ChangesQuery>,
) -> AppResult<Json<ChangesOut>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    let post = revision::latest_completed_post(&state.db, unit_id)
        .await?
        .ok_or_else(|| AppError::not_found("這個單元還沒有修訂。"))?;
    if query.from.as_deref() == Some("home") {
        crate::audit::log_usage(
            &state.db,
            teacher.id(),
            "home_growth_opened",
            json!({ "unit_id": unit_id, "version_id": post.id }),
        )
        .await?;
    }
    let mut conn = state.db.acquire().await?;
    let cells = revision::cells(&mut conn, post.id)
        .await?
        .into_iter()
        .filter(revision::Cell::changed)
        .collect();
    Ok(Json(ChangesOut {
        version_id: post.id,
        completed_at: post.completed_at,
        headline: post.headline,
        cells,
    }))
}

// ---------------------------------------------------------------- assist

/// Level-2 emphasis when the teacher's P3 includes 學習目標 (docs/API.md Phase 1.1).
pub const GOAL_EMPHASIS: &str = "這位老師表示「學習目標」是備課時最花時間或最困難的部分。這次提出的面向請優先涵蓋三個角度：選這篇課文或教材的理由、語言以外的內容目標（例如主題知識、思考能力、文化內容）、與課綱學習表現及考點的連結。每個角度仍然只說明可以從哪裡想，不替老師寫出目標或答案。";
pub const NO_EMPHASIS: &str = "（這位老師沒有指定要特別強調的面向，依這一題本身提出即可。）";

#[derive(Debug, Deserialize)]
pub struct AssistRequest {
    pub unit_id: i64,
    pub focus_id: i64,
    pub question_id: String,
    pub level: u8,
    /// The class the teacher is working in (Phase 1.4), optional.
    pub class_id: Option<i64>,
}

#[derive(Debug, sqlx::FromRow)]
struct AssistFocus {
    id: i64,
    big_idea: String,
    core_version_id: i64,
}

fn describe_cell(r: Option<&CoreResponseOut>) -> String {
    match r {
        Some(r) if r.status == "filled" => r.answer.clone(),
        Some(r) if r.status == "no_idea" => "（老師選了「目前沒有想法」）".into(),
        _ => "（尚未填寫）".into(),
    }
}

#[derive(Debug, Deserialize)]
pub struct ExampleQuery {
    pub question_id: String,
    pub focus_id: Option<i64>,
}

/// `GET /api/units/{id}/core/example?question_id=Q2&focus_id=…`: the research team's example
/// for this question from another unit (#286), shown with layer 2 of 「需要協助」. Records the
/// exact version shown in `core_example_views`.
pub async fn example(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
    ApiQuery(q): ApiQuery<ExampleQuery>,
) -> AppResult<Json<Value>> {
    let unit = owned_unit(&state.db, unit_id, teacher.id()).await?;
    let question = core_questions::find(&q.question_id)
        .ok_or_else(|| AppError::bad_request("題號不正確。"))?;
    // `owned_unit` already checked the unit exists, and its type may still be NULL.
    let unit_type = store::unit_type(&state.db, unit_id).await?;
    let examples = store::active_examples(&state.db).await?;
    let picked = examples::pick(
        &examples,
        question.id,
        &unit.title,
        unit_type.as_deref(),
        unit_id,
    );
    if let Some(picked) = picked {
        // The focus is recorded only when it belongs to this unit and has not been removed.
        let focus_id = match q.focus_id {
            Some(focus_id) => store::focus_in_unit(&state.db, focus_id, unit_id).await?,
            None => None,
        };
        store::record_example_view(
            &state.db,
            teacher.id(),
            unit_id,
            focus_id,
            question.id,
            unit_type.as_deref(),
            picked.id,
        )
        .await?;
    }
    Ok(Json(json!({
        "example": picked,
        "unit_type": unit_type,
    })))
}

pub async fn assist(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<AssistRequest>,
) -> AppResult<Json<AiResult<CoreAssistOutput>>> {
    let unit = owned_unit(&state.db, req.unit_id, teacher.id()).await?;
    let profile =
        resolved_profile(&state.db, teacher.id(), req.class_id, &unit.class_profile).await?;
    if !(1..=3).contains(&req.level) {
        return Err(AppError::bad_request("協助層級必須是 1、2 或 3。"));
    }
    let question = core_questions::find(&req.question_id)
        .ok_or_else(|| AppError::bad_request("題號不正確。"))?;
    let focus: AssistFocus = sqlx::query_as(
        "SELECT f.id, f.big_idea, f.core_version_id
           FROM core_focuses f JOIN core_versions v ON v.id = f.core_version_id
          WHERE f.id = $1 AND v.unit_id = $2 AND f.deleted_at IS NULL",
    )
    .bind(req.focus_id)
    .bind(unit.id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::not_found("找不到這個重要概念。"))?;

    // Asking for level 2 means the teacher continued after level 1. Layer 3 is not a continue of
    // layer 2: it is the follow-up question 「Manna 有個問題想問你」 asked after the teacher wrote
    // the cell (#286), so it never marks a level-2 log row as continued.
    if req.level == 2 {
        sqlx::query(
            "UPDATE core_assist_logs SET continued = true
              WHERE id = (SELECT id FROM core_assist_logs
                           WHERE core_version_id = $1 AND core_focus_id = $2
                             AND question_id = $3 AND level = $4
                           ORDER BY created_at DESC, id DESC LIMIT 1)",
        )
        .bind(focus.core_version_id)
        .bind(focus.id)
        .bind(question.id)
        .bind(i32::from(req.level - 1))
        .execute(&state.db)
        .await?;
    }

    let log = |interaction_id: Option<i64>| {
        sqlx::query(
            "INSERT INTO core_assist_logs (core_version_id, core_focus_id, question_id, level, ai_interaction_id)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(focus.core_version_id)
        .bind(focus.id)
        .bind(question.id)
        .bind(i32::from(req.level))
        .bind(interaction_id)
        .execute(&state.db)
    };

    let ai = state.ai.active();
    if !ai.enabled() {
        log(None).await?;
        return Ok(Json(AiResult::disabled()));
    }

    let key = prompts::KEY_CORE_ASSIST[usize::from(req.level - 1)];
    let prompt = prompts::latest_required(&state.db, key).await?;

    let mut responses =
        store::responses_by_focus(store::response_rows(&state.db, &[focus.id]).await?)
            .remove(&focus.id)
            .unwrap_or_default();
    let current = responses.remove(question.id);
    let teacher_answer = describe_cell(current.as_ref());
    let others: Vec<String> = CORE_QUESTIONS
        .iter()
        .filter(|q| q.id != question.id)
        .filter_map(|q| {
            let r = responses.get(q.id)?;
            (r.status != "blank")
                .then(|| format!("{} {}：{}", q.id, q.prompt, describe_cell(Some(r))))
        })
        .collect();
    let other_answers = if others.is_empty() {
        "（尚未填寫）".to_string()
    } else {
        others.join("\n")
    };
    let big_idea = if focus.big_idea.trim().is_empty() {
        "（尚未填寫）".to_string()
    } else {
        focus.big_idea.clone()
    };
    let prefs = preferences::latest_answers(&state.db, teacher.id()).await?;
    let goal_emphasis = req.level == 2 && prefs.has_hardest(Hardest::Goal);
    let class_profile = profile.text.clone();

    // Layers 1 and 2 only explain the question and open up ways of thinking, so they get
    // nothing of this unit (#286).
    let helps = req.level <= 2;
    let mut vars: HashMap<&str, String> = HashMap::from([
        ("school_track", track_label(teacher.track()).to_string()),
        ("core_preamble", core_questions::CORE_PREAMBLE.to_string()),
        ("question_id", question.id.to_string()),
        ("question_prompt", question.prompt.to_string()),
        ("question_help", question.help.to_string()),
        ("level", req.level.to_string()),
        ("class_profile", or_blank(&class_profile)),
        ("detail_instruction", prefs.detail_instruction().to_string()),
        (
            "focus_emphasis",
            if goal_emphasis {
                GOAL_EMPHASIS
            } else {
                NO_EMPHASIS
            }
            .to_string(),
        ),
    ]);
    if !helps {
        vars.insert("unit_title", unit.title.clone());
        vars.insert("big_idea", big_idea.clone());
        vars.insert("teacher_answer", teacher_answer.clone());
        vars.insert("other_answers", other_answers.clone());
    }
    let mut required = vec![
        ("class_profile", "班級特性"),
        ("detail_instruction", "回覆長度"),
    ];
    if goal_emphasis {
        required.push(("focus_emphasis", "這次請特別強調"));
    }
    let system = prompts::render(&prompt.system_text, &vars);
    let user = prompts::render_user_with(&prompt, &vars, &required);
    let snapshot = json!({
        "inputs": vars,
        "preferences": pref_snapshot(&prefs),
        "class_context": profile.snapshot(),
        "prompt": { "key": key, "version_no": prompt.version_no, "system": system, "user": user },
        "schema": CORE_ASSIST_SCHEMA_NAME,
    });
    let meta = InteractionMeta {
        teacher_id: teacher.id(),
        module: "core_assist",
        unit_id: Some(unit.id),
        lesson_id: None,
        scaffold_id: scaffold_id(&state.db, "SC-CORE-HELP").await?,
        prompt_version_id: Some(prompt.id),
        links: Default::default(),
    };
    let first_id = pipeline::insert_interaction(
        &state.db,
        &meta,
        ai.provider_name(),
        &ai.model,
        &snapshot,
        1,
        None,
    )
    .await?;
    let llm_req = LlmRequest {
        system,
        user,
        schema_name: CORE_ASSIST_SCHEMA_NAME,
        schema: core_assist_schema(),
        fake_context: json!({
            "task": "core_assist",
            "level": req.level,
            "question_help": question.help,
            "big_idea": focus.big_idea,
            "teacher_answer": current.map(|c| c.answer).unwrap_or_default(),
            "goal_emphasis": goal_emphasis,
        }),
        attempt: 1,
        max_tokens: None,
        temperature: None,
        images: Vec::new(),
    };
    let level = req.level;
    let outcome = pipeline::run(
        &state,
        &ai,
        &meta,
        first_id,
        &snapshot,
        llm_req,
        |raw: &Value| {
            pipeline::parse_and_check::<CoreAssistOutput>(raw, |o| {
                (check_core_assist(o, level), Vec::new())
            })
        },
    )
    .await?;

    log(Some(outcome.interaction_id())).await?;
    if matches!(outcome, pipeline::Outcome::Shown { .. }) {
        sqlx::query("UPDATE core_versions SET saw_ai_assist = true WHERE id = $1")
            .bind(focus.core_version_id)
            .execute(&state.db)
            .await?;
    }
    let mut context = ContextList::default();
    let emphasis: &[&str] = if goal_emphasis {
        &["這次強調：選文理由、內容目標、課綱與考點"]
    } else {
        &[]
    };
    context.add(&profile.context_label(), &class_profile);
    if !helps {
        context
            .add("可以遷移到新情境的重要概念", &focus.big_idea)
            .add(
                &format!("{} 目前寫的內容", question.id),
                &teacher_answer_text(&teacher_answer),
            )
            .add("同一個概念的其他題", &others.join("；"));
    }
    context.add("你的備課偏好", &preference_summary(&prefs, emphasis));
    Ok(Json(
        outcome
            .into_result(|_| Vec::new())
            .with_context(context.into_vec()),
    ))
}

/// The cell text for the context list (placeholders for blank cells are not "injected info").
fn teacher_answer_text(described: &str) -> String {
    if described == "（尚未填寫）" {
        String::new()
    } else {
        described.to_string()
    }
}
