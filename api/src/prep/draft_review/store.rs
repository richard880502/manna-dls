//! The draft review's own tables: `draft_reviews` and its versions, checks, decisions and
//! conversions. Every write to them is here, and so are the reads the feature makes; the
//! read-only queries elsewhere (research, home, the worksheet page's link back) stay where they
//! are. The order of the steps and their transactions stay with the callers.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::types::Json as DbJson;
use sqlx::{PgExecutor, PgPool};

use super::check::{DraftBlock, Judgement};
use crate::error::{AppError, AppResult};
use crate::queue::handlers::REF_DRAFT_REVIEW_CHECK;
use crate::unit_core::CoreAnswer;
use crate::worksheet::Material;

// ---------------------------------------------------------------- reviews

#[derive(sqlx::FromRow)]
pub(crate) struct Review {
    pub(crate) id: i64,
    pub(crate) unit_id: Option<i64>,
    pub(crate) source_material_id: Option<i64>,
    pub(crate) title: String,
    pub(crate) passage: DbJson<Material>,
    pub(crate) passage_seq: i32,
    pub(crate) read_note: Option<String>,
}

pub(crate) async fn owned(
    db: impl PgExecutor<'_>,
    id: i64,
    teacher_id: i64,
    lock: bool,
) -> AppResult<Review> {
    let query = if lock {
        "SELECT id, unit_id, source_material_id, title, passage, passage_seq, read_note
           FROM draft_reviews WHERE id = $1 AND teacher_id = $2 FOR UPDATE"
    } else {
        "SELECT id, unit_id, source_material_id, title, passage, passage_seq, read_note
           FROM draft_reviews WHERE id = $1 AND teacher_id = $2"
    };
    sqlx::query_as(query)
        .bind(id)
        .bind(teacher_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這份初稿。"))
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct ReviewSummary {
    id: i64,
    title: String,
    created_at: DateTime<Utc>,
    /// The newest worksheet (any version) this review was converted into and that still exists.
    worksheet_id: Option<i64>,
}

/// The teacher's reviews, newest first, each with the newest worksheet it became.
pub(crate) async fn review_summaries(
    db: impl PgExecutor<'_>,
    teacher_id: i64,
) -> sqlx::Result<Vec<ReviewSummary>> {
    sqlx::query_as(
        "SELECT r.id, r.title, r.created_at,
                (SELECT w.id FROM draft_review_conversions c
                   JOIN worksheets w ON w.id = c.worksheet_id
                  WHERE c.review_id = r.id AND w.deleted_at IS NULL
                  ORDER BY c.version_no DESC, c.id DESC LIMIT 1) AS worksheet_id
           FROM draft_reviews r WHERE r.teacher_id = $1 ORDER BY r.id DESC",
    )
    .bind(teacher_id)
    .fetch_all(db)
    .await
}

#[allow(clippy::too_many_arguments)]
/// A new review; its id.
pub(crate) async fn insert_review(
    db: impl PgExecutor<'_>,
    teacher_id: i64,
    unit_id: Option<i64>,
    source_material_id: Option<i64>,
    title: &str,
    passage: &Material,
    passage_seq: i32,
    class_profile: &str,
    read_note: Option<&str>,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO draft_reviews (teacher_id, unit_id, source_material_id, title, passage, passage_seq, class_profile, read_note)
          VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(teacher_id)
    .bind(unit_id)
    .bind(source_material_id)
    .bind(title)
    .bind(DbJson(passage))
    .bind(passage_seq)
    .bind(class_profile)
    .bind(read_note)
    .fetch_one(db)
    .await
}

// ---------------------------------------------------------------- versions

pub(crate) async fn insert_version(
    db: impl PgExecutor<'_>,
    id: i64,
    no: i32,
    blocks: &[DraftBlock],
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO draft_review_versions (review_id, version_no, blocks) VALUES ($1, $2, $3)",
    )
    .bind(id)
    .bind(no)
    .bind(DbJson(blocks))
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct VersionSummary {
    pub(crate) version_no: i32,
    created_at: DateTime<Utc>,
}

/// Every version of a review, newest first.
pub(crate) async fn version_summaries(
    db: impl PgExecutor<'_>,
    id: i64,
) -> sqlx::Result<Vec<VersionSummary>> {
    sqlx::query_as(
        "SELECT version_no, created_at FROM draft_review_versions WHERE review_id = $1 ORDER BY version_no DESC",
    )
    .bind(id)
    .fetch_all(db)
    .await
}

/// One version of a review.
pub(crate) async fn version_summary(
    db: impl PgExecutor<'_>,
    id: i64,
    version_no: i32,
) -> sqlx::Result<VersionSummary> {
    sqlx::query_as(
        "SELECT version_no, created_at FROM draft_review_versions WHERE review_id = $1 AND version_no = $2",
    )
    .bind(id)
    .bind(version_no)
    .fetch_one(db)
    .await
}

pub(crate) async fn version_blocks(
    db: impl PgExecutor<'_>,
    id: i64,
    no: i32,
) -> AppResult<Vec<DraftBlock>> {
    sqlx::query_scalar::<_, DbJson<Vec<DraftBlock>>>(
        "SELECT blocks FROM draft_review_versions WHERE review_id = $1 AND version_no = $2",
    )
    .bind(id)
    .bind(no)
    .fetch_optional(db)
    .await?
    .map(|blocks| blocks.0)
    .ok_or_else(|| AppError::not_found("找不到這個初稿版本。"))
}

/// The blocks of versions `from_no` to `to_no`, oldest first.
pub(crate) async fn version_chain(
    db: impl PgExecutor<'_>,
    id: i64,
    from_no: i32,
    to_no: i32,
) -> sqlx::Result<Vec<DbJson<Vec<DraftBlock>>>> {
    sqlx::query_scalar(
        "SELECT blocks FROM draft_review_versions
          WHERE review_id = $1 AND version_no BETWEEN $2 AND $3 ORDER BY version_no",
    )
    .bind(id)
    .bind(from_no)
    .bind(to_no)
    .fetch_all(db)
    .await
}

pub(crate) async fn assert_latest(
    db: impl PgExecutor<'_>,
    id: i64,
    version_no: i32,
) -> AppResult<()> {
    let latest: i32 = sqlx::query_scalar(
        "SELECT version_no FROM draft_review_versions
          WHERE review_id = $1 ORDER BY version_no DESC LIMIT 1",
    )
    .bind(id)
    .fetch_one(db)
    .await?;
    if latest != version_no {
        return Err(AppError::Conflict(
            "已有較新的初稿版本，請重新開啟初稿後再試。".into(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------- checks

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct CheckSummary {
    pub(crate) id: i64,
    pub(crate) version_no: i32,
    pub(crate) status: String,
    created_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Check {
    id: i64,
    /// The version the check read. A check shown on a later version has its positions moved
    /// onto that version (`draft_review::carry`).
    pub(crate) version_no: i32,
    status: String,
    error: Option<String>,
    core_used: bool,
    pub(crate) items: DbJson<Vec<Judgement>>,
}

/// Every check of a review, newest first.
pub(crate) async fn check_summaries(
    db: impl PgExecutor<'_>,
    id: i64,
) -> sqlx::Result<Vec<CheckSummary>> {
    sqlx::query_as(
        "SELECT id, version_no, status, created_at FROM draft_review_checks
          WHERE review_id = $1 ORDER BY id DESC",
    )
    .bind(id)
    .fetch_all(db)
    .await
}

/// One check with its result.
pub(crate) async fn check_detail(db: impl PgExecutor<'_>, check_id: i64) -> sqlx::Result<Check> {
    sqlx::query_as(
        "SELECT id, version_no, status, error, items, jsonb_array_length(core_context) > 0 AS core_used
           FROM draft_review_checks WHERE id = $1",
    )
    .bind(check_id)
    .fetch_one(db)
    .await
}

/// The review's check that is still running, if any.
pub(crate) async fn running_check(db: impl PgExecutor<'_>, id: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM draft_review_checks WHERE review_id = $1 AND status = 'running'",
    )
    .bind(id)
    .fetch_optional(db)
    .await
}

/// A new running check of a version, with the CoRe it reads; its id.
pub(crate) async fn insert_check(
    db: impl PgExecutor<'_>,
    id: i64,
    version_no: i32,
    core: &[CoreAnswer],
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO draft_review_checks (review_id, version_no, core_context)
          VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(id)
    .bind(version_no)
    .bind(DbJson(core))
    .fetch_one(db)
    .await
}

/// Whether the review has checks other than `check_id`.
pub(crate) async fn has_other_checks(
    db: impl PgExecutor<'_>,
    id: i64,
    check_id: i64,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM draft_review_checks WHERE review_id = $1 AND id <> $2)",
    )
    .bind(id)
    .bind(check_id)
    .fetch_one(db)
    .await
}

/// The result of the review's check `check_id`, when it is done.
pub(crate) async fn done_items(
    db: impl PgExecutor<'_>,
    id: i64,
    check_id: i64,
) -> sqlx::Result<Option<DbJson<Vec<Judgement>>>> {
    sqlx::query_scalar(
        "SELECT items FROM draft_review_checks WHERE review_id = $1 AND id = $2 AND status = 'done'",
    )
    .bind(id)
    .bind(check_id)
    .fetch_optional(db)
    .await
}

/// The check a version shows: its own newest check, or the newest done check of an earlier
/// version.
pub(crate) async fn help_check(
    db: impl PgExecutor<'_>,
    id: i64,
    version_no: i32,
) -> sqlx::Result<Option<(i64, String, DbJson<Vec<Judgement>>)>> {
    sqlx::query_as(
        "SELECT id, status, items FROM draft_review_checks
          WHERE review_id = $1 AND (version_no = $2 OR (version_no < $2 AND status = 'done'))
          ORDER BY (version_no = $2) DESC, id DESC LIMIT 1",
    )
    .bind(id)
    .bind(version_no)
    .fetch_optional(db)
    .await
}

#[derive(sqlx::FromRow)]
pub(crate) struct Input {
    pub(crate) review_id: i64,
    pub(crate) teacher_id: i64,
    pub(crate) unit_id: Option<i64>,
    pub(crate) version_no: i32,
    pub(crate) passage: sqlx::types::Json<Material>,
    pub(crate) class_profile: String,
    pub(crate) blocks: sqlx::types::Json<Vec<DraftBlock>>,
    pub(crate) core_context: sqlx::types::Json<Vec<CoreAnswer>>,
}

/// What a running check reads; `None` once it is no longer running.
pub(crate) async fn check_input(
    db: impl PgExecutor<'_>,
    check_id: i64,
) -> sqlx::Result<Option<Input>> {
    sqlx::query_as(
        "SELECT c.review_id, r.teacher_id, r.unit_id, c.version_no, r.passage, r.class_profile, v.blocks, c.core_context
           FROM draft_review_checks c
           JOIN draft_reviews r ON r.id = c.review_id
           JOIN draft_review_versions v ON (v.review_id, v.version_no) = (c.review_id, c.version_no)
          WHERE c.id = $1 AND c.status = 'running'",
    )
    .bind(check_id)
    .fetch_optional(db)
    .await
}

/// Closes a running check with its result; how many rows changed (none once it was closed).
pub(crate) async fn finish_check(
    db: impl PgExecutor<'_>,
    check_id: i64,
    items: Vec<Judgement>,
    interactions: Vec<i64>,
) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "UPDATE draft_review_checks SET status = 'done', items = $2, interaction_ids = $3,
                finished_at = now() WHERE id = $1 AND status = 'running'",
    )
    .bind(check_id)
    .bind(sqlx::types::Json(items))
    .bind(interactions)
    .execute(db)
    .await?
    .rows_affected())
}

pub(crate) async fn close_failed(
    db: impl PgExecutor<'_>,
    check_id: i64,
    message: &str,
) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "UPDATE draft_review_checks SET status = 'failed', error = $2, finished_at = now()
          WHERE id = $1 AND status = 'running'",
    )
    .bind(check_id)
    .bind(message)
    .execute(db)
    .await?
    .rows_affected())
}

