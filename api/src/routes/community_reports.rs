//! 回報 endpoints (docs/COMMUNITY.md「回報」). Transport only: the rules live in
//! `crate::community::reports` and `crate::community::moderation`.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::AuthTeacher;
use crate::community::reports::{self, ReportRequest, Reported};
use crate::community::{cards, moderation};
use crate::error::{ApiJson, ApiPath, AppResult};
use crate::AppState;

/// `POST /api/community/worksheets/{id}/report`
pub async fn report_worksheet(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<ReportRequest>,
) -> AppResult<Json<Reported>> {
    Ok(Json(
        reports::report_worksheet(&state, teacher.id(), id, req).await?,
    ))
}

/// `POST /api/community/resources/{id}/report`
pub async fn report_resource(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<ReportRequest>,
) -> AppResult<Json<Reported>> {
    Ok(Json(
        reports::report_resource(&state, teacher.id(), id, req).await?,
    ))
}

/// `GET /api/admin/community/posts/{post_id}/reports` (PI).
pub async fn admin_reports(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(post_id): ApiPath<i64>,
) -> AppResult<Json<moderation::Reports>> {
    teacher.require_pi()?;
    Ok(Json(moderation::reports_of(&state, post_id).await?))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Dismiss,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolveRequest {
    pub action: Action,
}

/// `PUT /api/admin/community/posts/{post_id}/reports` (PI): `{action: "dismiss"}`.
pub async fn admin_reports_resolve(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(post_id): ApiPath<i64>,
    ApiJson(req): ApiJson<ResolveRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    let Action::Dismiss = req.action;
    let n = moderation::dismiss_reports(&state, teacher.id(), post_id).await?;
    Ok(Json(json!({"id": post_id, "dismissed": n})))
}

/// `POST /api/community/teachers/{key}/report`: the personal part of a card (#313).
pub async fn report_card(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(key): ApiPath<String>,
    ApiJson(req): ApiJson<cards::ReportRequest>,
) -> AppResult<Json<Reported>> {
    Ok(Json(cards::report(&state, teacher.id(), &key, req).await?))
}

/// `PUT /api/admin/community/cards/{key}/reports` (PI): `{action: "dismiss"}`.
pub async fn admin_card_reports_resolve(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(key): ApiPath<String>,
    ApiJson(req): ApiJson<ResolveRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    let Action::Dismiss = req.action;
    let n = cards::dismiss_reports(&state, teacher.id(), &key).await?;
    Ok(Json(json!({"key": key, "dismissed": n})))
}
