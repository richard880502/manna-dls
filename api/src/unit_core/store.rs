//! Reads and writes of a unit's CoRe: its versions, focuses and responses, and the single
//! statements the routes run on them.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::postgres::PgQueryResult;
use sqlx::{PgPool, Postgres, Transaction};

use super::examples::{CoreExample, EXAMPLE_COLUMNS};
use super::questions::QUESTION_IDS;
use super::rules::{normalize_cell, DraftRequest};
use crate::error::{AppError, AppResult};

#[derive(Debug, Serialize, Clone)]
pub struct CoreResponseOut {
    pub answer: String,
    pub status: String,
    pub content_source: String,
    pub updated_at: Option<DateTime<Utc>>,
}

impl Default for CoreResponseOut {
    fn default() -> Self {
        Self {
            answer: String::new(),
            status: "blank".into(),
            content_source: "self".into(),
            updated_at: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CoreFocusOut {
    pub id: i64,
    pub position: i32,
    pub big_idea: String,
    pub responses: BTreeMap<String, CoreResponseOut>,
}

#[derive(Debug, Serialize)]
pub struct CoreVersionOut {
    pub id: i64,
    pub unit_id: i64,
    pub phase: String,
    pub version_no: i32,
    pub completed_at: Option<DateTime<Utc>>,
    pub saw_ai_assist: bool,
    pub focuses: Vec<CoreFocusOut>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct VersionRow {
    pub id: i64,
    unit_id: i64,
    phase: String,
    version_no: i32,
    completed_at: Option<DateTime<Utc>>,
    saw_ai_assist: bool,
}

#[derive(Debug, sqlx::FromRow)]
struct FocusRow {
    id: i64,
    position: i32,
    big_idea: String,
}

#[derive(Debug, sqlx::FromRow)]
pub struct ResponseRow {
    core_focus_id: i64,
    question_id: String,
    answer: String,
    status: String,
    content_source: String,
    updated_at: DateTime<Utc>,
}

/// The unit's latest pre-unit CoRe version: the highest `version_no` with `phase = 'pre'`.
///
/// Other queries repeat this rule as a subquery on purpose, because they aggregate over many
/// units in one statement and a call per unit would be N+1: `unit_store.rs` (`core_filled`, two
/// subqueries), `home.rs`, `notifications.rs`, `unit_core/mod.rs`, `unit_core/revision.rs` (the
/// completed version) and `unit_core/follow_ups.rs` (only checks a focus is in a pre version).
async fn latest_pre(db: &PgPool, unit_id: i64) -> sqlx::Result<Option<VersionRow>> {
    sqlx::query_as(
        "SELECT id, unit_id, phase, version_no, completed_at, saw_ai_assist
           FROM core_versions WHERE unit_id = $1 AND phase = 'pre'
          ORDER BY version_no DESC LIMIT 1",
    )
    .bind(unit_id)
    .fetch_optional(db)
    .await
}

/// The unit's latest pre-unit version, creating an empty version 1 on first access.
pub async fn ensure_pre(db: &PgPool, unit_id: i64) -> AppResult<VersionRow> {
    if let Some(v) = latest_pre(db, unit_id).await? {
        return Ok(v);
    }
    sqlx::query(
        "INSERT INTO core_versions (unit_id, phase, version_no) VALUES ($1, 'pre', 1)
         ON CONFLICT (unit_id, phase, version_no) DO NOTHING",
    )
    .bind(unit_id)
    .execute(db)
    .await?;
    latest_pre(db, unit_id)
        .await?
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("core version not created")))
}

async fn focus_rows(db: &PgPool, version_id: i64) -> sqlx::Result<Vec<FocusRow>> {
    sqlx::query_as(
        "SELECT id, position, big_idea FROM core_focuses
          WHERE core_version_id = $1 AND deleted_at IS NULL
          ORDER BY position, id",
    )
    .bind(version_id)
    .fetch_all(db)
    .await
}

pub async fn response_rows(db: &PgPool, focus_ids: &[i64]) -> sqlx::Result<Vec<ResponseRow>> {
    sqlx::query_as(
        "SELECT core_focus_id, question_id, answer, status, content_source, updated_at
           FROM core_responses WHERE core_focus_id = ANY($1)",
    )
    .bind(focus_ids)
    .fetch_all(db)
    .await
}

/// All eight questions for each focus, defaulting to blank.
pub fn responses_by_focus(
    rows: Vec<ResponseRow>,
) -> HashMap<i64, BTreeMap<String, CoreResponseOut>> {
    let mut map: HashMap<i64, BTreeMap<String, CoreResponseOut>> = HashMap::new();
    for r in rows {
        map.entry(r.core_focus_id).or_default().insert(
            r.question_id,
            CoreResponseOut {
                answer: r.answer,
                status: r.status,
                content_source: r.content_source,
                updated_at: Some(r.updated_at),
            },
        );
    }
    map
}

fn full_responses(
    mut partial: BTreeMap<String, CoreResponseOut>,
) -> BTreeMap<String, CoreResponseOut> {
    for q in QUESTION_IDS {
        partial.entry(q.to_string()).or_default();
    }
    partial
}

pub async fn load_version(db: &PgPool, v: VersionRow) -> AppResult<CoreVersionOut> {
    let focuses = focus_rows(db, v.id).await?;
    let ids: Vec<i64> = focuses.iter().map(|f| f.id).collect();
    let mut responses = responses_by_focus(response_rows(db, &ids).await?);
    Ok(CoreVersionOut {
        id: v.id,
        unit_id: v.unit_id,
        phase: v.phase,
        version_no: v.version_no,
        completed_at: v.completed_at,
        saw_ai_assist: v.saw_ai_assist,
        focuses: focuses
            .into_iter()
            .map(|f| CoreFocusOut {
                responses: full_responses(responses.remove(&f.id).unwrap_or_default()),
                id: f.id,
                position: f.position,
                big_idea: f.big_idea,
            })
            .collect(),
    })
}

/// Saves a draft into one version (pre or post): locks it, soft-deletes the focuses the request
/// leaves out and upserts the rest with a revision row per changed cell.
pub async fn write_draft(
    tx: &mut Transaction<'_, Postgres>,
    version_id: i64,
    req: &DraftRequest,
) -> AppResult<()> {
    sqlx::query("SELECT id FROM core_versions WHERE id = $1 FOR UPDATE")
        .bind(version_id)
        .execute(&mut **tx)
        .await?;
    let active: HashSet<i64> = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM core_focuses WHERE core_version_id = $1 AND deleted_at IS NULL",
    )
    .bind(version_id)
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .collect();
    let keep: Vec<i64> = req.focuses.iter().filter_map(|f| f.id).collect();
    if let Some(bad) = keep.iter().find(|id| !active.contains(id)) {
        return Err(AppError::bad_request(format!(
            "重要概念 {bad} 不屬於這個單元的 CoRe。"
        )));
    }
    // Focuses missing from the request are removed (soft delete).
    sqlx::query(
        "UPDATE core_focuses SET deleted_at = now()
          WHERE core_version_id = $1 AND deleted_at IS NULL AND NOT (id = ANY($2))",
    )
    .bind(version_id)
    .bind(&keep)
    .execute(&mut **tx)
    .await?;

    for f in &req.focuses {
        let focus_id: i64 = match f.id {
            Some(id) => {
                sqlx::query("UPDATE core_focuses SET position = $2, big_idea = $3 WHERE id = $1")
                    .bind(id)
                    .bind(f.position)
                    .bind(&f.big_idea)
                    .execute(&mut **tx)
                    .await?;
                id
            }
            None => {
                sqlx::query_scalar(
                    "INSERT INTO core_focuses (core_version_id, position, big_idea)
                     VALUES ($1, $2, $3) RETURNING id",
                )
                .bind(version_id)
                .bind(f.position)
                .bind(&f.big_idea)
                .fetch_one(&mut **tx)
                .await?
            }
        };
        let existing: HashMap<String, (String, String, String)> =
            sqlx::query_as::<_, (String, String, String, String)>(
                "SELECT question_id, answer, status, content_source
                   FROM core_responses WHERE core_focus_id = $1",
            )
            .bind(focus_id)
            .fetch_all(&mut **tx)
            .await?
            .into_iter()
            .map(|(q, a, s, c)| (q, (a, s, c)))
            .collect();

        let mut qids: Vec<&String> = f.responses.keys().collect();
        qids.sort();
        for qid in qids {
            let r = &f.responses[qid];
            let (answer, status) = normalize_cell(&r.answer, &r.status);
            let new = (answer, status.to_string(), r.content_source.clone());
            match existing.get(qid.as_str()) {
                Some(old) if *old == new => continue,
                None if new.1 == "blank" && new.2 == "self" => continue,
                _ => {}
            }
            let response_id: i64 = sqlx::query_scalar(
                "INSERT INTO core_responses (core_focus_id, question_id, answer, status, content_source)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (core_focus_id, question_id) DO UPDATE
                   SET answer = EXCLUDED.answer, status = EXCLUDED.status,
                       content_source = EXCLUDED.content_source, updated_at = now()
                 RETURNING id",
            )
            .bind(focus_id)
            .bind(qid)
            .bind(&new.0)
            .bind(&new.1)
            .bind(&new.2)
            .fetch_one(&mut **tx)
            .await?;
            // Every change is kept (spec §3: content is versioned, never overwritten).
            sqlx::query(
                "INSERT INTO core_response_revisions (core_response_id, answer, status, content_source)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(response_id)
            .bind(&new.0)
            .bind(&new.1)
            .bind(&new.2)
            .execute(&mut **tx)
            .await?;
        }
    }
    Ok(())
}

pub async fn mark_completed(db: &PgPool, version_id: i64) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE core_versions SET completed_at = COALESCE(completed_at, now()) WHERE id = $1",
    )
    .bind(version_id)
    .execute(db)
    .await
}

