//! Signing out and the signed-in account (`POST /api/auth/logout`, `GET /api/me`).

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use serde_json::{json, Value};

use crate::auth::{self, bearer_token, AuthTeacher, Me};
use crate::error::AppResult;
use crate::AppState;

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Json<Value>> {
    if let Some(token) = bearer_token(&headers) {
        auth::end_session(&state.db, &token).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

/// The signed-in account plus the capabilities its role holds.
pub async fn me(teacher: AuthTeacher) -> Json<Me> {
    Json(teacher.0.into())
}
