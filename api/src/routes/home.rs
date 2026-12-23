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
pub(super) struct PublicName {
    /// Null or blank clears it; leaving the field out is a mistake (400), not a clear.
    #[serde(deserialize_with = "Option::deserialize")]
    public_name: Option<String>,
}

/// `PUT /api/me/public-name { public_name }`: the name she shares under and her card shows.
pub(super) async fn put_public_name(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<PublicName>,
) -> AppResult<Json<Value>> {
    let name = home::set_public_name(&state.db, teacher.id(), req.public_name.as_deref()).await?;
    Ok(Json(json!({ "public_name": name })))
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AvatarPreset {
    /// A preset id, or null for no 大頭貼 at all.
    #[serde(deserialize_with = "Option::deserialize")]
    preset: Option<String>,
}

/// `PUT /api/me/avatar { preset }`: one of the platform's pictures, or none.
pub(super) async fn put_avatar(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<AvatarPreset>,
) -> AppResult<Json<crate::avatars::Changed>> {
    Ok(Json(
        crate::avatars::set_preset(&state, teacher.id(), req.preset.as_deref()).await?,
    ))
}

/// `POST /api/me/avatar` (multipart `file`): her own picture as a square JPEG.
pub(super) async fn post_avatar(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    mut form: axum::extract::Multipart,
) -> AppResult<Json<crate::avatars::Changed>> {
    state.storage()?;
    let _slot = crate::routes::upload::upload_slot(&state).await?;
    let Some((filename, data)) =
        crate::routes::upload::single_file(&mut form, crate::community::attachments::accept_upload)
            .await?
    else {
        return Err(crate::error::AppError::bad_request("請選擇要上傳的圖片。"));
    };
    Ok(Json(
        crate::avatars::upload(&state, teacher.id(), &filename, data).await?,
    ))
}

/// `GET /api/me/avatar`: her own uploaded picture.
pub(super) async fn get_avatar(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    headers: axum::http::HeaderMap,
) -> AppResult<axum::response::Response> {
    let (key, sha) = crate::avatars::own_image(&state, teacher.id()).await?;
    crate::routes::http::serve_post_image(&state, &key, &sha, &headers).await
}
