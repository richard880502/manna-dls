//! 請 Manna 配合新課文調整 (docs/COMMUNITY.md): after a worksheet is composed with `mode: adapt`,
//! Manna revises its blocks one at a time through the existing 「改這一區」 proposals
//! (`origin = 'compose_adapt'`) and applies each finished proposal itself, through the same
//! function the teacher's 「採用」 uses (so every block becomes a new version she can take back
//! from the 版本紀錄 or with 復原). A block whose proposal failed keeps its content.
//!
//! Compose (Part C) calls [`begin`] in its transaction and [`advance`] after commit. `advance`
//! is safe to call at any time and any number of times: it does nothing unless an adaptation is
//! running and no block is being revised, and two calls at once cannot start two blocks (the
//! database allows one running proposal per worksheet). It is called after compose, after every
//! proposal of the adaptation ends ([`after_revise`]) and from the page's poll as a safety net.

use serde::Serialize;
use serde_json::json;
use sqlx::{PgPool, Postgres, Transaction};

use super::adopt;
use super::revise::{self as block_revise, ReviseRequest};
use super::RunInput;
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::worksheet::revise as rv;
use crate::worksheet::store;
use crate::AppState;

/// Said (409) to the teacher's own edits while Manna is adapting the worksheet.
pub const MSG_ADAPTING: &str = "Manna 正在配合新課文調整這份學習單，完成或停止後再試。";

/// What Manna is asked for every block. It is the server's text (the teacher typed nothing), so
/// it is never offered back as a habit to remember and the page does not show it.
pub const ADAPT_INSTRUCTION: &str = "這份學習單的區塊原本是為別篇課文寫的，現在這份學習單用的教材已經換成新的課文（見「教材」）。\
請把這一區整區改成根據新課文：保留原本的題型、題數、作答方式與鷹架的種類（程序鷹架、句型框架、字詞表等），\
但題目、選項、答案、鷹架的內容與字詞都改成新課文裡真的有的內容；舊課文獨有的人名、事件與細節都不要留下。\
這一區的標題與作答指示如果提到舊課文的內容，也一併改成新課文；原本就適用於任何課文的部分可以不改。";

/// Records that the worksheet's `pending` compose blocks are to be adapted.
pub async fn begin(
    tx: &mut Transaction<'_, Postgres>,
    worksheet_id: i64,
    teacher_id: i64,
    track: &str,
    total: i32,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO worksheet_compose_adaptations (worksheet_id, teacher_id, track, total)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(worksheet_id)
    .bind(teacher_id)
    .bind(track)
    .bind(total)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Starts the next block's proposal if none is running. Never fails (errors are logged) and may
/// be called any number of times.
pub async fn advance(state: &AppState, worksheet_id: i64) {
    if let Err(e) = step(state, worksheet_id).await {
        tracing::error!(worksheet_id, error = %e, "could not advance the compose adaptation");
    }
}

/// Whether an adaptation is still running for the worksheet (a stopped one counts until the
/// block that was already being revised has landed).
pub async fn is_adapting(db: &PgPool, worksheet_id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM worksheet_compose_adaptations
                         WHERE worksheet_id = $1 AND finished_at IS NULL)",
    )
    .bind(worksheet_id)
    .fetch_one(db)
    .await
}

/// The 409 for the teacher's own 「改這一區」, 重新產生, 換教材 and 改段落 while Manna adapts.
pub async fn ensure_not_adapting(db: &PgPool, worksheet_id: i64) -> AppResult<()> {
    if is_adapting(db, worksheet_id).await? {
        return Err(AppError::Conflict(MSG_ADAPTING.to_string()));
    }
    Ok(())
}

/// Called when a proposal has ended (proposed or failed): for one of the adaptation's own, the
/// next step applies it and starts the next block. Any other proposal is none of its business.
pub async fn after_revise(state: &AppState, proposal_id: i64) {
    let row: sqlx::Result<Option<(i64, String)>> =
        sqlx::query_as("SELECT worksheet_id, origin FROM worksheet_block_proposals WHERE id = $1")
            .bind(proposal_id)
            .fetch_optional(&state.db)
            .await;
    let (worksheet_id, origin) = match row {
        Ok(Some(row)) => row,
        Ok(None) => return,
        Err(e) => {
            tracing::error!(proposal_id, error = %e, "could not read the proposal that ended");
            return;
        }
    };
    if origin != rv::ORIGIN_COMPOSE_ADAPT {
        return;
    }
    advance(state, worksheet_id).await;
}

