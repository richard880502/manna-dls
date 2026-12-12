//! 「Manna 有個問題想問你」 (issue #286, item 5): the follow-up question of layer 3
//! (`core_assist_l3`) moved out of the 「需要協助」 panel. When a teacher leaves a written CoRe
//! cell, the page saves the draft and offers a small hint under that cell; clicking it asks Manna
//! one question about the cell, which the teacher may answer or ignore. It never blocks writing.
//!
//! Every offer belongs to one version of one cell (`core_response_revisions`), so a cell that has
//! not changed since keeps the follow-up it was already offered.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiPath, AppError, AppResult};
use crate::teaching_context::owned_unit;
use crate::unit_core::follow_ups::{self, own_follow_up, CoreFollowUp};
use crate::unit_core::questions as core_questions;
use crate::AppState;

/// The longest answer the teacher may write to Manna's question.
const MAX_ANSWER_CHARS: usize = 2000;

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
    let Some(focus_id) = follow_ups::pre_focus_in_unit(&mut tx, req.focus_id, unit_id).await?
    else {
        return Err(AppError::not_found("找不到這個重要概念。"));
    };
    // Lock the cell's row before looking for an existing follow-up: two requests at the same time
    // would otherwise both miss the existing row and both insert an offer for one answer version.
    // `FOR NO KEY UPDATE` still makes two offers for one cell wait for each other, and unlike
    // `FOR UPDATE` it does not block the foreign-key checks (KEY SHARE) other writers take.
    let Some((_, _, response_id)) = follow_ups::lock_cell(&mut tx, focus_id, &req.question_id)
        .await?
        .filter(|(status, answer, _)| status == "filled" && !answer.trim().is_empty())
    else {
        return Err(AppError::Conflict(
            "這一題還沒有內容，寫了之後 Manna 才會問你問題。".into(),
        ));
    };
    // Older cells may have no revision row: the offer is then tied to no revision at all.
    let revision_id = follow_ups::latest_revision_id(&mut tx, response_id).await?;
    if let Some(existing) = follow_ups::existing_offer(
        &mut tx,
        teacher.id(),
        focus_id,
        &req.question_id,
        revision_id,
    )
    .await?
    {
        tx.commit().await?;
        return Ok(Json(existing));
    }
    let created = follow_ups::insert_offer(
        &mut tx,
        teacher.id(),
        unit_id,
        focus_id,
        &req.question_id,
        revision_id,
    )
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
    follow_ups::lock_follow_up(&mut tx, id, teacher.id()).await?;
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
            let matched = follow_ups::shown_level3_assist(
                &mut tx,
                interaction_id,
                teacher.id(),
                follow_up.core_focus_id,
                &follow_up.question_id,
            )
            .await?;
            if matched.is_none() {
                return Err(AppError::bad_request("這個問題對不上這一格。"));
            }
            follow_ups::assist_text(&mut tx, interaction_id).await?
        }
        None => follow_up.question.clone(),
    };
    let updated = follow_ups::mark_opened(&mut tx, id, req.ai_interaction_id, question).await?;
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
    follow_ups::lock_follow_up(&mut tx, id, teacher.id()).await?;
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
    let updated = follow_ups::save_answer(&mut tx, id, answer).await?;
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
    follow_ups::lock_follow_up(&mut tx, id, teacher.id()).await?;
    let follow_up = own_follow_up(&mut *tx, id, teacher.id()).await?;
    let updated = if follow_up.answered_at.is_some() || follow_up.dismissed_at.is_some() {
        follow_up
    } else {
        follow_ups::mark_dismissed(&mut tx, id).await?
    };
    tx.commit().await?;
    Ok(Json(updated))
}
