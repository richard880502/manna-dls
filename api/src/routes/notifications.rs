//! 通知 endpoints (docs/API.md「通知」). Transport only: the rules live in `crate::notifications`.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, ApiQuery, AppResult};
use crate::notifications::{self, Listing};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    limit: Option<i64>,
}

/// `GET /api/notifications?limit=`
pub async fn list(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> AppResult<Json<Listing>> {
    Ok(Json(
        notifications::list(&state.db, teacher.id(), query.limit).await?,
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadRequest {
    /// Absent: every unread notification.
    #[serde(default)]
    ids: Option<Vec<i64>>,
    /// Mark everything up to this id (what the bell shows); used when `ids` is absent.
    #[serde(default)]
    up_to_id: Option<i64>,
}

/// `POST /api/notifications/read`
pub async fn read(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<ReadRequest>,
) -> AppResult<Json<Value>> {
    let (marked, unread) =
        notifications::mark_read(&state.db, teacher.id(), req.ids.as_deref(), req.up_to_id).await?;
    Ok(Json(json!({"marked": marked, "unread": unread})))
}