pub(crate) async fn expire_stale(db: &PgPool, review_id: i64, seconds: f64) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "UPDATE draft_review_checks c SET status = 'failed', error = $3, finished_at = now()
          WHERE c.review_id = $1 AND c.status = 'running'
            AND c.created_at < now() - make_interval(secs => $2)
            AND NOT EXISTS (
                SELECT 1 FROM ai_jobs j WHERE j.ref_kind = '{REF_DRAFT_REVIEW_CHECK}' AND j.ref_id = c.id
                  AND j.status IN ('queued', 'running')
            )"
    ))
    .bind(review_id)
    .bind(seconds)
    .bind(crate::queue::MSG_LOST)
    .execute(db)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------- decisions

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Decision {
    pub(crate) item_id: String,
    pub(crate) choice: String,
    pub(crate) reason: String,
}

/// The newest decision on each item of a check.
pub(crate) async fn latest_decisions(
    db: impl PgExecutor<'_>,
    check_id: i64,
) -> sqlx::Result<Vec<Decision>> {
    sqlx::query_as(
        "SELECT DISTINCT ON (item_id) item_id, choice, reason FROM draft_review_decisions
          WHERE check_id = $1 ORDER BY item_id, id DESC",
    )
    .bind(check_id)
    .fetch_all(db)
    .await
}