/// Applies a finished proposal of the adaptation. A block that changed meanwhile (stale) or a
/// failed write leaves the block as it was; the proposal is then closed, so that the block counts
/// among the ones that did not succeed instead of keeping the adaptation open. Called by the step
/// (under the worksheet's lock) for the proposals the adaptation recorded, whether the proposal's
/// own end or the page's poll got there first (a server restarted in between).
async fn apply(state: &AppState, teacher_id: i64, worksheet_id: i64, proposal_id: i64) {
    let result: AppResult<()> = async {
        adopt::accept(state, teacher_id, worksheet_id, proposal_id, true).await?;
        crate::worksheet::ai::jobs(state, worksheet_id).await?;
        crate::worksheet::images::states(state, worksheet_id).await?;
        Ok::<(), AppError>(())
    }
    .await;
    let Err(e) = result else {
        return;
    };
    let status: sqlx::Result<Option<String>> =
        sqlx::query_scalar("SELECT status FROM worksheet_block_proposals WHERE id = $1")
            .bind(proposal_id)
            .fetch_optional(&state.db)
            .await;
    if matches!(status, Ok(Some(s)) if s == rv::STATUS_PROPOSED) {
        tracing::warn!(proposal_id, error = %e, "could not apply an adapted block");
        // Closed by the server: no decision of hers is recorded.
        if let Err(e) = rv::reject(&state.db, worksheet_id, proposal_id, teacher_id, false).await {
            tracing::error!(proposal_id, error = %e, "could not close an adapted block");
        }
    }
}

/// One step at a time per worksheet, and never beside 停止調整: from choosing the next block to
/// recording its proposal, nothing else may start a block or end the adaptation. Without it, a
/// step that had picked a block could start it after 停止 had already ended the adaptation (the
/// block would then be rewritten after she was told it had stopped), or two steps could start
/// the same block twice. The lock is held by a transaction of its own, released at its end.
async fn lock(db: &PgPool, worksheet_id: i64) -> sqlx::Result<Transaction<'static, Postgres>> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('worksheet_compose_adaptations'), $1::int)")
        .bind(worksheet_id as i32)
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

async fn step(state: &AppState, worksheet_id: i64) -> AppResult<()> {
    if !is_adapting(&state.db, worksheet_id).await? {
        return Ok(());
    }
    let held = lock(&state.db, worksheet_id).await?;
    let result = locked_step(state, worksheet_id).await;
    held.commit().await?;
    result
}

