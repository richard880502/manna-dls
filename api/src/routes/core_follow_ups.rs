//! 「Manna 有個問題想問你」 (issue #286, item 5): the follow-up question of layer 3
//! (`core_assist_l3`) moved out of the 「需要協助」 panel. When a teacher leaves a written CoRe
//! cell, the page saves the draft and offers a small hint under that cell; clicking it asks Manna
//! one question about the cell, which the teacher may answer or ignore. It never blocks writing.
//!
//! Every offer belongs to one version of one cell (`core_response_revisions`), so a cell that has
//! not changed since keeps the follow-up it was already offered.

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiPath, AppError, AppResult};
use crate::teaching_context::owned_unit;
use crate::unit_core::questions as core_questions;
use crate::AppState;

/// The columns of `core_follow_ups` every handler reads and returns.
pub const FOLLOW_UP_COLUMNS: &str = "id, unit_id, core_focus_id, question_id, offered_at, \
     opened_at, question, answer, answered_at, dismissed_at";

/// The longest answer the teacher may write to Manna's question.
const MAX_ANSWER_CHARS: usize = 2000;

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
async fn own_follow_up(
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

#[derive(Debug, Deserialize)]
pub struct OfferRequest {
    pub focus_id: i64,
    pub question_id: String,
}

/// `POST /api/units/{id}/core/follow-ups`: the hint under a written cell. The cell must be
/// `filled` with a non-blank answer; the offer is tied to the cell's newest revision, and an
/// offer that already exists for that revision comes back unchanged.
pub async fn offer(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(unit_id): ApiPath<i64>,
    ApiJson(req): ApiJson<OfferRequest>,
) -> AppResult<Json<CoreFollowUp>> {
    owned_unit(&state.db, unit_id, teacher.id()).await?;
    if core_questions::find(&req.question_id).is_none() {
        return Err(AppError::bad_request("題號不正確。"));
    }
    let mut tx = state.db.begin().await?;
    // The focus must belong to this unit, not have been removed, and be a focus of the
    // pre-teaching version: Manna asks about what the teacher wrote before teaching, so a focus
    // of a post-teaching revision (`core_versions.phase = 'post'`) is a 404 like an unknown one.
    let focus_id: Option<i64> = sqlx::query_scalar(
        "SELECT f.id FROM core_focuses f
          JOIN core_versions v ON v.id = f.core_version_id
         WHERE f.id = $1 AND v.unit_id = $2 AND v.phase = 'pre' AND f.deleted_at IS NULL",
    )
    .bind(req.focus_id)
    .bind(unit_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(focus_id) = focus_id else {
        return Err(AppError::not_found("找不到這個重要概念。"));
    };
    // Lock the cell's row before looking for an existing follow-up: two requests at the same time
    // would otherwise both miss the existing row and both insert an offer for one answer version.
    // `FOR NO KEY UPDATE` still makes two offers for one cell wait for each other, and unlike
    // `FOR UPDATE` it does not block the foreign-key checks (KEY SHARE) other writers take.
    let cell: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT status, answer, id FROM core_responses
          WHERE core_focus_id = $1 AND question_id = $2
          FOR NO KEY UPDATE",
    )
    .bind(focus_id)
    .bind(&req.question_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((status, answer, response_id)) = cell else {
        return Err(AppError::Conflict(
            "這一題還沒有內容，寫了之後 Manna 才會問你問題。".into(),
        ));
    };
    if status != "filled" || answer.trim().is_empty() {
        return Err(AppError::Conflict(
            "這一題還沒有內容，寫了之後 Manna 才會問你問題。".into(),
        ));
    }
    // Older cells may have no revision row: the offer is then tied to no revision at all.
    let revision_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM core_response_revisions
          WHERE core_response_id = $1
          ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(response_id)
    .fetch_optional(&mut *tx)
    .await?;
    let sql = format!(
        "SELECT {FOLLOW_UP_COLUMNS} FROM core_follow_ups
          WHERE teacher_id = $1 AND core_focus_id = $2 AND question_id = $3
            AND core_response_revision_id IS NOT DISTINCT FROM $4::bigint
          ORDER BY offered_at DESC, id DESC LIMIT 1"
    );
    if let Some(existing) = sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(teacher.id())
        .bind(focus_id)
        .bind(&req.question_id)
        .bind(revision_id)
        .fetch_optional(&mut *tx)
        .await?
    {
        tx.commit().await?;
        return Ok(Json(existing));
    }
    let sql = format!(
        "INSERT INTO core_follow_ups
               (teacher_id, unit_id, core_focus_id, question_id, core_response_revision_id)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING {FOLLOW_UP_COLUMNS}"
    );
    let created = sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(teacher.id())
        .bind(unit_id)
        .bind(focus_id)
        .bind(&req.question_id)
        .bind(revision_id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(created))
}

#[derive(Debug, Deserialize)]
pub struct OpenRequest {
    /// The `ai_interactions` row of the level-3 assist the hint was clicked from, when the
    /// teacher clicked it right after Manna answered.
    pub ai_interaction_id: Option<i64>,
}

/// `POST /api/core/follow-ups/{id}/open`: the teacher opened Manna's question. `opened_at` is
/// set the first time; a given interaction must be this teacher's shown level-3 core assist for
/// this very cell, and its text becomes the question. A dismissed follow-up stays closed.
pub async fn open(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<OpenRequest>,
) -> AppResult<Json<CoreFollowUp>> {
    let mut tx = state.db.begin().await?;
    sqlx::query("SELECT id FROM core_follow_ups WHERE id = $1 AND teacher_id = $2 FOR UPDATE")
        .bind(id)
        .bind(teacher.id())
        .execute(&mut *tx)
        .await?;
    let follow_up = own_follow_up(&mut *tx, id, teacher.id()).await?;
    // Once answered, the question is frozen: the answer belongs to the question that was asked,
    // so opening it again must not swap the text out from under the answer.
    if follow_up.answered_at.is_some() {
        tx.commit().await?;
        return Ok(Json(follow_up));
    }
    // Dismissed means the teacher closed the question: it is not opened again.
    if follow_up.dismissed_at.is_some() {
        return Err(AppError::Conflict("這個問題已經關掉了。".into()));
    }
    let question = match req.ai_interaction_id {
        Some(interaction_id) => {
            let matched: Option<i64> = sqlx::query_scalar(
                "SELECT a.id FROM ai_interactions a
                  JOIN core_assist_logs l ON l.ai_interaction_id = a.id
                 WHERE a.id = $1 AND a.teacher_id = $2 AND a.module = 'core_assist'
                   AND a.status = 'shown' AND l.core_focus_id = $3
                   AND l.question_id = $4 AND l.level = 3",
            )
            .bind(interaction_id)
            .bind(teacher.id())
            .bind(follow_up.core_focus_id)
            .bind(&follow_up.question_id)
            .fetch_optional(&mut *tx)
            .await?;
            if matched.is_none() {
                return Err(AppError::bad_request("這個問題對不上這一格。"));
            }
            let text: Option<String> = sqlx::query_scalar::<_, Option<String>>(
                "SELECT output->>'text' FROM ai_interactions WHERE id = $1",
            )
            .bind(interaction_id)
            .fetch_optional(&mut *tx)
            .await?
            .flatten();
            text
        }
        None => follow_up.question.clone(),
    };
    let sql = format!(
        "UPDATE core_follow_ups
            SET opened_at = COALESCE(opened_at, now()),
                ai_interaction_id = COALESCE($2, ai_interaction_id),
                question = COALESCE($3, question)
          WHERE id = $1
          RETURNING {FOLLOW_UP_COLUMNS}"
    );
    let updated = sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(id)
        .bind(req.ai_interaction_id)
        .bind(question)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(updated))
}

#[derive(Debug, Deserialize)]
pub struct AnswerRequest {
    pub answer: String,
}

/// `PUT /api/core/follow-ups/{id}`: the teacher's answer to Manna's question. Only an opened and
/// still unanswered follow-up takes one, and it must actually carry a question: a follow-up that
/// was opened but has no question (Manna produced none) is answered like one never opened. A
/// dismissed follow-up takes none.
pub async fn answer(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<AnswerRequest>,
) -> AppResult<Json<CoreFollowUp>> {
    let answer = req.answer.trim();
    if answer.is_empty() {
        return Err(AppError::bad_request("回答是空的。"));
    }
    if answer.chars().count() > MAX_ANSWER_CHARS {
        return Err(AppError::bad_request("回答最多 2000 字。"));
    }
    let mut tx = state.db.begin().await?;
    sqlx::query("SELECT id FROM core_follow_ups WHERE id = $1 AND teacher_id = $2 FOR UPDATE")
        .bind(id)
        .bind(teacher.id())
        .execute(&mut *tx)
        .await?;
    let follow_up = own_follow_up(&mut *tx, id, teacher.id()).await?;
    // Dismissed means the teacher closed the question: it takes no answer.
    if follow_up.dismissed_at.is_some() {
        return Err(AppError::Conflict("這個問題已經關掉了。".into()));
    }
    if follow_up.opened_at.is_none() {
        return Err(AppError::Conflict("請先打開 Manna 的問題。".into()));
    }
    // Opened but Manna produced no question: there is nothing to answer yet, so it is the same
    // state as not having opened it.
    if !follow_up
        .question
        .as_deref()
        .is_some_and(|question| !question.trim().is_empty())
    {
        return Err(AppError::Conflict("請先打開 Manna 的問題。".into()));
    }
    if follow_up.answered_at.is_some() {
        return Err(AppError::Conflict("這個問題已經回答過了。".into()));
    }
    let sql = format!(
        "UPDATE core_follow_ups SET answer = $2, answered_at = now()
          WHERE id = $1
          RETURNING {FOLLOW_UP_COLUMNS}"
    );
    let updated = sqlx::query_as::<_, CoreFollowUp>(&sql)
        .bind(id)
        .bind(answer)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(updated))
}

/// `POST /api/core/follow-ups/{id}/dismiss`: the teacher ignores the question. An answered or
/// already dismissed follow-up is left as it is.
pub async fn dismiss(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<CoreFollowUp>> {
    let mut tx = state.db.begin().await?;
    sqlx::query("SELECT id FROM core_follow_ups WHERE id = $1 AND teacher_id = $2 FOR UPDATE")
        .bind(id)
        .bind(teacher.id())
        .execute(&mut *tx)
        .await?;
    let follow_up = own_follow_up(&mut *tx, id, teacher.id()).await?;
    let updated = if follow_up.answered_at.is_some() || follow_up.dismissed_at.is_some() {
        follow_up
    } else {
        let sql = format!(
            "UPDATE core_follow_ups SET dismissed_at = now()
              WHERE id = $1
              RETURNING {FOLLOW_UP_COLUMNS}"
        );
        sqlx::query_as::<_, CoreFollowUp>(&sql)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?
    };
    tx.commit().await?;
    Ok(Json(updated))
}
