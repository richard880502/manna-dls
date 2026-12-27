//! The back office for 研究說明 (docs/API.md「研究說明與研究同意」), for administrators only.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{AuthTeacher, Capability};
use crate::error::{ApiJson, AppResult};
use crate::research_consent::{self, AdminItem};
use crate::AppState;

/// `GET /api/admin/research-statements`
pub async fn list(State(state): State<AppState>, teacher: AuthTeacher) -> AppResult<Json<Value>> {
    teacher.require(Capability::Administer)?;
    let items = research_consent::admin_list(&state.db).await?;
    let counts = research_consent::counts(&state.db).await?;
    Ok(Json(json!({ "items": items, "counts": counts })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewStatement {
    body: String,
}

/// `POST /api/admin/research-statements`
pub async fn publish(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(new): ApiJson<NewStatement>,
) -> AppResult<(StatusCode, Json<AdminItem>)> {
    teacher.require(Capability::Administer)?;
    let item = research_consent::publish(&state.db, teacher.id(), &new.body).await?;
    Ok((StatusCode::CREATED, Json(item)))
}
