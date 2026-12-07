//! 首頁 and the teacher's 稱呼 (docs/API.md「首頁」). Transport only: the rules live in
//! `crate::home`.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::AuthTeacher;
use crate::error::{ApiJson, AppResult};
use crate::home::{self, Home};
use crate::setup::{self, Setup};
use crate::AppState;

pub(super) async fn get(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Home>> {
    Ok(Json(home::load(&state.db, teacher.id()).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DisplayName {
    /// Null or blank clears it; leaving the field out is a mistake (400), not a clear.
    #[serde(deserialize_with = "Option::deserialize")]
    display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Surname {
    /// Null or blank clears it; leaving the field out is a mistake (400), not a clear.
    #[serde(deserialize_with = "Option::deserialize")]
    surname: Option<String>,
}

/// `PUT /api/me/surname { surname }` (issue #281): the 姓氏 a post shared as 「王老師」 shows.
pub(super) async fn put_surname(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<Surname>,
) -> AppResult<Json<Value>> {
    let name = home::set_surname(&state.db, teacher.id(), req.surname.as_deref()).await?;
    Ok(Json(json!({ "surname": name })))
}

pub(super) async fn put_display_name(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<DisplayName>,
) -> AppResult<Json<Value>> {
    let name = home::set_display_name(&state.db, teacher.id(), req.display_name.as_deref()).await?;
    Ok(Json(json!({ "display_name": name })))
}

/// `GET /api/me/setup`: the home checklist 「完成設定」 (#313 B).
pub(super) async fn get_setup(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Setup>> {
    Ok(Json(setup::load(&state.db, teacher.id()).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetupChange {
    dismissed: bool,
}

/// `PUT /api/me/setup { dismissed }`: 「不用了」, or showing the checklist again.
pub(super) async fn put_setup(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SetupChange>,
) -> AppResult<Json<Setup>> {
    Ok(Json(
        setup::set_dismissed(&state.db, teacher.id(), req.dismissed).await?,
    ))
}
