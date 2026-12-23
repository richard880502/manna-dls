//! 更新公告 for teachers (docs/API.md「更新公告」). Transport only: the rules live in
//! `crate::announcements`.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::announcements;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppResult};
use crate::AppState;

/// `GET /api/announcements`
pub async fn list(State(state): State<AppState>, teacher: AuthTeacher) -> AppResult<Json<Value>> {
    let items = announcements::for_teacher(&state.db, teacher.id()).await?;
    Ok(Json(json!({ "items": items })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeenRequest {
    ids: Vec<i64>,
}

/// `POST /api/announcements/seen`
pub async fn seen(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SeenRequest>,
) -> AppResult<Json<Value>> {
    announcements::mark_seen(&state.db, teacher.id(), &req.ids).await?;
    Ok(Json(json!({ "ok": true })))
}
