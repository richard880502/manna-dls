//! 每日 AI 用量上限 (PI only; docs/API.md「每日 AI 用量上限」).

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ai::daily_limit;
use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppError, AppResult};
use crate::settings;
use crate::AppState;

/// Largest limit accepted (a typo guard, not a policy).
const MAX_LIMIT: i64 = 100_000;

async fn current(state: &AppState) -> AppResult<Value> {
    Ok(json!({
        "limit": settings::ai_daily_limit(&state.db).await?,
        "default": daily_limit::DEFAULT_CALLS,
        "reached_today": daily_limit::reached_today(&state.db).await?,
    }))
}

/// `GET /api/admin/ai-daily-limit`: `{ limit, default, reached_today }` (0 = no limit).
pub async fn get(State(state): State<AppState>, teacher: AuthTeacher) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    current(&state).await.map(Json)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitRequest {
    pub limit: i64,
}

/// `PUT /api/admin/ai-daily-limit { limit }`: model calls per teacher account per day, 0 for no
/// limit. Applies from the next call. The change goes to `usage_logs` (`setting_changed`): it
/// changes what the teachers in the study can do.
pub async fn put(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<LimitRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    if !(0..=MAX_LIMIT).contains(&req.limit) {
        return Err(AppError::bad_request(format!(
            "每日上限要是 0 到 {MAX_LIMIT} 之間的整數（0 代表不限制）。"
        )));
    }
    let mut tx = state.db.begin().await?;
    settings::set_logged(
        &mut tx,
        settings::AI_DAILY_LIMIT,
        &json!(req.limit),
        teacher.id(),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    current(&state).await.map(Json)
}
