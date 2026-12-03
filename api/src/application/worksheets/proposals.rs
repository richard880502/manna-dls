//! 採用 a block proposal: shared by the teacher's button and by the adaptation that applies its
//! own results (`worksheet::ai::adapt`), so both write the same version, history step, pictures
//! and events.

use serde::Serialize;
use serde_json::json;

use super::query::{state_of, WorksheetState};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::worksheet::images;
use crate::worksheet::images::actions::{self, PictureOutcome};
use crate::worksheet::revise::{self as rv, Accepted, Proposal, MSG_CHANGED_MEANWHILE};
use crate::worksheet::store;
use crate::AppState;

/// 採用: the proposal and the worksheet as it is now.
#[derive(Debug, Serialize)]
pub struct Decided {
    pub proposal: Proposal,
    /// What happened to the proposal's picture actions (`[]` without any): queued pictures
    /// appear in `worksheet.images` as they are drawn.
    pub pictures: Vec<PictureOutcome>,
    pub worksheet: WorksheetState,
}

/// Adopts the proposal as `teacher_id`. `auto` is true when the server adopts it by itself (a
/// 配合新課文調整 result); the event says so and carries the proposal's `origin`, never any text.
pub async fn accept(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    proposal_id: i64,
    auto: bool,
) -> AppResult<Decided> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher_id).await?;
    if crate::worksheet::ai::is_running(state, id).await? {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再採用。".to_string(),
        ));
    }
    let before = images::undo::snapshot(db, id).await?;
    let (proposal, added, saved, done, attempt, round_ids) =
        match rv::accept(db, id, proposal_id, teacher_id, auto).await? {
            Accepted::Done {
                proposal,
                added,
                content,
                changed,
                history_id,
                version_no,
                attempt,
                round_ids,
            } => (
                *proposal,
                added,
                *content,
                (changed, history_id, version_no),
                attempt,
                round_ids,
            ),
            Accepted::Stale(_) => {
                return Err(AppError::Conflict(MSG_CHANGED_MEANWHILE.to_string()))
            }
        };
    // 採用 is the teacher's yes to the pictures too: queue the new ones, redraw, remove.
    let pictures = actions::run(state, &ws, &proposal.picture_actions, &added, &saved).await;
    // What the pictures did is kept with the step, so 復原 can give them back.
    let after = images::undo::snapshot(db, id).await?;
    let added_slots: std::collections::HashSet<String> =
        added.iter().filter_map(|(_, r)| r.clone().ok()).collect();
    let undo = images::undo::diff(&proposal.block_id, &before, &after, &added_slots);
    let proposal_version = rv::record_picture_step(
        db,
        &proposal,
        &rv::PicturesDone {
            changed: done.0,
            history_id: done.1,
            version_no: done.2,
            undo,
            after,
        },
    )
    .await?;
    let mut proposal = proposal;
    proposal.accepted_version_no = Some(proposal_version);
    if !pictures.is_empty() {
        actions::log_applied(
            state,
            teacher_id,
            id,
            "block_revise",
            json!({ "proposal_id": proposal.id, "block_id": proposal.block_id }),
            &pictures,
        )
        .await;
    }
    log_usage(
        db,
        teacher_id,
        "worksheet_block_revise_accepted",
        json!({
            "worksheet_id": id, "block_id": proposal.block_id, "proposal_id": proposal.id,
            "round": proposal.round, "version_no": proposal.accepted_version_no,
            "attempt_no": attempt.0, "attempts": attempt.1, "attempt_proposal_ids": round_ids,
            "origin": proposal.origin, "auto": auto,
        }),
    )
    .await?;
    Ok(Decided {
        proposal,
        pictures,
        worksheet: state_of(state, id).await?,
    })
}
