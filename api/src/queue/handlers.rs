//! What each job kind runs, and how the rows a job was for are closed when it cannot finish.
//!
//! A handler takes only ids from `params` and reads everything else from the database.

use futures_util::future::BoxFuture;

use super::Job;
use crate::error::{AppError, AppResult};
use crate::AppState;

pub const KIND_PREP_TURN: &str = "prep_turn";
pub const KIND_WORKSHEET_RUN: &str = "worksheet_run";
pub const KIND_BLOCK_REGENERATE: &str = "block_regenerate";
pub const KIND_BLOCK_REVISE: &str = "block_revise";
pub const KIND_SOP_STEP: &str = "sop_step";
pub const KIND_TEMPLATE_EXTRACT: &str = "template_extract";
pub const KIND_SIOP_CHECK: &str = "siop_check";
pub const KIND_DRAFT_REVIEW_CHECK: &str = "draft_review_check";

// What `ai_jobs.ref_kind` says a job was for: the row `ref_id` points at.
pub const REF_PREP_TURN: &str = "prep_turn";
pub const REF_WORKSHEET: &str = "worksheet";
pub const REF_WORKSHEET_PROPOSAL: &str = "worksheet_proposal";
pub const REF_WORKSHEET_TEMPLATE: &str = "worksheet_template";
pub const REF_SOP_JOB: &str = "sop_job";
pub const REF_SIOP_CHECK: &str = "siop_check";
pub const REF_DRAFT_REVIEW_CHECK: &str = "draft_review_check";

type Run = fn(AppState, Job) -> BoxFuture<'static, AppResult<()>>;
/// Closes the rows of a job that cannot finish; `ref_id` is the job's.
type Fail = for<'a> fn(&'a AppState, &'a Job, i64, &'a str) -> BoxFuture<'a, sqlx::Result<()>>;

pub struct Handler {
    pub kind: &'static str,
    /// Whether a job lost with its server may simply run again from the start.
    pub replayable: bool,
    pub run: Run,
    pub fail: Fail,
}

/// Every job kind: adding one takes a row here and a `KIND_` constant.
static HANDLERS: [Handler; 8] = [
    Handler {
        kind: KIND_PREP_TURN,
        // A turn writes its result once, at its end (a chat turn's tool edits are one version).
        replayable: true,
        run: |s, j| Box::pin(prep_turn(s, j)),
        fail: |s, _, id, m| {
            Box::pin(async move {
                crate::prep::store::finish(&s.db, id, Err(m.into()))
                    .await
                    .map(|_| ())
            })
        },
    },
    Handler {
        kind: KIND_WORKSHEET_RUN,
        // The run starts over from its first step (see `worksheet::ai::run_queued`).
        replayable: true,
        run: |s, j| Box::pin(worksheet_run(s, j)),
        fail: |s, j, id, m| Box::pin(close_run_failed(s, j, id, m)),
    },
    Handler {
        kind: KIND_BLOCK_REGENERATE,
        // Starts over from the block's first step; the new block is written once, at the end.
        replayable: true,
        run: |s, j| Box::pin(block_regenerate(s, j)),
        fail: |s, j, id, m| Box::pin(close_run_failed(s, j, id, m)),
    },
    Handler {
        kind: KIND_BLOCK_REVISE,
        // The result is a proposal row that only an adoption writes into the worksheet.
        replayable: true,
        run: |s, j| Box::pin(block_revise(s, j)),
        fail: |s, _, id, m| {
            Box::pin(async move {
                crate::worksheet::revise::finish(&s.db, id, Err(m.to_string()), None).await?;
                // A lost 配合新課文調整 block must not stall the blocks after it.
                crate::worksheet::ai::adapt::after_revise(s, id).await;
                Ok(())
            })
        },
    },
    Handler {
        kind: KIND_SOP_STEP,
        // One stage's result is written once, at its end, into the job's own row.
        replayable: true,
        run: |s, j| Box::pin(sop_step(s, j)),
        fail: |s, _, id, m| Box::pin(crate::sop::ai::close_failed(&s.db, id, m)),
    },
    Handler {
        kind: KIND_TEMPLATE_EXTRACT,
        // Reads the sample again and writes a new template version once, at its end.
        replayable: true,
        run: |s, j| Box::pin(template_extract(s, j)),
        fail: |s, j, id, m| {
            Box::pin(async move {
                let Some(run) = j.params["run"].as_i64() else {
                    return Ok(());
                };
                let run = i32::try_from(run).unwrap_or(0);
                crate::worksheet::template::extract::close_failed(s, id, j.teacher_id, run, m)
                    .await
                    .map_err(|e| sqlx::Error::Protocol(e.to_string()))
            })
        },
    },
    Handler {
        kind: KIND_SIOP_CHECK,
        // A check reads the finished output and writes its judgements once.
        replayable: true,
        run: |s, j| Box::pin(siop_check(s, j)),
        fail: |s, _, id, m| Box::pin(crate::prep::selfcheck::close_failed(&s.db, id, m)),
    },
    Handler {
        kind: KIND_DRAFT_REVIEW_CHECK,
        replayable: true,
        run: |s, j| Box::pin(draft_review_check(s, j)),
        fail: |s, _, id, m| {
            Box::pin(async move {
                crate::prep::draft_check::close_failed(&s.db, id, m)
                    .await
                    .map(|_| ())
            })
        },
    },
];

