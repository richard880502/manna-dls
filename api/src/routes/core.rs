//! CoRe (spec §4.1): focuses × Q1–Q8, drafts with per-cell revision history, completion, and the
//! three-level "需要協助" AI assist.

use std::collections::BTreeMap;

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::ai::pipeline::AiResult;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::teaching_context::owned_unit;
use crate::unit_core::assist::{self, AssistRequest, CoreAssistOutput};
use crate::unit_core::examples;
use crate::unit_core::questions::{self as core_questions, CoreQuestion, CORE_QUESTIONS};
use crate::unit_core::revision;
use crate::unit_core::rules::{validate_draft, DraftFocus, DraftRequest};
use crate::unit_core::store::{self, CoreVersionOut};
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
    Ok(Json(
        assist::assist(&state, teacher.id(), teacher.track(), req).await?,
    ))
}
