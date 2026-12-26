//! 學習單：逐區修改與註記 (docs/API.md「學習單：逐區修改與註記」): notes on a worksheet, a block
//! revised by Manna as a proposal, and 採用／放棄. Every worksheet belongs to one teacher; another
//! teacher's worksheet, note or proposal is a 404.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::worksheet_state::{state_of, WorksheetState};
use crate::application::worksheets::WorksheetService;
use crate::application::worksheets::{choices, polish};
use crate::audit::log_usage;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiPath, AppError, AppResult};
use crate::queue::handlers::REF_WORKSHEET_PROPOSAL;
use crate::validation::max_chars_400;
use crate::worksheet::ai::adopt;
use crate::worksheet::ai::revise::{self as block_revise, ReviseRequest};
use crate::worksheet::comments::{
    self, AnchorInput, Comment, Patch, MAX_NOTE_CHARS, STATUS_DISMISSED, STATUS_OPEN,
};
use crate::worksheet::images::actions::PictureOutcome;
use crate::worksheet::revise::{self as rv, Proposal};
use crate::worksheet::store;
use crate::AppState;

#[derive(Deserialize)]
pub(super) struct PolishText {
    target: polish::Target,
    original: String,
}

pub(super) async fn polish_text(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<PolishText>,
) -> AppResult<Json<polish::Preview>> {
    Ok(Json(
        polish::preview(&state, teacher.id(), id, req.target, req.original).await?,
    ))
}

pub(super) async fn decide_polish(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, proposal_id)): ApiPath<(i64, i64)>,
    ApiJson(req): ApiJson<polish::Decision>,
) -> AppResult<Json<polish::Saved>> {
    Ok(Json(
        polish::decide(&state, teacher.id(), id, proposal_id, req).await?,
    ))
}

// ---------------------------------------------------------------- 註記

pub async fn list_comments(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Vec<Comment>>> {
    let db = &state.db;
    store::owned(db, id, teacher.id()).await?;
    let content = store::latest(db, id).await?.content;
    Ok(Json(comments::list(db, id, teacher.id(), &content).await?))
}

#[derive(Debug, Deserialize)]
pub struct CreateComment {
    #[serde(flatten)]
    pub anchor: AnchorInput,
    #[serde(default)]
    pub note: String,
    /// 「提供給 AI」; on by default for a note on a worksheet.
    pub share_with_ai: Option<bool>,
}

fn check_note(note: &str) -> AppResult<()> {
    max_chars_400("註記", note, MAX_NOTE_CHARS)?;
    Ok(())
}

pub async fn create_comment(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<CreateComment>,
) -> AppResult<Json<Comment>> {
    let db = &state.db;
    store::owned(db, id, teacher.id()).await?;
    let note = req.note.trim();
    check_note(note)?;
    let content = store::latest(db, id).await?.content;
    let anchor = comments::make_anchor(&req.anchor, &content)?;
    let created = comments::create(
        db,
        id,
        teacher.id(),
        &anchor,
        note,
        req.share_with_ai.unwrap_or(true),
        &content,
    )
    .await?;
    log_usage(
        db,
        teacher.id(),
        "worksheet_comment_created",
        json!({
            "worksheet_id": id, "comment_id": created.id, "field": created.field,
            "selection": anchor.range.is_some(), "share_with_ai": created.share_with_ai,
        }),
    )
    .await?;
    Ok(Json(created))
}

#[derive(Debug, Deserialize)]
pub struct UpdateComment {
    pub note: Option<String>,
    pub share_with_ai: Option<bool>,
    /// `open`（待處理）or `dismissed`（略過）.
    pub status: Option<String>,
}

pub async fn update_comment(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, comment_id)): ApiPath<(i64, i64)>,
    ApiJson(req): ApiJson<UpdateComment>,
) -> AppResult<Json<Comment>> {
    let db = &state.db;
    store::owned(db, id, teacher.id()).await?;
    comments::owned(db, id, comment_id, teacher.id()).await?;
    let note = req.note.as_deref().map(str::trim);
    if let Some(n) = note {
        check_note(n)?;
    }
    if let Some(s) = req.status.as_deref() {
        if s != STATUS_OPEN && s != STATUS_DISMISSED {
            return Err(AppError::bad_request("status 需為 open 或 dismissed。"));
        }
    }
    let content = store::latest(db, id).await?.content;
    let updated = comments::update(
        db,
        comment_id,
        Patch {
            note,
            share_with_ai: req.share_with_ai,
            status: req.status.as_deref(),
        },
        &content,
    )
    .await?;
    log_usage(
        db,
        teacher.id(),
        "worksheet_comment_updated",
        json!({
            "worksheet_id": id, "comment_id": comment_id, "note_changed": note.is_some(),
            "share_with_ai": req.share_with_ai, "status": req.status,
        }),
    )
    .await?;
    Ok(Json(updated))
}

