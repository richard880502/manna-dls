use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json as DbJson;

use crate::audit::{events, log_usage};
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::materials::exam_files::{self, MaterialExam};
use crate::prep::draft_review;
use crate::prep::draft_review::check::DraftBlock;
use crate::prep::draft_review::service::{self, Create, DecisionRequest, Save, VersionRequest};
use crate::prep::draft_review::store::{
    self, Check, CheckSummary, Converted, Decision, ReviewSummary, VersionSummary,
};
use crate::prep::selfcheck::{self, Rating};
use crate::queue::handlers::{KIND_DRAFT_REVIEW_CHECK, REF_DRAFT_REVIEW_CHECK};
use crate::AppState;

pub(super) async fn list(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Vec<ReviewSummary>>> {
    Ok(Json(
        store::review_summaries(&state.db, teacher.id()).await?,
    ))
}

#[derive(Serialize)]
pub(super) struct Created {
    id: i64,
}

pub(super) async fn create(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<Create>,
) -> AppResult<(StatusCode, Json<Created>)> {
    let id = service::create(&state, teacher.id(), req).await?;
    Ok((StatusCode::CREATED, Json(Created { id })))
}

/// A block as the page sees it; `from` is bookkeeping for carried checks.
#[derive(Serialize)]
struct ShownBlock {
    text: String,
    page: Option<i32>,
}

#[derive(Serialize)]
pub(super) struct Detail {
    id: i64,
    title: String,
    unit_id: Option<i64>,
    source_material_id: Option<i64>,
    passage_title: String,
    /// Set while the passage is from a platform exam paper.
    material_exam: Option<MaterialExam>,
    version_no: i32,
    versions: Vec<VersionSummary>,
    blocks: Vec<ShownBlock>,
    checks: Vec<CheckSummary>,
    check: Option<Check>,
    decisions: Vec<Decision>,
    worksheet_id: Option<i64>,
    latest_conversion: Option<Converted>,
    items: &'static [selfcheck::SiopItem],
    /// How an uploaded PDF was read, when the teacher should know
    /// (`prep::draft_review::ocr::notice`); only on version 1, the one cut from the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    notice: Option<&'static str>,
}

#[derive(Deserialize)]
pub(super) struct Selection {
    version_no: Option<i32>,
    check_id: Option<i64>,
}

pub(super) async fn get(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(selection): ApiQuery<Selection>,
) -> AppResult<Json<Detail>> {
    let db = &state.db;
    let review = store::owned(db, id, teacher.id(), false).await?;
    store::expire_stale(db, id, 4.0 * selfcheck::stale_after(&state)).await?;
    let versions = store::version_summaries(db, id).await?;
    let version_no = selection
        .version_no
        .unwrap_or_else(|| versions[0].version_no);
    let blocks = store::version_blocks(db, id, version_no).await?;
    let checks = store::check_summaries(db, id).await?;
    let selected = checks
        .iter()
        .find(|c| c.version_no == version_no && selection.check_id.is_none_or(|id| c.id == id));
    if selection.check_id.is_some() && selected.is_none() {
        return Err(AppError::not_found("找不到這次檢核。"));
    }
    // An edit makes a new version with no check of its own. Until it is checked again, show the
    // newest finished check of an earlier version, so the teacher can keep working through it.
    let carried = selected.is_none() && selection.check_id.is_none();
    let source = selected.or_else(|| {
        carried
            .then(|| {
                checks
                    .iter()
                    .find(|c| c.status == "done" && c.version_no < version_no)
            })
            .flatten()
    });
    let (check, decisions) = if let Some(source) = source {
        let mut check = store::check_detail(db, source.id).await?;
        if check.version_no != version_no {
            let chain = store::version_chain(db, id, check.version_no, version_no).await?;
            let chain: Vec<Vec<DraftBlock>> = chain.into_iter().map(|b| b.0).collect();
            check.items = DbJson(draft_review::carry::carry(check.items.0, &chain));
        }
        let decisions = store::latest_decisions(db, source.id).await?;
        (Some(check), decisions)
    } else {
        (None, Vec::new())
    };
    let converted = store::find_conversion(db, id, Some(version_no)).await?;
    let latest_conversion = store::find_conversion(db, id, None).await?;
    let passage = review.passage.0;
    let material_exam =
        exam_files::of_material(db, passage.source.material_id, passage.source.section).await?;
    Ok(Json(Detail {
        id: review.id,
        title: review.title,
        unit_id: review.unit_id,
        source_material_id: review.source_material_id,
        passage_title: passage.title,
        material_exam,
        version_no,
        versions,
        blocks: blocks
            .into_iter()
            .map(|b| ShownBlock {
                text: b.text,
                page: b.page,
            })
            .collect(),
        checks,
        check,
        decisions,
        worksheet_id: converted.map(|value| value.worksheet_id),
        latest_conversion,
        items: &selfcheck::ITEMS,
        // How the file was read concerns version 1, the one cut from it, not her later edits.
        notice: review
            .read_note
            .as_deref()
            .filter(|_| version_no == 1)
            .and_then(draft_review::ocr::notice),
    }))
}

pub(super) async fn save(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<Save>,
) -> AppResult<Json<VersionSummary>> {
    Ok(Json(service::save(&state.db, teacher.id(), id, req).await?))
}

pub(super) async fn start_check(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<VersionRequest>,
) -> AppResult<(StatusCode, Json<Created>)> {
    let db = &state.db;
    store::owned(db, id, teacher.id(), false).await?;
    store::expire_stale(db, id, 4.0 * selfcheck::stale_after(&state)).await?;
    let mut tx = db.begin().await?;
    let review = store::owned(&mut *tx, id, teacher.id(), true).await?;
    store::assert_latest(&mut *tx, id, req.version_no).await?;
    let running = store::running_check(&mut *tx, id).await?;
    if running.is_some() {
        return Err(AppError::Conflict(
            "初稿檢核正在進行，完成後可以再檢核。".into(),
        ));
    }
    let core = draft_review::check::core_context(&mut *tx, teacher.id(), review.unit_id).await?;
    let check_id = store::insert_check(&mut *tx, id, req.version_no, &core).await?;
    let rerun = store::has_other_checks(&mut *tx, id, check_id).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        events::DRAFT_REVIEW_CHECK_STARTED,
        json!({
            "review_id": id, "version_no": req.version_no, "check_id": check_id, "rerun": rerun,
            "core_used": !core.is_empty(),
        }),
    )
    .await?;
    if state.config.ai_queue_enabled {
        crate::queue::enqueue_tx(
            &mut tx,
            crate::queue::NewJob {
                kind: KIND_DRAFT_REVIEW_CHECK,
                teacher_id: teacher.id(),
                priority: 1,
                params: json!({ "check_id": check_id }),
                ai_settings: Some(state.ai.active().settings()),
                ref_kind: REF_DRAFT_REVIEW_CHECK,
                ref_id: check_id,
            },
            state.config.ai_max_queued_per_teacher,
        )
        .await?;
    }
    tx.commit().await?;
    if state.config.ai_queue_enabled {
        state.queue.wake();
    } else {
        draft_review::check::spawn(&state, check_id);
    }
    Ok((StatusCode::ACCEPTED, Json(Created { id: check_id })))
}

