//! The back office for 更新公告 (docs/API.md「更新公告」), for administrators only.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};

use crate::announcements::{self, AdminItem, Change, NewAnnouncement};
use crate::auth::{AuthTeacher, Capability};
use crate::error::{ApiJson, ApiPath, AppResult};
use crate::AppState;

/// `GET /api/admin/announcements`
pub async fn list(State(state): State<AppState>, teacher: AuthTeacher) -> AppResult<Json<Value>> {
    teacher.require(Capability::Administer)?;
    let items = announcements::admin_list(&state.db).await?;
    Ok(Json(json!({ "items": items })))
}

/// `POST /api/admin/announcements`
pub async fn create(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(new): ApiJson<NewAnnouncement>,
) -> AppResult<(StatusCode, Json<AdminItem>)> {
    teacher.require(Capability::Administer)?;
    let item = announcements::create(&state.db, teacher.id(), new).await?;
    Ok((StatusCode::CREATED, Json(item)))
}

/// `PATCH /api/admin/announcements/{id}`
pub async fn update(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(change): ApiJson<Change>,
) -> AppResult<Json<AdminItem>> {
    teacher.require(Capability::Administer)?;
    Ok(Json(
        announcements::update(&state.db, teacher.id(), id, change).await?,
    ))
}

/// `POST /api/admin/announcements/{id}/publish`
pub async fn publish(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<AdminItem>> {
    teacher.require(Capability::Administer)?;
    Ok(Json(
        announcements::publish(&state.db, teacher.id(), id).await?,
    ))
}

/// `POST /api/admin/announcements/{id}/withdraw`
pub async fn withdraw(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<AdminItem>> {
    teacher.require(Capability::Administer)?;
    Ok(Json(
        announcements::withdraw(&state.db, teacher.id(), id).await?,
    ))
}

/// `DELETE /api/admin/announcements/{id}`
pub async fn delete(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::Administer)?;
    announcements::delete(&state.db, teacher.id(), id).await?;
    Ok(Json(json!({ "ok": true })))
}