/// The newest decision on one item of a check.
pub(crate) async fn latest_decision(
    db: impl PgExecutor<'_>,
    check_id: i64,
    item_id: &str,
) -> sqlx::Result<Option<Decision>> {
    sqlx::query_as(
        "SELECT item_id, choice, reason FROM draft_review_decisions
          WHERE check_id = $1 AND item_id = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(check_id)
    .bind(item_id)
    .fetch_optional(db)
    .await
}

/// Records a decision on one item of a check.
pub(crate) async fn insert_decision(
    db: impl PgExecutor<'_>,
    check_id: i64,
    item_id: &str,
    choice: &str,
    reason: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO draft_review_decisions (check_id, item_id, choice, reason) VALUES ($1, $2, $3, $4)",
    )
    .bind(check_id)
    .bind(item_id)
    .bind(choice)
    .bind(reason)
    .execute(db)
    .await?;
    Ok(())
}

/// The newest choice on one item of a check.
pub(crate) async fn latest_choice(
    db: impl PgExecutor<'_>,
    check_id: i64,
    item_id: &str,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(
        "SELECT choice FROM draft_review_decisions
          WHERE check_id = $1 AND item_id = $2 ORDER BY id DESC LIMIT 1",
    )
    .bind(check_id)
    .bind(item_id)
    .fetch_optional(db)
    .await
}

// ---------------------------------------------------------------- conversions

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Converted {
    pub(crate) worksheet_id: i64,
    pub(crate) version_no: i32,
}

pub(crate) async fn find_conversion(
    db: impl PgExecutor<'_>,
    id: i64,
    version_no: Option<i32>,
) -> sqlx::Result<Option<Converted>> {
    sqlx::query_as(
        "SELECT w.id AS worksheet_id, c.version_no
           FROM draft_review_conversions c JOIN worksheets w ON w.id = c.worksheet_id
          WHERE c.review_id = $1 AND ($2::integer IS NULL OR c.version_no = $2)
            AND w.deleted_at IS NULL
          ORDER BY c.version_no DESC, c.id DESC LIMIT 1",
    )
    .bind(id)
    .bind(version_no)
    .fetch_optional(db)
    .await
}

/// Records that a version became a worksheet.
pub(crate) async fn insert_conversion(
    db: impl PgExecutor<'_>,
    id: i64,
    version_no: i32,
    worksheet_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO draft_review_conversions (review_id, version_no, worksheet_id) VALUES ($1, $2, $3)",
    )
    .bind(id)
    .bind(version_no)
    .bind(worksheet_id)
    .execute(db)
    .await?;
    Ok(())
}