pub(super) async fn decide(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, check_id, item_id)): ApiPath<(i64, i64, String)>,
    ApiJson(req): ApiJson<DecisionRequest>,
) -> AppResult<Json<Decision>> {
    let decision = service::decide(&state.db, teacher.id(), id, check_id, item_id, req).await?;
    Ok(Json(decision))
}

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum HelpMode {
    Direction,
    Manna,
}

#[derive(Deserialize)]
pub(super) struct RevisionHelpRequest {
    version_no: i32,
    mode: HelpMode,
}

#[derive(Serialize)]
pub(super) struct RevisionHelp {
    direction: Option<&'static str>,
}

pub(super) async fn revision_help(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, check_id, item_id)): ApiPath<(i64, i64, String)>,
    ApiJson(req): ApiJson<RevisionHelpRequest>,
) -> AppResult<Json<RevisionHelp>> {
    let mut tx = state.db.begin().await?;
    store::owned(&mut *tx, id, teacher.id(), true).await?;
    store::assert_latest(&mut *tx, id, req.version_no).await?;
    // Use the same check the latest version shows: its own newest check, or the carried result.
    let check = store::help_check(&mut *tx, id, req.version_no).await?;
    let Some((_, _, items)) = check.filter(|(id, status, _)| *id == check_id && status == "done")
    else {
        return Err(AppError::bad_request("檢核結果已更新，請重新載入初稿。"));
    };
    let item = items
        .iter()
        .find(|item| item.id == item_id && item.rating != Rating::Met)
        .ok_or_else(|| AppError::bad_request("只有部分符合或未見的項目可以查看修改協助。"))?;
    let choice = store::latest_choice(&mut *tx, check_id, &item_id).await?;
    if choice.as_deref() != Some("revise") {
        return Err(AppError::bad_request("請先選擇「我會修改」。"));
    }
    let conversion = store::find_conversion(&mut *tx, id, Some(req.version_no)).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        "draft_review_revision_help",
        json!({
            "review_id": id, "version_no": req.version_no, "check_id": check_id,
            "item_id": item_id, "mode": req.mode,
            "worksheet_id": conversion.map(|value| value.worksheet_id),
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(RevisionHelp {
        direction: matches!(req.mode, HelpMode::Direction)
            .then(|| draft_review::check::revision_direction(item)),
    }))
}

pub(super) async fn convert(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<VersionRequest>,
) -> AppResult<Json<Converted>> {
    Ok(Json(
        service::convert(&state.db, teacher.id(), id, req).await?,
    ))
}
