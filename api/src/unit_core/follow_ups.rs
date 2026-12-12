//! Reads and writes of 「Manna 有個問題想問你」 (`core_follow_ups`): one offered question per version
//! of a written CoRe cell, and the single statements its routes run, inside their transaction.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::postgres::PgQueryResult;
use sqlx::{Postgres, Transaction};

use crate::error::{AppError, AppResult};

/// The columns of `core_follow_ups` every handler reads and returns.
const FOLLOW_UP_COLUMNS: &str = "id, unit_id, core_focus_id, question_id, offered_at, \
     opened_at, question, answer, answered_at, dismissed_at";

/// One offered follow-up question. `focus_id` is the `core_focus_id` column.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CoreFollowUp {
    pub id: i64,
    pub unit_id: i64,
    #[serde(rename = "focus_id")]
    pub core_focus_id: i64,
    pub question_id: String,
    pub offered_at: DateTime<Utc>,
    pub opened_at: Option<DateTime<Utc>>,
    pub question: Option<String>,
    pub answer: Option<String>,
    pub answered_at: Option<DateTime<Utc>>,
    pub dismissed_at: Option<DateTime<Utc>>,
}

/// The follow-up if it exists and belongs to `teacher_id`; otherwise 404 (no existence leak).
pub async fn own_follow_up(
    db: impl sqlx::PgExecutor<'_>,
    id: i64,
    teacher_id: i64,
) -> AppResult<CoreFollowUp> {
    let sql = format!(
        "SELECT {FOLLOW_UP_COLUMNS} FROM core_follow_ups WHERE id = $1 AND teacher_id = $2"
    );
    sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(id)
        .bind(teacher_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這個問題。"))
}

pub async fn pre_focus_in_unit(
    tx: &mut Transaction<'_, Postgres>,
    focus_id: i64,
    unit_id: i64,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT f.id FROM core_focuses f
          JOIN core_versions v ON v.id = f.core_version_id
         WHERE f.id = $1 AND v.unit_id = $2 AND v.phase = 'pre' AND f.deleted_at IS NULL",
    )
    .bind(focus_id)
    .bind(unit_id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn lock_cell(
    tx: &mut Transaction<'_, Postgres>,
    focus_id: i64,
    question_id: &str,
) -> sqlx::Result<Option<(String, String, i64)>> {
    sqlx::query_as(
        "SELECT status, answer, id FROM core_responses
          WHERE core_focus_id = $1 AND question_id = $2
          FOR NO KEY UPDATE",
    )
    .bind(focus_id)
    .bind(question_id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn latest_revision_id(
    tx: &mut Transaction<'_, Postgres>,
    response_id: i64,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM core_response_revisions
          WHERE core_response_id = $1
          ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(response_id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn existing_offer(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    focus_id: i64,
    question_id: &str,
    revision_id: Option<i64>,
) -> sqlx::Result<Option<CoreFollowUp>> {
    let sql = format!(
        "SELECT {FOLLOW_UP_COLUMNS} FROM core_follow_ups
          WHERE teacher_id = $1 AND core_focus_id = $2 AND question_id = $3
            AND core_response_revision_id IS NOT DISTINCT FROM $4::bigint
          ORDER BY offered_at DESC, id DESC LIMIT 1"
    );
    sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(teacher_id)
        .bind(focus_id)
        .bind(question_id)
        .bind(revision_id)
        .fetch_optional(&mut **tx)
        .await
}

pub async fn insert_offer(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    unit_id: i64,
    focus_id: i64,
    question_id: &str,
    revision_id: Option<i64>,
) -> sqlx::Result<CoreFollowUp> {
    let sql = format!(
        "INSERT INTO core_follow_ups
               (teacher_id, unit_id, core_focus_id, question_id, core_response_revision_id)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING {FOLLOW_UP_COLUMNS}"
    );
    sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(teacher_id)
        .bind(unit_id)
        .bind(focus_id)
        .bind(question_id)
        .bind(revision_id)
        .fetch_one(&mut **tx)
        .await
}

pub async fn lock_follow_up(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    teacher_id: i64,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query("SELECT id FROM core_follow_ups WHERE id = $1 AND teacher_id = $2 FOR UPDATE")
        .bind(id)
        .bind(teacher_id)
        .execute(&mut **tx)
        .await
}

pub async fn shown_level3_assist(
    tx: &mut Transaction<'_, Postgres>,
    interaction_id: i64,
    teacher_id: i64,
    focus_id: i64,
    question_id: &str,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT a.id FROM ai_interactions a
                  JOIN core_assist_logs l ON l.ai_interaction_id = a.id
                 WHERE a.id = $1 AND a.teacher_id = $2 AND a.module = 'core_assist'
                   AND a.status = 'shown' AND l.core_focus_id = $3
                   AND l.question_id = $4 AND l.level = 3",
    )
    .bind(interaction_id)
    .bind(teacher_id)
    .bind(focus_id)
    .bind(question_id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn assist_text(
    tx: &mut Transaction<'_, Postgres>,
    interaction_id: i64,
) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT output->>'text' FROM ai_interactions WHERE id = $1",
    )
    .bind(interaction_id)
    .fetch_optional(&mut **tx)
    .await
    .map(Option::flatten)
}

pub async fn mark_opened(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    interaction_id: Option<i64>,
    question: Option<String>,
) -> sqlx::Result<CoreFollowUp> {
    let sql = format!(
        "UPDATE core_follow_ups
            SET opened_at = COALESCE(opened_at, now()),
                ai_interaction_id = COALESCE($2, ai_interaction_id),
                question = COALESCE($3, question)
          WHERE id = $1
          RETURNING {FOLLOW_UP_COLUMNS}"
    );
    sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(id)
        .bind(interaction_id)
        .bind(question)
        .fetch_one(&mut **tx)
        .await
}

pub async fn save_answer(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    answer: &str,
) -> sqlx::Result<CoreFollowUp> {
    let sql = format!(
        "UPDATE core_follow_ups SET answer = $2, answered_at = now()
          WHERE id = $1
          RETURNING {FOLLOW_UP_COLUMNS}"
    );
    sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(id)
        .bind(answer)
        .fetch_one(&mut **tx)
        .await
}

pub async fn mark_dismissed(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
) -> sqlx::Result<CoreFollowUp> {
    let sql = format!(
        "UPDATE core_follow_ups SET dismissed_at = now()
              WHERE id = $1
              RETURNING {FOLLOW_UP_COLUMNS}"
    );
    sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(id)
        .fetch_one(&mut **tx)
        .await
}