pub fn handler(kind: &str) -> Option<&'static Handler> {
    HANDLERS.iter().find(|h| h.kind == kind)
}

pub fn replayable_kinds() -> Vec<&'static str> {
    HANDLERS
        .iter()
        .filter(|h| h.replayable)
        .map(|h| h.kind)
        .collect()
}

fn id_param(job: &Job, key: &str) -> AppResult<i64> {
    job.params[key]
        .as_i64()
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("job {} has no {key}", job.id)))
}

fn text_param(job: &Job, key: &str) -> String {
    job.params[key].as_str().unwrap_or_default().to_string()
}

async fn prep_turn(state: AppState, job: Job) -> AppResult<()> {
    let turn_id = id_param(&job, "turn_id")?;
    crate::prep::run::run_queued(
        &state,
        crate::prep::run::Queued {
            turn_id,
            track: text_param(&job, "track"),
            worksheet_id: job.params["worksheet_id"].as_i64(),
            worksheet_error: job.params["worksheet_error"].as_str().map(str::to_string),
        },
    )
    .await
}

async fn worksheet_run(state: AppState, job: Job) -> AppResult<()> {
    let worksheet_id = id_param(&job, "worksheet_id")?;
    let run_no = i32::try_from(id_param(&job, "run_no")?).unwrap_or(0);
    crate::worksheet::ai::run_queued(
        &state,
        worksheet_id,
        run_no,
        &text_param(&job, "track"),
        job.attempts > 1,
    )
    .await
}

async fn block_regenerate(state: AppState, job: Job) -> AppResult<()> {
    let worksheet_id = id_param(&job, "worksheet_id")?;
    let run_no = i32::try_from(id_param(&job, "run_no")?).unwrap_or(0);
    crate::worksheet::ai::run_block_queued(
        &state,
        worksheet_id,
        run_no,
        &text_param(&job, "track"),
        job.attempts > 1,
    )
    .await
}

async fn block_revise(state: AppState, job: Job) -> AppResult<()> {
    let proposal_id = id_param(&job, "proposal_id")?;
    crate::worksheet::ai::revise::run_queued(
        &state,
        job.teacher_id,
        proposal_id,
        &text_param(&job, "track"),
    )
    .await
}

async fn sop_step(state: AppState, job: Job) -> AppResult<()> {
    let sop_job_id = id_param(&job, "sop_job_id")?;
    crate::sop::ai::run_queued(
        &state,
        sop_job_id,
        job.teacher_id,
        job.params["class_id"].as_i64(),
        &text_param(&job, "track"),
    )
    .await
}

async fn template_extract(state: AppState, job: Job) -> AppResult<()> {
    let template_id = id_param(&job, "template_id")?;
    let run = i32::try_from(id_param(&job, "run")?).unwrap_or(0);
    crate::worksheet::template::extract::run_queued(&state, template_id, run).await
}

async fn siop_check(state: AppState, job: Job) -> AppResult<()> {
    let check_id = id_param(&job, "check_id")?;
    crate::prep::selfcheck::run_queued(&state, check_id).await
}

async fn draft_review_check(state: AppState, job: Job) -> AppResult<()> {
    let check_id = id_param(&job, "check_id")?;
    crate::prep::draft_check::run(&state, check_id).await
}

async fn close_run_failed(
    state: &AppState,
    job: &Job,
    worksheet_id: i64,
    message: &str,
) -> sqlx::Result<()> {
    let run_no = job.params["run_no"]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok());
    match run_no {
        Some(run_no) => {
            crate::worksheet::ai::close_run_failed(&state.db, worksheet_id, run_no, message).await
        }
        None => Ok(()),
    }
}

/// Closes the rows a job was for when the job cannot finish (lost with its server, an error
/// the handler did not settle, an unknown kind): the page then shows the failure and offers
/// 再試一次 instead of waiting.
pub async fn fail_feature(state: &AppState, job: &Job, message: &str) {
    let (Some(handler), Some(ref_id)) = (handler(&job.kind), job.ref_id) else {
        return;
    };
    if let Err(e) = (handler.fail)(state, job, ref_id, message).await {
        tracing::error!(job_id = job.id, error = %e, "could not close the rows of an AI job");
    }
}

/// Closes what a cancelled (still queued) job was for.
pub async fn cancelled(state: &AppState, job: &Job) {
    fail_feature(state, job, MSG_CANCELLED).await;
    // A prep turn that was waiting for this worksheet's generation ends with it.
    if job.kind == KIND_WORKSHEET_RUN {
        if let Some(worksheet_id) = job.ref_id {
            let turns: Vec<i64> = sqlx::query_scalar(
                "SELECT id FROM prep_turns WHERE worksheet_id = $1 AND status = 'running'",
            )
            .bind(worksheet_id)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();
            for turn_id in turns {
                let _ =
                    crate::prep::store::finish(&state.db, turn_id, Err(MSG_CANCELLED.into())).await;
            }
        }
    }
}

pub const MSG_CANCELLED: &str = "已取消排隊。";
