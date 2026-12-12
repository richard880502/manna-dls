//! What each job kind runs, and how the rows a job was for are closed when it cannot finish.
//!
//! A handler takes only ids from `params` and reads everything else from the database.

use futures_util::future::BoxFuture;

use super::Job;
use crate::error::AppResult;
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

pub type Run = fn(AppState, Job) -> BoxFuture<'static, AppResult<()>>;
/// Closes the rows of a job that cannot finish; `ref_id` is the job's.
pub type Fail = for<'a> fn(&'a AppState, &'a Job, i64, &'a str) -> BoxFuture<'a, sqlx::Result<()>>;

pub struct Handler {
    pub kind: &'static str,
    /// Whether a job lost with its server may simply run again from the start.
    pub replayable: bool,
    pub run: Run,
    pub fail: Fail,
    pub on_cancel: Option<Fail>,
}

/// Closes the rows a job was for when the job cannot finish (lost with its server, an error
/// the handler did not settle, an unknown kind): the page then shows the failure and offers
/// 再試一次 instead of waiting.
pub async fn fail_feature(state: &AppState, job: &Job, message: &str) {
    let (Some(handler), Some(ref_id)) = (state.queue.handler(&job.kind), job.ref_id) else {
        return;
    };
    if let Err(e) = (handler.fail)(state, job, ref_id, message).await {
        tracing::error!(job_id = job.id, error = %e, "could not close the rows of an AI job");
    }
}

/// Closes what a cancelled (still queued) job was for.
pub async fn cancelled(state: &AppState, job: &Job) {
    fail_feature(state, job, MSG_CANCELLED).await;
    if let (Some(on_cancel), Some(id)) = (
        state.queue.handler(&job.kind).and_then(|h| h.on_cancel),
        job.ref_id,
    ) {
        let _ = on_cancel(state, job, id, MSG_CANCELLED).await;
    }
}

pub const MSG_CANCELLED: &str = "已取消排隊。";
