//! Feature adapters for the AI job queue.

use crate::error::{AppError, AppResult};
use crate::queue::handlers::{
    Handler, KIND_BLOCK_REGENERATE, KIND_BLOCK_REVISE, KIND_DRAFT_REVIEW_CHECK, KIND_PREP_TURN,
    KIND_SIOP_CHECK, KIND_SOP_STEP, KIND_TEMPLATE_EXTRACT, KIND_WORKSHEET_RUN,
};
use crate::queue::Job;
use crate::AppState;

/// Every job kind: adding one takes a row here and a `KIND_` constant.
pub(crate) static HANDLERS: [Handler; 8] = [
    Handler {
        kind: KIND_PREP_TURN,
        // A turn writes its result once, at its end (a chat turn's tool edits are one version).
        replayable: true,
        run: |s, j| Box::pin(prep_turn(s, j)),
        on_cancel: None,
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
        on_cancel: Some(|s, _, id, m| {
            Box::pin(async move {
                crate::prep::store::fail_turns_waiting_on(&s.db, id, m).await;
                Ok(())
            })
        }),
        fail: |s, j, id, m| Box::pin(close_run_failed(s, j, id, m)),
    },
    Handler {
        kind: KIND_BLOCK_REGENERATE,
        // Starts over from the block's first step; the new block is written once, at the end.
        replayable: true,
        run: |s, j| Box::pin(block_regenerate(s, j)),
        on_cancel: None,
        fail: |s, j, id, m| Box::pin(close_run_failed(s, j, id, m)),
    },
    Handler {
        kind: KIND_BLOCK_REVISE,
        // The result is a proposal row that only an adoption writes into the worksheet.
        replayable: true,
        run: |s, j| Box::pin(block_revise(s, j)),
        on_cancel: None,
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
        on_cancel: None,
        fail: |s, _, id, m| Box::pin(crate::sop::ai::close_failed(&s.db, id, m)),
    },
    Handler {
        kind: KIND_TEMPLATE_EXTRACT,
        // Reads the sample again and writes a new template version once, at its end.
        replayable: true,
        run: |s, j| Box::pin(template_extract(s, j)),
        on_cancel: None,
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
        on_cancel: None,
        fail: |s, _, id, m| Box::pin(crate::prep::selfcheck::close_failed(&s.db, id, m)),
    },
    Handler {
        kind: KIND_DRAFT_REVIEW_CHECK,
        replayable: true,
        run: |s, j| Box::pin(draft_review_check(s, j)),
        on_cancel: None,
        fail: |s, _, id, m| {
            Box::pin(async move {
                crate::prep::draft_review::store::close_failed(&s.db, id, m)
                    .await
                    .map(|_| ())
            })
        },
    },
];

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
    .await?;

    // The worksheet is made, so an error here must not fail the job.
    if let Err(e) = crate::prep::store::refresh_waiting_on(&state, worksheet_id).await {
        tracing::warn!(
            worksheet_id,
            error = %e,
            "could not close the turn of a finished worksheet"
        );
    }

    Ok(())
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
    crate::prep::draft_review::check::run(&state, check_id).await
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
