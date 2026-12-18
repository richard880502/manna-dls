//! PI model settings and connection tests.

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::admin::{
    presets, test_call, validate, ChatProbe, SELECTABLE, THINKING_MODELS, TIMEOUT_MAX_SECS,
    TIMEOUT_MIN_SECS,
};
use crate::ai::AiSource;
use crate::audit::log_usage;
use crate::auth::AuthTeacher;
use crate::config::{AiProviderKind, COMPAT_EFFORTS, VALID_EFFORTS};
use crate::error::{ApiJson, AppError, AppResult};
use crate::settings;
use crate::AppState;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRequest {
    pub provider: String,
    pub model: String,
    /// Only meaningful for `openai`; absent keeps the environment's effort.
    pub effort: Option<String>,
    /// Only meaningful for `openai_compatible`; absent: the default by model.
    pub thinking: Option<bool>,
    pub timeout_secs: u64,
}

async fn status(state: &AppState) -> AppResult<Value> {
    let ai = &state.ai;
    let (active, source) = ai.active_settings();
    let env = ai.env_default();
    let (changed_by, changed_at) = if source == AiSource::Admin {
        match settings::get_stored(&state.db, settings::AI_TEXT_MODEL).await? {
            Some(s) => (json!(s.updated_by), json!(s.updated_at)),
            None => (Value::Null, Value::Null),
        }
    } else {
        (Value::Null, Value::Null)
    };
    let providers: Vec<Value> = SELECTABLE
        .iter()
        .map(|(kind, label)| {
            let mut models: Vec<String> = presets(*kind).iter().map(|m| m.to_string()).collect();
            if env.kind == *kind && !models.contains(&env.model) {
                models.push(env.model.clone());
            }
            json!({
                "id": kind.as_str(),
                "label": label,
                "available": ai.provider_configured(*kind),
                "models": models,
                "uses_effort": true,
                "efforts": if *kind == AiProviderKind::OpenAi {
                    json!(VALID_EFFORTS.to_vec())
                } else {
                    json!(COMPAT_EFFORTS.to_vec())
                },
                "uses_thinking": *kind == AiProviderKind::OpenAiCompatible,
                "thinking_models": if *kind == AiProviderKind::OpenAiCompatible {
                    json!(THINKING_MODELS.to_vec())
                } else {
                    json!([])
                },
            })
        })
        .collect();
    Ok(json!({
        "active": active.to_json(),
        "source": source.as_str(),
        "changed_by": changed_by,
        "changed_at": changed_at,
        "env_default": env.to_json(),
        "providers": providers,
        "efforts": VALID_EFFORTS,
        "timeout_range": { "min": TIMEOUT_MIN_SECS, "max": TIMEOUT_MAX_SECS },
    }))
}

pub async fn get(State(state): State<AppState>, teacher: AuthTeacher) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    Ok(Json(status(&state).await?))
}

/// Tests the new settings with one call; only when it works are they saved and activated.
pub async fn put(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<ModelRequest>,
) -> AppResult<Json<Saved>> {
    teacher.require_pi()?;
    let candidate = validate(
        &state.ai,
        &req.provider,
        &req.model,
        req.effort.as_deref(),
        req.thinking,
        req.timeout_secs,
    )
    .map_err(AppError::BadRequest)?;
    let _changing = state.ai.change_lock.lock().await;
    let probe = chat_probe();
    let latency_ms = match test_call(&state, teacher.id(), &candidate, &probe).await? {
        Ok(ms) => ms,
        Err(why) => {
            return Err(AppError::BadRequest(format!(
                "測試呼叫沒有通過，設定沒有儲存，目前仍用原本的模型。原因：{why}"
            )))
        }
    };
    // The PI's test call just succeeded with this model, so its cooldown is over; other models keep theirs.
    state
        .ai
        .clear_quota_cooldown_of(candidate.kind, &candidate.model);
    let value = candidate.to_json();
    let mut tx = state.db.begin().await?;
    settings::set_logged(
        &mut tx,
        settings::AI_TEXT_MODEL,
        &value,
        teacher.id(),
        json!({ "test_latency_ms": latency_ms }),
    )
    .await?;
    tx.commit().await?;
    state.ai.set_active(candidate, AiSource::Admin);
    Ok(Json(Saved {
        status: status(&state).await?,
        test_latency_ms: latency_ms,
    }))
}

/// The prep chat's probe: the tools and the schema the test call is made with.
pub(crate) fn chat_probe() -> ChatProbe {
    ChatProbe {
        tools: crate::prep::chat::tools::specs(),
        schema_name: crate::prep::chat::SCHEMA_NAME,
        schema: crate::prep::ask_schema(),
    }
}

/// The status after a save, plus how long the test call took.
#[derive(Debug, Serialize)]
pub struct Saved {
    #[serde(flatten)]
    pub status: Value,
    pub test_latency_ms: i32,
}

/// Removes the PI's override: the environment's settings apply again.
pub async fn reset(State(state): State<AppState>, teacher: AuthTeacher) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    let _changing = state.ai.change_lock.lock().await;
    let mut tx = state.db.begin().await?;
    let previous = settings::delete(&mut tx, settings::AI_TEXT_MODEL).await?;
    if previous.is_some() {
        log_usage(
            &mut *tx,
            teacher.id(),
            "setting_changed",
            json!({
                "key": settings::AI_TEXT_MODEL,
                "from": previous,
                "to": null,
                "reset_to_env": state.ai.env_default().to_json(),
            }),
        )
        .await?;
    }
    tx.commit().await?;
    state
        .ai
        .set_active(state.ai.env_default().clone(), AiSource::Env);
    Ok(Json(status(&state).await?))
}
