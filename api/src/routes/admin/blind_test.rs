//! 模型盲測 (#615): the PI's endpoints for the blind model comparison — test a model, start a
//! round, stop one of its models, end the round. Contract: docs/api/worksheets.md「模型盲測」.
//!
//! A round compares several text models: every new prep session is assigned one of them at random
//! ([`crate::blind::assign`]) and the PI never sees which model answered. Nothing here changes the
//! platform's own model; the round only decides what a new session runs with.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ai::admin::{test_call, thinks_by_default, validate, BLIND_SUGGESTED};
use crate::auth::AuthTeacher;
use crate::blind::{self, open_round, round};
use crate::config::AiProviderKind;
use crate::error::{ApiJson, AppError, AppResult};
use crate::routes::admin::ai_model::{chat_probe, ModelRequest};
use crate::AppState;

/// How many models a round compares, at least and at most.
const MODELS_MIN: usize = 2;
const MODELS_MAX: usize = 12;
/// The weight of one model, 1–100.
const WEIGHT_MIN: i32 = 1;
const WEIGHT_MAX: i32 = 100;

/// The open round (if any), the models the PI may pick from and the ranges the page uses.
pub async fn get(State(state): State<AppState>, teacher: AuthTeacher) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    let open = open_round(&state.db).await?;
    let suggested: Vec<Value> = BLIND_SUGGESTED
        .iter()
        .map(|&(kind, model)| {
            json!({
                "provider": kind.as_str(),
                "model": model,
                "thinking": thinks_by_default(kind, model),
                "effort": if kind == AiProviderKind::OpenAiCompatible {
                    "default"
                } else {
                    "medium"
                },
            })
        })
        .collect();
    Ok(Json(json!({
        "round": open,
        "suggested": suggested,
        "weight_range": { "min": WEIGHT_MIN, "max": WEIGHT_MAX },
        "models_range": { "min": MODELS_MIN, "max": MODELS_MAX },
    })))
}

/// Tests one model exactly the way the model switch does and records the result either way.
/// The active model never changes here, and this endpoint takes no change lock.
pub async fn test(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<ModelRequest>,
) -> AppResult<Json<Value>> {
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
    let probe = chat_probe();
    let result = test_call(&state, teacher.id(), &candidate, &probe).await?;
    let settings = candidate.to_json();
    let test_id = blind::record_test(&state.db, teacher.id(), &settings, &result).await?;
    match result {
        Ok(latency_ms) => {
            // This model just answered, so its quota cooldown is over; the other models keep theirs.
            state
                .ai
                .clear_quota_cooldown_of(candidate.kind, &candidate.model);
            Ok(Json(json!({
                "test_id": test_id,
                "ok": true,
                "latency_ms": latency_ms,
                "settings": settings,
            })))
        }
        Err(message) => Ok(Json(json!({
            "test_id": test_id,
            "ok": false,
            "message": message,
        }))),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartRequest {
    pub models: Vec<StartModel>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartModel {
    pub test_id: i64,
    pub weight: i32,
}

/// Starts a round with the models the PI tested; the list cannot change afterwards.
pub async fn start(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<StartRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    teacher.require_pi()?;
    if req.models.len() < MODELS_MIN || req.models.len() > MODELS_MAX {
        return Err(AppError::BadRequest(format!(
            "盲測名單要有 2–12 個模型，現在有 {} 個，請先測試模型再調整名單。",
            req.models.len()
        )));
    }
    if open_round(&state.db).await?.is_some() {
        return Err(AppError::Conflict(blind::MSG_ROUND_OPEN.to_string()));
    }
    let ids: Vec<i64> = req.models.iter().map(|m| m.test_id).collect();
    let rows = blind::tests(&state.db, &ids).await?;
    let mut chosen: Vec<blind::NewModel> = Vec::new();
    for m in &req.models {
        let Some(row) = rows.iter().find(|r| r.id == m.test_id) else {
            return Err(AppError::BadRequest(format!(
                "找不到編號 {} 的模型測試，請先測試模型再加入名單。",
                m.test_id
            )));
        };
        let provider = row.settings["provider"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let model = row.settings["model"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if !row.ok {
            return Err(AppError::BadRequest(format!(
                "模型 {model} 的測試沒有通過，不能加入盲測名單。"
            )));
        }
        if !row.fresh {
            return Err(AppError::BadRequest(format!(
                "模型 {model} 的測試已超過 60 分鐘，請重新測試。"
            )));
        }
        if !(WEIGHT_MIN..=WEIGHT_MAX).contains(&m.weight) {
            return Err(AppError::BadRequest(format!(
                "模型 {model} 的比例要在 1–100 之間。"
            )));
        }
        if chosen
            .iter()
            .any(|c| c.provider == provider && c.model == model)
        {
            return Err(AppError::BadRequest(format!(
                "模型 {model} 在名單裡出現了兩次，每個模型只能加入一次。"
            )));
        }
        chosen.push(blind::NewModel {
            test_id: row.id,
            settings: row.settings.clone(),
            provider,
            model,
            weight: m.weight,
        });
    }
    let round_id = blind::start(&state.db, teacher.id(), &chosen).await?;
    let started = round(&state.db, round_id).await?;
    Ok((StatusCode::CREATED, Json(json!({ "round": started }))))
}

/// Stops one model of a round: its sessions keep their turns, new ones use the platform's model.
pub async fn stop_model(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    Path((id, model_id)): Path<(i64, i64)>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    blind::stop_model(&state.db, teacher.id(), id, model_id).await?;
    Ok(Json(json!({ "round": round(&state.db, id).await? })))
}

/// Ends a round: new sessions are no longer assigned a model.
pub async fn end(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    blind::end(&state.db, teacher.id(), id).await?;
    Ok(Json(json!({ "round": round(&state.db, id).await? })))
}
