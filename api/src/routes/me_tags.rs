//! 關於我 tags and the ⌘K search (docs/API.md). Logic is in `teacher_tags` and `global_search`.

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::{AuthTeacher, Capability};
use crate::error::{ApiJson, ApiQuery, AppResult};
use crate::global_search::{self, Item};
use crate::teacher_tags::{self, Tag};
use crate::AppState;

#[derive(Serialize)]
pub(super) struct Tags {
    tags: Vec<Tag>,
}

pub(super) async fn get_tags(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Tags>> {
    Ok(Json(Tags {
        tags: teacher_tags::list(&state.db, teacher.id()).await?,
    }))
}

#[derive(Deserialize)]
pub(super) struct PutTags {
    tags: Vec<String>,
}

pub(super) async fn put_tags(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(body): ApiJson<PutTags>,
) -> AppResult<Json<Tags>> {
    Ok(Json(Tags {
        tags: teacher_tags::replace(&state.db, teacher.id(), &body.tags).await?,
    }))
}

#[derive(Deserialize)]
pub(super) struct SearchQuery {
    #[serde(default)]
    q: String,
    limit: Option<i64>,
}

#[derive(Serialize)]
pub(super) struct Found {
    items: Vec<Item>,
}

pub(super) async fn search(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(query): ApiQuery<SearchQuery>,
) -> AppResult<Json<Found>> {
    let limit = query.limit.unwrap_or(global_search::DEFAULT_LIMIT);
    Ok(Json(Found {
        items: global_search::search(
            &state.db,
            teacher.id(),
            &query.q,
            limit,
            teacher.can(Capability::UseMaterials),
        )
        .await?,
    }))
}
