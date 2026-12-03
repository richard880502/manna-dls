//! 請 Manna 配合新課文調整 (docs/API.md「合成後的調整」): where the page of a composed
//! worksheet reads how far Manna got, and stops it. Only the owner (another teacher's worksheet
//! is a 404).

use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::auth::AuthTeacher;
use crate::error::{ApiPath, AppResult};
use crate::worksheet::ai::adapt::{self, AdaptationState};
use crate::worksheet::store;
use crate::AppState;

/// `null` when the worksheet was not composed to be adapted. The page polls this, so a call also
/// starts the next block when nothing else did (a server restarted meanwhile).
pub async fn get(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Option<AdaptationState>>> {
    store::owned(&state.db, id, teacher.id()).await?;
    adapt::advance(&state, id).await;
    Ok(Json(adapt::state(&state.db, id).await?))
}

pub async fn cancel(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    store::owned(&state.db, id, teacher.id()).await?;
    let was_running = adapt::is_adapting(&state.db, id).await?;
    adapt::cancel(&state, id).await?;
    Ok(Json(json!({ "cancelled": was_running })))
}
