//! 社群 endpoints (docs/COMMUNITY.md, docs/API.md「社群」). Transport only: the rules live in
//! `crate::community`. Every endpoint refuses (503) while the PI's `community_enabled` switch is
//! off.

use axum::extract::{Multipart, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{AuthTeacher, Capability};
use crate::community::resources::{self, CreateRequest, UpdateRequest};
use crate::community::{self, attachments, cards, moderation, process};
use crate::community::{Page, Preview, Query, ShareRequest, ShareState};
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::materials::photo;
use crate::routes::upload::{single_file, upload_slot};
use crate::AppState;

pub async fn explore(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<Query>,
) -> AppResult<Json<Page>> {
    Ok(Json(community::explore(&state, teacher.id(), &q).await?))
}

pub async fn saved(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<Query>,
) -> AppResult<Json<Page>> {
    Ok(Json(community::saved(&state, teacher.id(), &q).await?))
}

pub async fn mine(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<Query>,
) -> AppResult<Json<community::MinePage>> {
    Ok(Json(community::mine(&state, teacher.id(), &q).await?))
}

pub async fn mine_summary(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<community::MineSummary>> {
    Ok(Json(community::mine_summary(&state, teacher.id()).await?))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewQuery {
    pub level: Option<String>,
}

pub async fn preview(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(q): ApiQuery<PreviewQuery>,
) -> AppResult<Json<Preview>> {
    Ok(Json(
        community::preview(
            &state,
            teacher.id(),
            id,
            q.level.as_deref(),
            !teacher.can(Capability::Administer),
        )
        .await?,
    ))
}

pub async fn picture(
    State(state): State<AppState>,
    _teacher: AuthTeacher,
    ApiPath((id, image_id)): ApiPath<(i64, i64)>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let (key, sha) = community::picture(&state, id, image_id).await?;
    crate::routes::http::serve_image(&state, &key, &sha, &headers).await
}

pub async fn save(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    community::save(&state, teacher.id(), id).await?;
    Ok(Json(json!({"id": id, "saved": true})))
}

pub async fn unsave(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    community::unsave(&state, teacher.id(), id).await?;
    Ok(Json(json!({"id": id, "saved": false})))
}

pub async fn remix(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let copy = community::remix(&state, teacher.id(), id).await?;
    Ok((StatusCode::CREATED, Json(json!({"worksheet_id": copy}))))
}

/// `PUT /api/community/worksheets/{id}/sticker`: give (or change) the caller's one sticker.
pub async fn sticker_give(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<community::stickers::StickerRequest>,
) -> AppResult<Json<community::stickers::StickerState>> {
    Ok(Json(
        community::stickers::give(&state, teacher.id(), id, req).await?,
    ))
}

/// `DELETE /api/community/worksheets/{id}/sticker`: take it back.
pub async fn sticker_take_back(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<community::stickers::StickerState>> {
    Ok(Json(
        community::stickers::take_back(&state, teacher.id(), id).await?,
    ))
}

/// `POST /api/community/compose`: one private worksheet from blocks of several shared ones.
pub async fn compose(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<community::compose::ComposeRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let track = teacher.track().to_string();
    let made = community::compose::compose(&state, teacher.id(), &track, req).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({"worksheet_id": made.worksheet_id, "adapting": made.adapting})),
    ))
}

/// `POST /api/community/compose/availability`: which worksheets can still be taken from.
pub async fn compose_availability(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<community::compose::AvailabilityRequest>,
) -> AppResult<Json<community::compose::Availability>> {
    Ok(Json(
        community::compose::available(&state, teacher.id(), &req).await?,
    ))
}

pub async fn use_as_template(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<(StatusCode, Json<crate::worksheet::template::store::Detail>)> {
    let template = community::use_as_template(&state, teacher.id(), id).await?;
    Ok((StatusCode::CREATED, Json(template)))
}

/// `GET /api/worksheets/{id}/share`: the owner's share of one worksheet, as 我的分享 lists it
/// (分享 on 我的備課 opens the dialog with it).
pub async fn share_state(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<community::Mine>> {
    Ok(Json(community::mine_one(&state, teacher.id(), id).await?))
}

/// `PUT /api/worksheets/{id}/share`: the owner shares, updates or withdraws.
pub async fn share(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<ShareRequest>,
) -> AppResult<Json<ShareState>> {
    Ok(Json(
        community::set_share(&state, teacher.id(), id, req).await?,
    ))
}

/// `GET /api/worksheets/{id}/share/process`: what the owner can share of how she designed it.
pub async fn share_process(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    let items = process::list(&state, teacher.id(), id).await?;
    Ok(Json(json!({"items": items})))
}

/// `GET /api/worksheets/{id}/blocks/{block_id}/explanation`: what the original author shares
/// about a block of the caller's copy.
pub async fn explanation(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
) -> AppResult<Json<process::Explanation>> {
    Ok(Json(
        process::explanation(&state, teacher.id(), id, &block_id).await?,
    ))
}

/// `POST /api/worksheets/{id}/blocks/{block_id}/explanation/opened`: the caller sees it now. Sent
/// again, it answers the first time.
pub async fn explanation_opened(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath((id, block_id)): ApiPath<(i64, String)>,
) -> AppResult<Json<Value>> {
    let at = process::opened(&state, teacher.id(), id, &block_id).await?;
    Ok(Json(json!({"first_opened_at": at})))
}

/// `GET /api/admin/community-settings` (PI): both switches as set.
pub async fn settings_get(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    settings_json(&state).await
}

async fn settings_json(state: &AppState) -> AppResult<Json<Value>> {
    Ok(Json(json!({
        "enabled": crate::settings::community_enabled(&state.db).await?,
        "resources_enabled": crate::settings::community_resources_switch(&state.db).await?,
    })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsRequest {
    pub enabled: Option<bool>,
    pub resources_enabled: Option<bool>,
}

/// `PUT /api/admin/community-settings` (PI): the research switches, logged like the memory
/// switch. At least one of the two; both are returned.
pub async fn settings_put(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<SettingsRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    if req.enabled.is_none() && req.resources_enabled.is_none() {
        return Err(AppError::bad_request(
            "請至少帶 enabled 或 resources_enabled 其中一個。",
        ));
    }
    let mut tx = state.db.begin().await?;
    for (key, value) in [
        (crate::settings::COMMUNITY_ENABLED, req.enabled),
        (
            crate::settings::COMMUNITY_RESOURCES_ENABLED,
            req.resources_enabled,
        ),
    ] {
        if let Some(value) = value {
            crate::settings::set_logged(&mut tx, key, &json!(value), teacher.id(), json!({}))
                .await?;
        }
    }
    tx.commit().await?;
    settings_json(&state).await
}

// ---------------------------------------------------------------- 資源

pub async fn resources_explore(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<resources::Query>,
) -> AppResult<Json<resources::Page>> {
    Ok(Json(resources::explore(&state, teacher.id(), &q).await?))
}

pub async fn resources_saved(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<resources::Query>,
) -> AppResult<Json<resources::Page>> {
    Ok(Json(resources::saved(&state, teacher.id(), &q).await?))
}

pub async fn resources_mine(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<resources::Query>,
) -> AppResult<Json<resources::MinePage>> {
    Ok(Json(resources::mine(&state, teacher.id(), &q).await?))
}

pub async fn resource_create(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<CreateRequest>,
) -> AppResult<(StatusCode, Json<resources::Detail>)> {
    let detail = resources::create(&state, teacher.id(), req).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn resource_detail(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<resources::Detail>> {
    let log_view = !teacher.can(Capability::Administer);
    Ok(Json(
        resources::detail(&state, teacher.id(), id, log_view).await?,
    ))
}

pub async fn resource_update(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    ApiJson(req): ApiJson<UpdateRequest>,
) -> AppResult<Json<resources::Detail>> {
    Ok(Json(
        resources::update(&state, teacher.id(), id, req).await?,
    ))
}

pub async fn resource_delete(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    resources::delete(&state, teacher.id(), id).await?;
    Ok(Json(json!({"id": id, "deleted": true})))
}

pub async fn resource_save(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    resources::save(&state, teacher.id(), id).await?;
    Ok(Json(json!({"id": id, "saved": true})))
}

pub async fn resource_unsave(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    resources::unsave(&state, teacher.id(), id).await?;
    Ok(Json(json!({"id": id, "saved": false})))
}

/// The `file` field of an image upload (PNG, JPEG or WebP, ≤ 5 MB), stored on `post_id`.
async fn add_image(
    state: &AppState,
    teacher_id: i64,
    post_id: i64,
    mut form: Multipart,
) -> AppResult<(StatusCode, Json<attachments::ImageRef>)> {
    state.storage()?;
    let _slot = upload_slot(state).await?;
    // The type is checked before the body is read.
    let Some((filename, data)) = single_file(&mut form, photo::accept).await? else {
        return Err(AppError::bad_request("請選擇要附上的圖片。"));
    };
    let image = attachments::add_image(state, teacher_id, post_id, &filename, data).await?;
    Ok((StatusCode::CREATED, Json(image)))
}

/// `POST /api/community/resources/{id}/images` (multipart `file`, owner).
pub async fn resource_image_upload(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    form: Multipart,
) -> AppResult<(StatusCode, Json<attachments::ImageRef>)> {
    let post = resources::post_for_upload(&state, teacher.id(), id).await?;
    add_image(&state, teacher.id(), post, form).await
}

/// `POST /api/worksheets/{id}/share/images` (multipart `file`, owner): a picture for the
/// worksheet's post, which is made (not shared) when the worksheet has none yet.
pub async fn share_image_upload(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(id): ApiPath<i64>,
    form: Multipart,
) -> AppResult<(StatusCode, Json<attachments::ImageRef>)> {
    let post = community::post_for_upload(&state, teacher.id(), id).await?;
    add_image(&state, teacher.id(), post, form).await
}

/// `GET /api/community/post-images/{image_id}`: the owner's own, or a published one of a post on
/// the wall. Who may read it is checked first, the ETag only after: a teacher who can no longer
/// see the post gets a 404, never a 304.
pub async fn post_image(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(image_id): ApiPath<i64>,
    headers: HeaderMap,
) -> AppResult<Response> {
    community::require_resources(&state.db).await?;
    let (key, sha) = attachments::image_for(&state, teacher.id(), image_id).await?;
    crate::routes::http::serve_post_image(&state, &key, &sha, &headers).await
}

/// `DELETE /api/community/post-images/{image_id}` (owner): discards an unpublished upload.
pub async fn post_image_delete(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(image_id): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    community::require_resources(&state.db).await?;
    attachments::delete_image(&state, teacher.id(), image_id).await?;
    Ok(Json(json!({"id": image_id, "deleted": true})))
}

// ---------------------------------------------------------------- moderation

/// `GET /api/admin/community/posts?hidden=` (PI).
pub async fn admin_posts(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<moderation::Query>,
) -> AppResult<Json<moderation::Page>> {
    teacher.require_pi()?;
    Ok(Json(moderation::list(&state, &q).await?))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenRequest {
    pub hidden: bool,
}

/// `PUT /api/admin/community/posts/{post_id}/hidden` (PI).
pub async fn admin_post_hidden(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(post_id): ApiPath<i64>,
    ApiJson(req): ApiJson<HiddenRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    moderation::set_hidden(&state, teacher.id(), post_id, req.hidden).await?;
    Ok(Json(json!({"id": post_id, "hidden": req.hidden})))
}

// ---------------------------------------------------------------- 名片 (#313)

/// `?preview=true`: 個人設定 reading her own card for its header (#339).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardQuery {
    #[serde(default)]
    pub preview: bool,
}

/// `GET /api/community/teachers/{key}`
pub async fn teacher_card(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(key): ApiPath<String>,
    ApiQuery(q): ApiQuery<CardQuery>,
) -> AppResult<Json<cards::TeacherCard>> {
    Ok(Json(
        cards::view(
            &state,
            teacher.id(),
            &key,
            !teacher.can(Capability::Administer),
            q.preview,
        )
        .await?,
    ))
}

/// `GET /api/community/teachers/{key}/worksheets`
pub async fn teacher_worksheets(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(key): ApiPath<String>,
    ApiQuery(q): ApiQuery<Query>,
) -> AppResult<Json<Page>> {
    Ok(Json(
        cards::worksheets(&state, teacher.id(), &key, &q).await?,
    ))
}

/// `GET /api/community/teachers/{key}/resources`
pub async fn teacher_resources(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(key): ApiPath<String>,
    ApiQuery(q): ApiQuery<resources::Query>,
) -> AppResult<Json<resources::Page>> {
    Ok(Json(
        cards::resources(&state, teacher.id(), &key, &q).await?,
    ))
}

/// `GET /api/community/my-card`
pub async fn my_card(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<cards::MyCard>> {
    Ok(Json(cards::mine(&state, teacher.id()).await?))
}

/// `PUT /api/community/my-card`
pub async fn my_card_put(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(req): ApiJson<cards::MyCardInput>,
) -> AppResult<Json<cards::MyCard>> {
    Ok(Json(cards::set_mine(&state, teacher.id(), req).await?))
}

/// `GET /api/admin/community/cards` (PI).
pub async fn admin_cards(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<cards::AdminQuery>,
) -> AppResult<Json<cards::AdminPage>> {
    teacher.require_pi()?;
    Ok(Json(cards::admin_list(&state, &q).await?))
}

/// `PUT /api/admin/community/cards/{key}/hidden` (PI).
pub async fn admin_card_hidden(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(key): ApiPath<String>,
    ApiJson(req): ApiJson<HiddenRequest>,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    cards::set_hidden(&state, teacher.id(), &key, req.hidden).await?;
    Ok(Json(json!({"key": key, "hidden": req.hidden})))
}

/// `GET /api/community/teachers/{key}/avatar`: the card owner's uploaded 大頭貼. Who may read it is
/// checked before the ETag, as for post pictures; the PI sees it even when hidden.
pub async fn teacher_avatar(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(key): ApiPath<String>,
    headers: HeaderMap,
) -> AppResult<Response> {
    community::require_enabled(&state.db).await?;
    let (stored, sha) =
        crate::avatars::card_image(&state, &key, teacher.can(Capability::Administer)).await?;
    crate::routes::http::serve_post_image(&state, &stored, &sha, &headers).await
}
