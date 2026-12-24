//! A provider attempt and its research trace, shared by feature-specific generation policies.

use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use sqlx::PgPool;

use super::interactions::{
    self, elapsed_ms, finish_interaction, insert_interaction, Finish, InteractionMeta,
};
use super::{
    ActiveAi, ErrorKind, LlmRequest, LlmResponse, ProviderError, Runaway, RUNAWAY_EXCERPT_KEY,
};
use crate::checks::{self, CheckResult};
use crate::config::AiProviderKind;
use crate::error::AppResult;

// ---------------------------------------------------------------- one model call

pub(crate) struct Attempt {
    pub(crate) id: i64,
    pub(crate) latency_ms: i32,
    pub(crate) response: Result<LlmResponse, ProviderError>,
}

pub(crate) enum Failure {
    Timeout,
    Error(ErrorKind),
    /// Refusal, unreadable output or a runaway to `max_tokens`: worth one changed retry.
    Retryable,
}

/// Inserts the row of one model call and sends it ([`call_recorded`]).
pub(crate) async fn attempt(
    db: &PgPool,
    ai: &ActiveAi,
    meta: &InteractionMeta,
    snapshot: &Value,
    req: &LlmRequest,
    retry_of: Option<i64>,
) -> AppResult<Attempt> {
    let id = insert_interaction(
        db,
        meta,
        ai.provider_name(),
        &ai.model,
        snapshot,
        req.attempt,
        retry_of,
    )
    .await?;
    Ok(call_recorded(db, ai, meta, id, req).await?)
}

/// Sends the call whose row `id` is already inserted and records what every call's trace
/// needs: the exact text for research, the latency, and the token usage with the guard's
/// transport retries (for a failed call too). The caller closes the row from the response
/// ([`finish_output`], [`finish_failure`]). A teacher over the day's limit gets
/// [`ProviderError::DailyLimit`] instead, and nothing is sent ([`super::daily_limit`]).
pub(crate) async fn call_recorded(
    db: &PgPool,
    ai: &ActiveAi,
    meta: &InteractionMeta,
    id: i64,
    req: &LlmRequest,
) -> sqlx::Result<Attempt> {
    if ai.enabled() && super::daily_limit::reached(db, meta.teacher_id, id).await? {
        return Ok(Attempt {
            id,
            latency_ms: 0,
            response: Err(ProviderError::DailyLimit),
        });
    }
    crate::ai::payload::text(db, meta, id, &req.system, &req.user).await?;
    if ai.kind == AiProviderKind::Fake && req.user.contains("FAKE_SLOW") {
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    // A run whose progress a test watches step by step (docs/API.md「產生進度」).
    if ai.kind == AiProviderKind::Fake && req.user.contains("FAKE_PACED") {
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    let start = Instant::now();
    let (response, retries) = ai.complete_counted(req).await;
    let latency_ms = elapsed_ms(start);
    let usage = response.as_ref().ok().and_then(|r| r.usage);
    interactions::record_usage_counted(db, id, usage, retries).await?;
    Ok(Attempt {
        id,
        latency_ms,
        response,
    })
}

/// Records a call that returned JSON.
pub(crate) async fn finish_output(
    db: &PgPool,
    a: &Attempt,
    resp: &LlmResponse,
    status: &str,
    report: Value,
) -> sqlx::Result<()> {
    finish_output_cited(db, a, resp, status, report, Vec::new()).await
}

/// The answer as a `T`. An answer of another shape is recorded as blocked and gives `None`.
pub(crate) async fn read_output<T: DeserializeOwned>(
    db: &PgPool,
    a: &Attempt,
    resp: &LlmResponse,
) -> sqlx::Result<Option<T>> {
    match serde_json::from_value::<T>(resp.json.clone()) {
        Ok(out) => Ok(Some(out)),
        Err(e) => {
            let results = [CheckResult::fail("schema", e.to_string())];
            finish_output(db, a, resp, "blocked", checks::report(&results)).await?;
            Ok(None)
        }
    }
}

/// [`finish_output`] for an output that cites knowledge items (`ai_interactions.citations`).
pub(crate) async fn finish_output_cited(
    db: &PgPool,
    a: &Attempt,
    resp: &LlmResponse,
    status: &str,
    report: Value,
    citations: Vec<String>,
) -> sqlx::Result<()> {
    finish_interaction(
        db,
        a.id,
        Finish {
            status,
            output: Some(resp.json.clone()),
            citations,
            check_results: Some(report),
            model_version: Some(resp.model_version.clone()),
            error_detail: None,
            latency_ms: a.latency_ms,
        },
    )
    .await
}

/// Records a call (row `id`, sent in `latency_ms`) that did not return JSON and says what kind
/// of failure it was.
pub(crate) async fn finish_failure(
    db: &PgPool,
    id: i64,
    latency_ms: i32,
    error: &ProviderError,
) -> sqlx::Result<Failure> {
    // What a runaway wrote is kept (shortened) so it can be looked at later; it is model output,
    // never the material itself, and its excerpt is scrubbed with the evidence when a material
    // is deleted (`materials::store::scrub_evidence`).
    let mut output = None;
    let (status, check, detail, kind) = match error {
        ProviderError::Timeout => (
            "timeout",
            None,
            Some("provider timeout".to_string()),
            Failure::Timeout,
        ),
        ProviderError::Refusal(d) => (
            "blocked",
            Some(CheckResult::fail("refusal", d.clone())),
            None,
            Failure::Retryable,
        ),
        ProviderError::InvalidOutput(d) => (
            "blocked",
            Some(CheckResult::fail("schema", d.clone())),
            None,
            Failure::Retryable,
        ),
        ProviderError::MaxTokens { partial } => {
            let runaway = Runaway::of(partial);
            output = Some(json!({
                "truncated_at_max_tokens": true,
                "runaway": runaway.kind,
                "chars": runaway.chars,
                "longest_whitespace": runaway.longest_whitespace,
                RUNAWAY_EXCERPT_KEY: runaway.excerpt,
            }));
            (
                "blocked",
                Some(CheckResult::fail("max_tokens", runaway.summary())),
                None,
                Failure::Retryable,
            )
        }
        e => (
            "error",
            None,
            Some(e.to_string()),
            Failure::Error(ErrorKind::of(e)),
        ),
    };
    if matches!(kind, Failure::Error(_)) {
        tracing::warn!(interaction_id = id, error = %error, "AI provider error");
    }
    finish_interaction(
        db,
        id,
        Finish {
            status,
            output,
            citations: Vec::new(),
            check_results: check.map(|c| checks::report(&[c])),
            model_version: None,
            error_detail: detail,
            latency_ms,
        },
    )
    .await?;
    Ok(kind)
}

/// Marks the row the shown result is attributed to, with what the code repaired.
pub(crate) async fn set_final(
    db: &PgPool,
    id: i64,
    status: &str,
    report: Value,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE ai_interactions SET status = $2, check_results = $3 WHERE id = $1")
        .bind(id)
        .bind(status)
        .bind(report)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) fn report_with(results: &[CheckResult], repairs: Value) -> Value {
    let mut report = checks::report(results);
    report["repairs"] = repairs;
    report
}
