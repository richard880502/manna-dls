//! 研究說明與研究同意 for the web app (docs/API.md「研究說明與研究同意」). Transport only: the rules
//! live in `crate::research_consent`.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppResult};
use crate::research_consent::{self, Decision, Mine, Source};
use crate::AppState;

/// `GET /api/research-statement` (no sign-in)
pub async fn statement(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let statement = research_consent::current(&state.db).await?;
    Ok(Json(json!({ "statement": statement })))
}

/// `GET /api/me/research-consent`
pub async fn mine(State(state): State<AppState>, teacher: AuthTeacher) -> AppResult<Json<Mine>> {
    Ok(Json(research_consent::mine(&state.db, teacher.id()).await?))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecideRequest {
    agreed: bool,
    version_no: i32,
    source: Source,
}

/// `PUT /api/me/research-consent`
pub async fn decide(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<DecideRequest>,
) -> AppResult<Json<Mine>> {
    let decision = Decision {
        agreed: req.agreed,
        version_no: req.version_no,
    };
    Ok(Json(
        research_consent::decide(&state.db, teacher.id(), decision, req.source).await?,
    ))
}
