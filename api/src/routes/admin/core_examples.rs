//! The back office for the CoRe example library (#286): the PI adds, edits, retires and imports
//! the research team's examples. An edit is a new version row (same code, version + 1) and the
//! older one is retired, so research can tell exactly which text a teacher saw.

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::audit::log_usage;
use crate::auth::{self, AuthTeacher, Capability};
use crate::error::{ApiJson, ApiPath, ApiQuery, AppError, AppResult};
use crate::unit_core::examples::{self, parse_csv, CoreExample, ExampleInput};
use crate::AppState;

use super::imports::ImportQuery;

/// `GET /api/admin/core-examples`: the active examples.
pub async fn list_examples(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Vec<CoreExample>>> {
    teacher.require(Capability::Administer)?;
    Ok(Json(examples::list_active(&state.db).await?))
}

/// `POST /api/admin/core-examples`: adds version 1 of a new example.
pub async fn create_example(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiJson(input): ApiJson<ExampleInput>,
) -> AppResult<Json<CoreExample>> {
    teacher.require(Capability::Administer)?;
    let mut input = input;
    input.normalize().map_err(AppError::bad_request)?;
    let mut tx = state.db.begin().await?;
    examples::lock_examples(&mut tx).await?;
    if examples::code_taken(&mut tx, &input.code).await?.is_some() {
        return Err(AppError::Conflict(format!(
            "範例編號 {} 已經有了，要改內容請按「修改」。",
            input.code
        )));
    }
    let example = examples::insert_version(&mut tx, &input, teacher.id()).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        "core_example_created",
        json!({ "code": example.code, "id": example.id }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(example))
}

/// `?version=` on the edit route: the version the teacher's screen was showing. When it is given
/// and no longer matches the active row, the edit is refused instead of silently overwriting.
#[derive(Debug, Deserialize)]
pub struct UpdateQuery {
    pub version: Option<i32>,
}

/// `PUT /api/admin/core-examples/{code}`: a change is a new version row and the active row is
/// retired; a body identical to the active row leaves it alone.
pub async fn update_example(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<UpdateQuery>,
    ApiJson(input): ApiJson<ExampleInput>,
) -> AppResult<Json<CoreExample>> {
    teacher.require(Capability::Administer)?;
    let mut input = input;
    input.normalize().map_err(AppError::bad_request)?;
    if input.code != code {
        return Err(AppError::bad_request("範例編號不能修改。"));
    }
    let mut tx = state.db.begin().await?;
    examples::lock_examples(&mut tx).await?;
    let Some(current) = examples::current_for_update(&mut tx, &code).await? else {
        return Err(AppError::not_found("找不到這則範例。"));
    };
    if let Some(version) = query.version {
        if version != current.version {
            return Err(AppError::Conflict(
                "這則範例剛被別人改過，請重新整理再試。".to_string(),
            ));
        }
    }
    if input.same_as(&current) {
        return Ok(Json(current));
    }
    let retired = examples::retire_by_id(&mut tx, current.id).await?;
    if retired == 0 {
        return Err(AppError::Conflict(
            "這則範例剛被別人改過或停用了，請重新整理再試。".to_string(),
        ));
    }
    let example = examples::insert_version(&mut tx, &input, teacher.id()).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        "core_example_updated",
        json!({ "code": example.code, "id": example.id, "version": example.version }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(example))
}

/// `DELETE /api/admin/core-examples/{code}`: retires the active row.
pub async fn retire_example(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiPath(code): ApiPath<String>,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::Administer)?;
    let mut tx = state.db.begin().await?;
    examples::lock_examples(&mut tx).await?;
    let retired = examples::retire_by_code(&mut tx, &code).await?;
    if retired == 0 {
        return Err(AppError::not_found("找不到這則範例。"));
    }
    log_usage(
        &mut *tx,
        teacher.id(),
        "core_example_retired",
        json!({ "code": code }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

/// `POST /api/admin/core-examples/import?dry_run=…`: imports the research team's CSV. Idempotent:
/// a row identical to the active version of its code is left alone, a changed row becomes a new
/// version (the older one is retired), a new code is inserted. Rows absent from the file are not
/// touched. All-or-nothing; `?dry_run=true` only reports the counts.
pub async fn import_examples(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(query): ApiQuery<ImportQuery>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::Administer)?;
    let sha = auth::sha256_hex(&body);
    let rows = parse_csv(&body).map_err(AppError::bad_request)?;
    let mut tx = state.db.begin().await?;
    examples::lock_examples(&mut tx).await?;
    let codes: Vec<&str> = rows.iter().map(|row| row.code.as_str()).collect();
    let existing: HashMap<String, CoreExample> = examples::active_by_codes(&mut tx, &codes)
        .await?
        .into_iter()
        .map(|example| (example.code.clone(), example))
        .collect();
    let mut inserted = 0usize;
    let mut updated = 0usize;
    let mut unchanged = 0usize;
    for row in &rows {
        match existing.get(&row.code) {
            None => {
                inserted += 1;
                if !query.dry_run {
                    examples::insert_version(&mut tx, row, teacher.id()).await?;
                }
            }
            Some(current) if !row.same_as(current) => {
                updated += 1;
                if !query.dry_run {
                    let retired = examples::retire_by_id(&mut tx, current.id).await?;
                    if retired == 0 {
                        return Err(AppError::Conflict(
                            "這則範例剛被別人改過或停用了，請重新整理再試。".to_string(),
                        ));
                    }
                    examples::insert_version(&mut tx, row, teacher.id()).await?;
                }
            }
            Some(_) => unchanged += 1,
        }
    }
    if !query.dry_run {
        log_usage(
            &mut *tx,
            teacher.id(),
            "core_examples_imported",
            json!({ "sha256": sha, "rows": rows.len(), "inserted": inserted,
                    "updated": updated, "unchanged": unchanged }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({
        "dry_run": query.dry_run,
        "rows": rows.len(),
        "inserted": inserted,
        "updated": updated,
        "unchanged": unchanged,
        "sha256": sha,
    })))
}
