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
use crate::unit_core::examples::{parse_csv, CoreExample, ExampleInput, EXAMPLE_COLUMNS};
use crate::AppState;

use super::imports::ImportQuery;

/// Writes one version of an example; `created_by` is the teacher who wrote it. The version is one
/// more than the highest version of this code so far, retired or not.
async fn insert_version(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: &ExampleInput,
    teacher_id: i64,
) -> AppResult<CoreExample> {
    let example = sqlx::query_as::<_, CoreExample>(&format!(
        "INSERT INTO core_examples (code, version, source_unit, textbook, unit_type, big_idea, \
         question_id, question_prompt, body, version_label, revised_on, created_by) \
         VALUES ($1, (SELECT COALESCE(MAX(version), 0) + 1 FROM core_examples WHERE code = $1), \
         $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         RETURNING {EXAMPLE_COLUMNS}"
    ))
    .bind(&input.code)
    .bind(&input.source_unit)
    .bind(&input.textbook)
    .bind(&input.unit_type)
    .bind(&input.big_idea)
    .bind(&input.question_id)
    .bind(&input.question_prompt)
    .bind(&input.body)
    .bind(&input.version_label)
    .bind(input.revised_on)
    .bind(teacher_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(example)
}

/// Serializes every back-office write to the example library: the advisory lock the import already
/// uses, so a create, edit, retire or import never interleaves with another one.
async fn lock_examples(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind("import:core_examples")
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// `GET /api/admin/core-examples`: the active examples.
pub async fn list_examples(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Vec<CoreExample>>> {
    teacher.require(Capability::Administer)?;
    let examples = sqlx::query_as::<_, CoreExample>(&format!(
        "SELECT {EXAMPLE_COLUMNS} FROM core_examples WHERE retired_at IS NULL \
         ORDER BY source_unit, textbook, question_id, code"
    ))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(examples))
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
    lock_examples(&mut tx).await?;
    let taken: Option<i64> =
        sqlx::query_scalar("SELECT id FROM core_examples WHERE code = $1 AND retired_at IS NULL")
            .bind(&input.code)
            .fetch_optional(&mut *tx)
            .await?;
    if taken.is_some() {
        return Err(AppError::Conflict(format!(
            "範例編號 {} 已經有了，要改內容請按「修改」。",
            input.code
        )));
    }
    let example = insert_version(&mut tx, &input, teacher.id()).await?;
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
    lock_examples(&mut tx).await?;
    let current = sqlx::query_as::<_, CoreExample>(&format!(
        "SELECT {EXAMPLE_COLUMNS} FROM core_examples \
         WHERE code = $1 AND retired_at IS NULL FOR UPDATE"
    ))
    .bind(&code)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(current) = current else {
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
    let retired = sqlx::query(
        "UPDATE core_examples SET retired_at = now() WHERE id = $1 AND retired_at IS NULL",
    )
    .bind(current.id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if retired == 0 {
        return Err(AppError::Conflict(
            "這則範例剛被別人改過或停用了，請重新整理再試。".to_string(),
        ));
    }
    let example = insert_version(&mut tx, &input, teacher.id()).await?;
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
    lock_examples(&mut tx).await?;
    let retired = sqlx::query(
        "UPDATE core_examples SET retired_at = now() WHERE code = $1 AND retired_at IS NULL",
    )
    .bind(&code)
    .execute(&mut *tx)
    .await?
    .rows_affected();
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
    lock_examples(&mut tx).await?;
    let codes: Vec<&str> = rows.iter().map(|row| row.code.as_str()).collect();
    let existing: HashMap<String, CoreExample> = sqlx::query_as::<_, CoreExample>(&format!(
        "SELECT {EXAMPLE_COLUMNS} FROM core_examples \
         WHERE retired_at IS NULL AND code = ANY($1)"
    ))
    .bind(&codes)
    .fetch_all(&mut *tx)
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
                    insert_version(&mut tx, row, teacher.id()).await?;
                }
            }
            Some(current) if !row.same_as(current) => {
                updated += 1;
                if !query.dry_run {
                    let retired = sqlx::query(
                        "UPDATE core_examples SET retired_at = now() \
                         WHERE id = $1 AND retired_at IS NULL",
                    )
                    .bind(current.id)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
                    if retired == 0 {
                        return Err(AppError::Conflict(
                            "這則範例剛被別人改過或停用了，請重新整理再試。".to_string(),
                        ));
                    }
                    insert_version(&mut tx, row, teacher.id()).await?;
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
