use crate::{
    auth::AuthTeacher,
    error::{ApiJson, ApiPath, AppResult},
    memory::class_store,
    AppState,
};
use axum::{extract::State, Json};
use serde_json::Value;
pub async fn list(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(c): ApiPath<i64>,
) -> AppResult<Json<Value>> {
    class_store::list(state, teacher.id(), c).await.map(Json)
}
pub async fn change(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(c): ApiPath<i64>,
    ApiJson(req): ApiJson<class_store::Change>,
) -> AppResult<Json<Value>> {
    class_store::change(state, teacher.id(), c, req)
        .await
        .map(Json)
}
