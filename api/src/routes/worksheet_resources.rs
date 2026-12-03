//! 搭配資源 endpoints (docs/API.md「資源用在學習單」): the community resources a teacher attached
//! to her own worksheet as a reference. Transport only: the rules live in
//! `crate::community::usage`. Another teacher's worksheet is a 404.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;

use crate::auth::AuthTeacher;
use crate::community::usage::{self, AddRequest, Removed, Used, UsedPage};
use crate::error::{ApiJson, ApiPath, AppResult};
use crate::AppState;

/// `GET /api/worksheets/{id}/resources`
pub async fn list(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<UsedPage>> {
    Ok(Json(usage::list(&state, teacher.id(), id).await?))
}

/// `POST /api/worksheets/{id}/resources`
pub async fn add(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<AddRequest>,
) -> AppResult<(StatusCode, Json<Used>)> {
    let used = usage::add(&state, teacher.id(), id, req).await?;
    Ok((StatusCode::CREATED, Json(used)))
}

/// `DELETE /api/worksheets/{id}/resources/{post_id}`
pub async fn remove(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, post_id)): ApiPath<(i64, i64)>,
) -> AppResult<Json<Removed>> {
    Ok(Json(
        usage::remove(&state, teacher.id(), id, post_id).await?,
    ))
}
