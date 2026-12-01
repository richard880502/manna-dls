//! Platform settings (PI only).

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppResult};
use crate::settings;
use crate::AppState;

// ---------------------------------------------------------------- settings

pub async fn get_settings(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    Ok(Json(json!({
        "route_choice_enabled": settings::route_choice_enabled(&state.db).await?,
    })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsRequest {
    pub route_choice_enabled: bool,
}

/// Updates the settings; each change is logged to `usage_logs` (`setting_changed`).
pub async fn put_settings(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SettingsRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    let value = json!(req.route_choice_enabled);
    let mut tx = state.db.begin().await?;
    settings::set_logged(
        &mut tx,
        settings::ROUTE_CHOICE_ENABLED,
        &value,
        teacher.id(),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(
        json!({ "route_choice_enabled": req.route_choice_enabled }),
    ))
}