async fn locked_step(state: &AppState, worksheet_id: i64) -> AppResult<()> {
    let db = &state.db;
    let open: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT teacher_id, track, status FROM worksheet_compose_adaptations
          WHERE worksheet_id = $1 AND finished_at IS NULL",
    )
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?;
    let Some((teacher_id, track, status)) = open else {
        return Ok(());
    };
    block_revise::expire_stale(state, worksheet_id).await?;
    // Only a proposal the adaptation recorded for one of its blocks is applied by the server;
    // any other stays a suggestion for her to take or leave.
    let waiting: Vec<i64> = sqlx::query_scalar(
        "SELECT p.id FROM worksheet_block_proposals p
           JOIN worksheet_compose_blocks cb
             ON cb.worksheet_id = p.worksheet_id AND cb.adapt_proposal_id = p.id
          WHERE p.worksheet_id = $1 AND p.status = 'proposed' ORDER BY p.id",
    )
    .bind(worksheet_id)
    .fetch_all(db)
    .await?;
    for id in waiting {
        apply(state, teacher_id, worksheet_id, id).await;
    }
    if rv::any_running(db, worksheet_id).await?
        || crate::worksheet::ai::is_running(state, worksheet_id).await?
    {
        return Ok(());
    }
    if status != "running" {
        // Stopped, and the block that was running has landed.
        return finish(state, worksheet_id).await;
    }
    loop {
        let next: Option<String> = sqlx::query_scalar(
            "SELECT block_id FROM worksheet_compose_blocks
              WHERE worksheet_id = $1 AND adapt = 'pending' ORDER BY position LIMIT 1",
        )
        .bind(worksheet_id)
        .fetch_optional(db)
        .await?;
        let Some(block_id) = next else {
            return finish(state, worksheet_id).await;
        };
        let latest = store::latest(db, worksheet_id).await?;
        if latest.content.block(&block_id).is_none() {
            mark(db, worksheet_id, &block_id, "skipped", None).await?;
            continue;
        }
        // Its proposal exists already (the page polled while it was being started).
        let existing: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM worksheet_block_proposals
              WHERE worksheet_id = $1 AND block_id = $2 AND origin = $3
              ORDER BY id DESC LIMIT 1",
        )
        .bind(worksheet_id)
        .bind(&block_id)
        .bind(rv::ORIGIN_COMPOSE_ADAPT)
        .fetch_optional(db)
        .await?;
        if let Some(id) = existing {
            mark(db, worksheet_id, &block_id, "started", Some(id)).await?;
            continue;
        }
        let input = RunInput::load(db, teacher_id, &track, worksheet_id).await?;
        let started = block_revise::start(
            state,
            input,
            &block_id,
            ReviseRequest {
                instruction: ADAPT_INSTRUCTION.to_string(),
                comment_ids: Vec::new(),
                whole_block: true,
                image_ids: Vec::new(),
                origin: rv::ORIGIN_COMPOSE_ADAPT,
            },
        )
        .await;
        match started {
            Ok(proposal) => {
                mark(db, worksheet_id, &block_id, "started", Some(proposal.id)).await?;
                return Ok(());
            }
            // Another block is running, or the queue is full: the block waits its turn.
            Err(AppError::Conflict(_)) => return Ok(()),
            Err(AppError::NotFound(_) | AppError::BadRequest(_)) => {
                mark(db, worksheet_id, &block_id, "skipped", None).await?;
            }
            Err(e) => return Err(e),
        }
    }
}

