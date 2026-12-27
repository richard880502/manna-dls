//! 模型比較 (blind model comparison) for the research dashboard (#617). The PI reads the
//! comparison through the read-only login; every number comes from `blind::stats`.

use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use super::{blind, log_access, Access};
use crate::error::{ApiPath, ApiQuery, AppError, AppResult};
use crate::AppState;

#[derive(sqlx::FromRow, serde::Serialize)]
struct RoundRow {
    id: i64,
    started_at: chrono::DateTime<chrono::Utc>,
    ended_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// The filters as a query string. Not `#[serde(flatten)]`: flattened query values arrive as text,
/// so `include_staff=true` would not parse as a bool.
#[derive(Deserialize)]
pub(super) struct Query {
    result_kind: Option<String>,
    school_track: Option<String>,
    #[serde(default)]
    include_staff: bool,
    #[serde(default)]
    comments: bool,
}

impl Query {
    fn filters(&self) -> blind::Filters {
        blind::Filters {
            result_kind: self.result_kind.clone().filter(|v| !v.is_empty()),
            school_track: self.school_track.clone().filter(|v| !v.is_empty()),
            include_staff: self.include_staff,
        }
    }
}

/// The round's models and result rows, in the order the comparison needs them.
async fn round_data(
    reader: &sqlx::PgPool,
    id: i64,
) -> AppResult<(Vec<blind::ModelRow>, Vec<blind::ResultRow>)> {
    let models: Vec<blind::ModelRow> = sqlx::query_as(
        "SELECT id, round_id, position, provider, model, weight, stopped_at
           FROM research.blind_models WHERE round_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(reader)
    .await?;
    let rows: Vec<blind::ResultRow> =
        sqlx::query_as("SELECT * FROM research.blind_results WHERE round_id = $1")
            .bind(id)
            .fetch_all(reader)
            .await?;
    Ok((models, rows))
}

async fn require_round(reader: &sqlx::PgPool, id: i64) -> AppResult<RoundRow> {
    sqlx::query_as("SELECT id, started_at, ended_at FROM research.blind_rounds WHERE id = $1")
        .bind(id)
        .fetch_optional(reader)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這個盲測輪次。"))
}

/// `GET /api/research/blind/rounds`: every blind round, newest first, with its compared models.
pub(super) async fn rounds(
    State(state): State<AppState>,
    access: Access,
) -> AppResult<Json<Value>> {
    let rounds: Vec<RoundRow> = sqlx::query_as(
        "SELECT id, started_at, ended_at FROM research.blind_rounds
          ORDER BY started_at DESC, id DESC",
    )
    .fetch_all(&access.reader)
    .await?;
    let models: Vec<blind::ModelRow> = sqlx::query_as(
        "SELECT id, round_id, position, provider, model, weight, stopped_at
           FROM research.blind_models ORDER BY round_id, position",
    )
    .fetch_all(&access.reader)
    .await?;
    let mut items = Vec::new();
    for round in &rounds {
        let round_models: Vec<Value> = models
            .iter()
            .filter(|m| m.round_id == round.id)
            .map(|m| {
                json!({
                    "id": m.id,
                    "provider": m.provider,
                    "model": m.model,
                    "weight": m.weight,
                    "stopped_at": m.stopped_at,
                })
            })
            .collect();
        items.push(json!({
            "id": round.id,
            "started_at": round.started_at,
            "ended_at": round.ended_at,
            "models": round_models,
        }));
    }
    log_access(&state.db, &access, "blind_rounds", json!({})).await?;
    Ok(Json(Value::Array(items)))
}

/// `GET /api/research/blind/rounds/{id}`: the comparison of one round's models.
pub(super) async fn compare(
    State(state): State<AppState>,
    access: Access,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<Query>,
) -> AppResult<Json<Value>> {
    let round = require_round(&access.reader, id).await?;
    let (models, rows) = round_data(&access.reader, id).await?;
    let f = &query.filters();
    let tracks_filter = blind::Filters {
        result_kind: f.result_kind.clone(),
        school_track: None,
        include_staff: f.include_staff,
    };
    let tracks: Vec<String> = rows
        .iter()
        .filter(|row| blind::counts(row, &tracks_filter))
        .map(|row| row.school_track.clone())
        .collect::<std::collections::BTreeSet<String>>()
        .into_iter()
        .collect();
    let stats = blind::stats(&models, &rows, f);
    log_access(
        &state.db,
        &access,
        "blind_compare",
        json!({
            "round_id": id,
            "filters": {
                "result_kind": f.result_kind,
                "school_track": f.school_track,
                "include_staff": f.include_staff,
            },
        }),
    )
    .await?;
    Ok(Json(json!({
        "round": { "id": round.id, "started_at": round.started_at, "ended_at": round.ended_at },
        "filters": {
            "result_kind": f.result_kind,
            "school_track": f.school_track,
            "include_staff": f.include_staff,
        },
        "tracks": tracks,
        "models": stats,
        "not_exported": blind::not_exported(&rows, f),
    })))
}

/// `GET /api/research/blind/rounds/{id}/models/{model_id}/comments`: the rated comments of one
/// model, research ids only, newest first.
pub(super) async fn comments(
    State(state): State<AppState>,
    access: Access,
    ApiPath((id, model_id)): ApiPath<(i64, i64)>,
    ApiQuery(query): ApiQuery<Query>,
) -> AppResult<Json<Value>> {
    require_round(&access.reader, id).await?;
    let mut rows: Vec<blind::ResultRow> = sqlx::query_as(
        "SELECT * FROM research.blind_results WHERE round_id = $1 AND model_id = $2",
    )
    .bind(id)
    .bind(model_id)
    .fetch_all(&access.reader)
    .await?;
    let f = query.filters();
    rows.retain(|row| {
        blind::counts(row, &f)
            && row
                .comment
                .as_deref()
                .map(|c| !c.trim().is_empty())
                .unwrap_or(false)
    });
    rows.sort_by_key(|row| std::cmp::Reverse(row.rated_at));
    let items: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "turn_id": row.turn_id,
                "research_id": row.research_id,
                "score": row.score,
                "reasons": row.reasons,
                "comment": row.comment,
                "worksheet_id": row.worksheet_id,
                "rated_at": row.rated_at,
            })
        })
        .collect();
    log_access(
        &state.db,
        &access,
        "blind_comments",
        json!({ "round_id": id, "model_id": model_id }),
    )
    .await?;
    Ok(Json(Value::Array(items)))
}

/// `GET /api/research/blind/rounds/{id}/export`: the round's rows as CSV, research ids only, of
/// the teachers who agreed to research use.
pub(super) async fn export(
    State(state): State<AppState>,
    access: Access,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<Query>,
) -> AppResult<Response> {
    require_round(&access.reader, id).await?;
    let (models, rows) = round_data(&access.reader, id).await?;
    let bytes = blind::csv(&rows, &models, &query.filters(), query.comments);
    log_access(
        &state.db,
        &access,
        "blind_export",
        json!({ "round_id": id, "comments": query.comments }),
    )
    .await?;
    let disposition = format!("attachment; filename=\"blind-round-{id}.csv\"");
    Ok((
        [
            (CONTENT_TYPE.as_str(), "text/csv; charset=utf-8"),
            (CONTENT_DISPOSITION.as_str(), disposition.as_str()),
        ],
        bytes,
    )
        .into_response())
}