pub async fn version_row(db: &PgPool, version_id: i64) -> sqlx::Result<VersionRow> {
    sqlx::query_as(
        "SELECT id, unit_id, phase, version_no, completed_at, saw_ai_assist
           FROM core_versions WHERE id = $1",
    )
    .bind(version_id)
    .fetch_one(db)
    .await
}

pub async fn lock_unit(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: i64,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query("SELECT id FROM units WHERE id = $1 FOR UPDATE")
        .bind(unit_id)
        .execute(&mut **tx)
        .await
}

pub async fn unit_type(db: &PgPool, unit_id: i64) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar::<_, Option<String>>("SELECT unit_type FROM units WHERE id = $1")
        .bind(unit_id)
        .fetch_one(db)
        .await
}

pub async fn active_examples(db: &PgPool) -> sqlx::Result<Vec<CoreExample>> {
    let sql = format!("SELECT {EXAMPLE_COLUMNS} FROM core_examples WHERE retired_at IS NULL");
    sqlx::query_as(&sql).fetch_all(db).await
}

/// The focus id when it belongs to this unit and has not been removed.
pub async fn focus_in_unit(db: &PgPool, focus_id: i64, unit_id: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT f.id FROM core_focuses f
          JOIN core_versions v ON v.id = f.core_version_id
         WHERE f.id = $1 AND v.unit_id = $2 AND f.deleted_at IS NULL",
    )
    .bind(focus_id)
    .bind(unit_id)
    .fetch_optional(db)
    .await
}

pub async fn record_example_view(
    db: &PgPool,
    teacher_id: i64,
    unit_id: i64,
    focus_id: Option<i64>,
    question_id: &str,
    unit_type: Option<&str>,
    example_id: i64,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "INSERT INTO core_example_views
               (teacher_id, unit_id, core_focus_id, question_id, unit_type, core_example_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(teacher_id)
    .bind(unit_id)
    .bind(focus_id)
    .bind(question_id)
    .bind(unit_type)
    .bind(example_id)
    .execute(db)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_responses_has_eight_entries() {
        let r = full_responses(BTreeMap::new());
        assert_eq!(r.len(), 8);
        assert_eq!(r["Q1"].status, "blank");
    }
}