pub async fn delete_comment(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, comment_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<Value>> {
    let db = &state.db;
    store::owned(db, id, teacher.id()).await?;
    comments::owned(db, id, comment_id, teacher.id()).await?;
    comments::delete(db, comment_id).await?;
    log_usage(
        db,
        teacher.id(),
        "worksheet_comment_deleted",
        json!({ "worksheet_id": id, "comment_id": comment_id }),
    )
    .await?;
    Ok(Json(json!({ "deleted": true })))
}

// ---------------------------------------------------------------- 逐區修改

#[derive(Debug, Default, Deserialize)]
pub struct ReviseBlock {
    /// What to change, in the teacher's words (≤2000).
    #[serde(default)]
    pub instruction: String,
    /// The notes to revise by (open, 「提供給 AI」, in this block).
    #[serde(default)]
    pub comment_ids: Vec<i64>,
    /// 「可以動到這一區的其他題」
    #[serde(default)]
    pub whole_block: bool,
    /// Pictures uploaded to the worksheet's prep session, to send with the request (≤ 2).
    #[serde(default)]
    pub image_ids: Vec<i64>,
}

pub async fn revise_block(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
    ApiJson(req): ApiJson<ReviseBlock>,
) -> AppResult<(StatusCode, Json<Proposal>)> {
    let input = WorksheetService::new(&state.db)
        .prepare_generation(teacher.id(), teacher.track(), id)
        .await?;
    // Only what the teacher typed as the instruction (not her notes or the worksheet) may be
    // offered back as a habit to remember.
    let typed = req.instruction.clone();
    let proposal = block_revise::start(
        &state,
        input,
        &block_id,
        ReviseRequest {
            instruction: req.instruction,
            comment_ids: req.comment_ids,
            whole_block: req.whole_block,
            image_ids: req.image_ids,
            origin: rv::ORIGIN_TEACHER,
        },
    )
    .await?;
    // 「再改一次」 of a block Manna adapted sends the server's own instruction again: not hers.
    if typed != crate::worksheet::ai::adapt::ADAPT_INSTRUCTION {
        crate::memory::detect::spawn(
            &state,
            teacher.id(),
            crate::memory::Source::BlockRevise {
                worksheet_id: id,
                proposal_id: proposal.id,
            },
            &typed,
        )
        .await;
    }
    let mut proposal = proposal;
    with_queue(&state, &mut proposal).await?;
    Ok((StatusCode::ACCEPTED, Json(proposal)))
}

/// Where a revision that waits in the AI queue stands.
async fn with_queue(state: &AppState, proposal: &mut Proposal) -> AppResult<()> {
    if proposal.status == rv::STATUS_RUNNING {
        proposal.queue =
            crate::queue::info_for_ref(state, REF_WORKSHEET_PROPOSAL, proposal.id).await?;
    }
    Ok(())
}

pub async fn list_proposals(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Vec<Proposal>>> {
    let db = &state.db;
    store::owned(db, id, teacher.id()).await?;
    crate::worksheet::ai::revise::expire_stale(&state, id).await?;
    let mut proposals = rv::open(db, id).await?;
    for p in &mut proposals {
        with_queue(&state, p).await?;
    }
    Ok(Json(proposals))
}

pub async fn get_proposal(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, proposal_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<Proposal>> {
    let db = &state.db;
    store::owned(db, id, teacher.id()).await?;
    crate::worksheet::ai::revise::expire_stale(&state, id).await?;
    let mut proposal = rv::get(db, id, proposal_id).await?;
    with_queue(&state, &mut proposal).await?;
    Ok(Json(proposal))
}

/// 採用: the proposal and the worksheet as it is now.
#[derive(Debug, Serialize)]
pub struct Decided {
    pub proposal: Proposal,
    /// What happened to the proposal's picture actions (`[]` without any): queued pictures
    /// appear in `worksheet.images` as they are drawn.
    pub pictures: Vec<PictureOutcome>,
    pub worksheet: WorksheetState,
}

pub async fn accept_proposal(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, proposal_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<Decided>> {
    let adopt::Adopted { proposal, pictures } =
        adopt::accept(&state, teacher.id(), id, proposal_id, false).await?;
    Ok(Json(Decided {
        proposal,
        pictures,
        worksheet: state_of(&state, id).await?,
    }))
}

pub async fn reject_proposal(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, proposal_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<Proposal>> {
    let db = &state.db;
    store::owned(db, id, teacher.id()).await?;
    let proposal = rv::reject(db, id, proposal_id, teacher.id(), true).await?;
    log_usage(
        db,
        teacher.id(),
        "worksheet_block_revise_rejected",
        json!({
            "worksheet_id": id, "block_id": proposal.block_id, "proposal_id": proposal.id,
            "round": proposal.round, "status": proposal.status, "origin": proposal.origin,
        }),
    )
    .await?;
    Ok(Json(proposal))
}

pub(super) async fn suggest_choices(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<choices::Request>,
) -> AppResult<Json<choices::Suggestion>> {
    Ok(Json(choices::preview(&state, teacher.id(), id, req).await?))
}
