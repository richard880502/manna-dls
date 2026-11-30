//! `ai_interactions`: one row per model call (spec §5.2), written the same way by every feature.
//!
//! A call's row is inserted `pending` before the request goes out, gets its token usage and the
//! guard's transport retries when the provider answers, and is closed with its status, output
//! and latency. The history trigger (migration 0064) lets a written row change only `status`,
//! `output`, `citations`, `check_results`, `model_version`, `error_detail`, `latency_ms` and
//! `usage`, so everything else (the links included) is set by [`insert_interaction`].

use std::time::Instant;

use serde_json::Value;
use sqlx::PgPool;

use super::chat::Usage;

pub struct InteractionMeta {
    pub teacher_id: i64,
    pub module: &'static str,
    pub unit_id: Option<i64>,
    pub lesson_id: Option<i64>,
    pub scaffold_id: Option<i64>,
    pub prompt_version_id: Option<i64>,
    pub links: Links,
}

/// What a model call was made for, so that the 製作歷程 of a worksheet can list every call that
/// made or changed it (#131). Each id is set when the caller has it; a call that belongs to no
/// worksheet (課例 SOP, OCR, memory) keeps them empty.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Links {
    /// The worksheet the call generates, changes or answers about.
    pub worksheet_id: Option<i64>,
    /// The 備課 turn (a conversation step) the call answers.
    pub prep_turn_id: Option<i64>,
    /// The worksheet generation run (`worksheet_jobs`) the call is a step of.
    pub worksheet_job_id: Option<i64>,
    /// The 改這一區 proposal the call writes.
    pub proposal_id: Option<i64>,
}

impl Links {
    pub fn worksheet(worksheet_id: i64) -> Self {
        Self {
            worksheet_id: Some(worksheet_id),
            ..Self::default()
        }
    }
}

/// Opens a call's row (`pending`) with everything known before it is sent.
pub async fn insert_interaction(
    db: &PgPool,
    meta: &InteractionMeta,
    provider: &str,
    model: &str,
    snapshot: &Value,
    attempt: i32,
    retry_of: Option<i64>,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO ai_interactions
           (teacher_id, module, unit_id, lesson_id, scaffold_id, prompt_version_id,
            input_snapshot, provider, model, attempt, retry_of, status,
            worksheet_id, prep_turn_id, worksheet_job_id, proposal_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'pending', $12, $13, $14, $15)
         RETURNING id",
    )
    .bind(meta.teacher_id)
    .bind(meta.module)
    .bind(meta.unit_id)
    .bind(meta.lesson_id)
    .bind(meta.scaffold_id)
    .bind(meta.prompt_version_id)
    .bind(snapshot)
    .bind(provider)
    .bind(model)
    .bind(attempt)
    .bind(retry_of)
    .bind(meta.links.worksheet_id)
    .bind(meta.links.prep_turn_id)
    .bind(meta.links.worksheet_job_id)
    .bind(meta.links.proposal_id)
    .fetch_one(db)
    .await
}

/// How a call ended, written by [`finish_interaction`].
pub struct Finish<'a> {
    pub status: &'a str,
    pub output: Option<Value>,
    pub citations: Vec<String>,
    pub check_results: Option<Value>,
    pub model_version: Option<String>,
    pub error_detail: Option<String>,
    pub latency_ms: i32,
}

pub async fn finish_interaction(db: &PgPool, id: i64, f: Finish<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE ai_interactions
            SET status = $2, output = $3, citations = $4, check_results = $5,
                model_version = $6, error_detail = $7, latency_ms = $8
          WHERE id = $1",
    )
    .bind(id)
    .bind(f.status)
    .bind(f.output)
    .bind(f.citations)
    .bind(f.check_results)
    .bind(f.model_version)
    .bind(f.error_detail)
    .bind(f.latency_ms)
    .execute(db)
    .await?;
    Ok(())
}

/// Writes a call's token usage (nothing when the provider reported none).
pub(crate) async fn record_usage(db: &PgPool, id: i64, usage: Option<Usage>) -> sqlx::Result<()> {
    record_usage_counted(db, id, usage, 0).await
}

/// [`record_usage`] for a call whose repeats were counted separately (a failed call has no
/// token usage, but its retries are still worth keeping).
pub(crate) async fn record_usage_counted(
    db: &PgPool,
    id: i64,
    usage: Option<Usage>,
    retries: u32,
) -> sqlx::Result<()> {
    let usage = match (usage, retries) {
        (None, 0) => None,
        (None, n) => Some(Usage {
            transport_retries: u64::from(n),
            ..Default::default()
        }),
        (Some(mut u), n) => {
            u.transport_retries = u.transport_retries.max(u64::from(n));
            Some(u)
        }
    };
    if let Some(usage) = usage {
        sqlx::query("UPDATE ai_interactions SET usage = $2 WHERE id = $1")
            .bind(id)
            .bind(usage.to_json())
            .execute(db)
            .await?;
    }
    Ok(())
}

/// Milliseconds since `start`, as `ai_interactions.latency_ms` stores them (capped at
/// `i32::MAX`).
pub fn elapsed_ms(start: Instant) -> i32 {
    i32::try_from(start.elapsed().as_millis()).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn elapsed_ms_counts_and_caps() {
        let now = Instant::now();
        assert!(elapsed_ms(now) < 1_000);
        if let Some(long_ago) = now.checked_sub(Duration::from_millis(u64::from(u32::MAX))) {
            assert_eq!(elapsed_ms(long_ago), i32::MAX);
        }
    }
}
