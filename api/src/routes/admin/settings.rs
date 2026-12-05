//! Platform settings (PI only).

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppError, AppResult};
use crate::settings;
use crate::AppState;

// ---------------------------------------------------------------- settings

pub async fn get_settings(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    current(&state).await.map(Json)
}

async fn current(state: &AppState) -> AppResult<Value> {
    Ok(json!({
        "route_choice_enabled": settings::route_choice_enabled(&state.db).await?,
        "registration_open": settings::registration_open(&state.db).await?,
    }))
}

/// Either switch or both; a switch left out keeps its value.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsRequest {
    #[serde(default)]
    pub route_choice_enabled: Option<bool>,
    #[serde(default)]
    pub registration_open: Option<bool>,
}

/// Updates the settings. The route choice is research data: each change goes to `usage_logs`
/// (`setting_changed`). 開放註冊 is about accounts, not research: one server log line, like the
/// other account changes.
pub async fn put_settings(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SettingsRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    if req.route_choice_enabled.is_none() && req.registration_open.is_none() {
        return Err(AppError::bad_request("沒有要變更的設定。"));
    }
    let mut tx = state.db.begin().await?;
    if let Some(enabled) = req.route_choice_enabled {
        settings::set_logged(
            &mut tx,
            settings::ROUTE_CHOICE_ENABLED,
            &json!(enabled),
            teacher.id(),
            json!({}),
        )
        .await?;
    }
    if let Some(open) = req.registration_open {
        let previous = settings::set(
            &mut tx,
            settings::REGISTRATION_OPEN,
            &json!(open),
            teacher.id(),
        )
        .await?;
        if previous != Some(json!(open)) {
            tracing::info!(
                actor_id = teacher.id(),
                registration_open = open,
                "registration switch changed"
            );
        }
    }
    tx.commit().await?;
    current(&state).await.map(Json)
}