async fn mark(
    db: &PgPool,
    worksheet_id: i64,
    block_id: &str,
    adapt: &str,
    proposal_id: Option<i64>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_compose_blocks SET adapt = $3, adapt_proposal_id = $4
          WHERE worksheet_id = $1 AND block_id = $2 AND adapt = 'pending'",
    )
    .bind(worksheet_id)
    .bind(block_id)
    .bind(adapt)
    .bind(proposal_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Ends the adaptation (once, whoever gets here first) and records how it went: numbers only.
/// The check that nothing is left to do is part of the same statement: another call may have
/// started the last block between this one's look and now.
async fn finish(state: &AppState, worksheet_id: i64) -> AppResult<()> {
    let db = &state.db;
    let mut tx = db.begin().await?;
    let ended: Option<(String, i64, i32)> = sqlx::query_as(
        "UPDATE worksheet_compose_adaptations
            SET status = CASE WHEN status = 'cancelled' THEN 'cancelled' ELSE 'done' END,
                finished_at = now()
          WHERE worksheet_id = $1 AND finished_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM worksheet_compose_blocks
                             WHERE worksheet_id = $1 AND adapt = 'pending')
            AND NOT EXISTS (SELECT 1 FROM worksheet_block_proposals
                             WHERE worksheet_id = $1 AND status = 'running')
            AND NOT EXISTS (SELECT 1 FROM worksheet_compose_blocks cb
                              JOIN worksheet_block_proposals p ON p.id = cb.adapt_proposal_id
                             WHERE cb.worksheet_id = $1 AND p.status = 'proposed')
          RETURNING status, teacher_id, total",
    )
    .bind(worksheet_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((status, teacher_id, total)) = ended else {
        return Ok(());
    };
    let counts = counts(db, worksheet_id).await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "community_compose_adapt_finished",
        json!({
            "worksheet_id": worksheet_id, "total": total,
            "proposed": counts.adjusted + counts.unapplied, "applied": counts.adjusted,
            "failed": counts.failed.len() as i64, "skipped": counts.skipped,
            "cancelled": status == "cancelled",
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

struct Counts {
    pending: i64,
    skipped: i64,
    /// Blocks whose proposal was applied.
    adjusted: i64,
    /// Finished proposals that were not applied (the apply itself failed): the teacher can still
    /// adopt them by hand.
    unapplied: i64,
    running_block_id: Option<String>,
    /// Blocks that did not succeed, in order (a failed or stale proposal, or one not applied).
    failed: Vec<String>,
}

async fn counts(db: &PgPool, worksheet_id: i64) -> sqlx::Result<Counts> {
    let rows: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT cb.block_id, cb.adapt, p.status
           FROM worksheet_compose_blocks cb
           LEFT JOIN worksheet_block_proposals p ON p.id = cb.adapt_proposal_id
          WHERE cb.worksheet_id = $1 AND cb.adapt IS NOT NULL
          ORDER BY cb.position",
    )
    .bind(worksheet_id)
    .fetch_all(db)
    .await?;
    let mut c = Counts {
        pending: 0,
        skipped: 0,
        adjusted: 0,
        unapplied: 0,
        running_block_id: None,
        failed: Vec::new(),
    };
    for (block_id, adapt, status) in rows {
        match (adapt.as_deref(), status.as_deref()) {
            (Some("pending"), _) => c.pending += 1,
            (Some("skipped"), _) => c.skipped += 1,
            (_, Some(rv::STATUS_ACCEPTED)) => c.adjusted += 1,
            (_, Some(rv::STATUS_RUNNING)) => c.running_block_id = Some(block_id),
            (_, Some(rv::STATUS_PROPOSED)) => {
                c.unapplied += 1;
                c.failed.push(block_id);
            }
            _ => c.failed.push(block_id),
        }
    }
    Ok(c)
}

/// `GET /api/worksheets/{id}/compose-adaptation`.
#[derive(Debug, Serialize)]
pub struct AdaptationState {
    /// `running` | `done` | `cancelled` (`cancelled` while `running_block_id` is set: the block
    /// that was already being revised still lands).
    pub status: String,
    /// The adaptation is over (a stopped one when its last block has landed): stop polling.
    pub finished: bool,
    pub total: i32,
    pub pending: i64,
    pub running_block_id: Option<String>,
    /// Blocks adapted and already written into the worksheet.
    pub adjusted: i64,
    /// Blocks that did not succeed; they keep their content.
    pub failed: i64,
    pub failed_block_ids: Vec<String>,
    /// Blocks not adapted: taken out of the worksheet meanwhile, or stopped before their turn.
    pub skipped: i64,
}

pub async fn state(db: &PgPool, worksheet_id: i64) -> sqlx::Result<Option<AdaptationState>> {
    let row: Option<(String, i32, bool)> = sqlx::query_as(
        "SELECT status, total, finished_at IS NOT NULL FROM worksheet_compose_adaptations WHERE worksheet_id = $1",
    )
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?;
    let Some((status, total, finished)) = row else {
        return Ok(None);
    };
    let c = counts(db, worksheet_id).await?;
    Ok(Some(AdaptationState {
        status,
        finished,
        total,
        pending: c.pending,
        running_block_id: c.running_block_id,
        adjusted: c.adjusted,
        failed: c.failed.len() as i64,
        failed_block_ids: c.failed,
        skipped: c.skipped,
    }))
}

/// 停止調整: the blocks that have not started are left as they are; the one being revised
/// finishes (and is applied) as usual. Nothing running or already ended: nothing changes.
pub async fn cancel(state: &AppState, worksheet_id: i64) -> AppResult<()> {
    // Waits for a step that is starting a block: that block then runs to its end and lands.
    let mut tx = lock(&state.db, worksheet_id).await?;
    let stopped = sqlx::query(
        "UPDATE worksheet_compose_adaptations SET status = 'cancelled'
          WHERE worksheet_id = $1 AND status = 'running' AND finished_at IS NULL",
    )
    .bind(worksheet_id)
    .execute(&mut *tx)
    .await?;
    if stopped.rows_affected() > 0 {
        sqlx::query(
            "UPDATE worksheet_compose_blocks SET adapt = 'skipped'
              WHERE worksheet_id = $1 AND adapt = 'pending'",
        )
        .bind(worksheet_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    advance(state, worksheet_id).await;
    Ok(())
}
