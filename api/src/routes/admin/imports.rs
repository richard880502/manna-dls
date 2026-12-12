//! Knowledge-base, vocabulary and teacher-case imports, status and demo retirement.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::audit::log_usage;
use crate::auth::{self, AuthTeacher, Capability};
use crate::error::{ApiQuery, AppError, AppResult};
use crate::AppState;

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::kb_import::apply::{self as store, ExistingItem, ExistingWord, ImportCounts};
use crate::kb_import::*;
use axum::body::Bytes;
#[derive(Debug, Default, Deserialize)]
pub struct ImportQuery {
    /// `true`: validate and count only; nothing is written.
    #[serde(default)]
    pub dry_run: bool,
}

fn import_response(
    rows: usize,
    counts: ImportCounts,
    by: (&str, BTreeMap<String, usize>),
    sha: &str,
    dry_run: bool,
    batch_id: Option<i64>,
) -> Json<Value> {
    Json(json!({
        "dry_run": dry_run,
        // Kept from Phase 1: rows accepted from the file (0 for a dry run).
        "imported": if dry_run { 0 } else { rows },
        "rows": rows,
        "inserted": counts.inserted,
        "updated": counts.updated,
        "unchanged": counts.unchanged,
        by.0: by.1,
        "sha256": sha,
        "batch_id": batch_id,
    }))
}

/// Imports knowledge items (curriculum items included). Idempotent: a row identical to the
/// latest active version of its item_code is left alone, a changed row becomes a new version
/// (older versions are retired), a new code is inserted. Rows absent from the file are not
/// touched. All-or-nothing; `?dry_run=true` only reports the counts.
pub async fn import_knowledge(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<ImportQuery>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::ManageKnowledge)?;
    let sha = auth::sha256_hex(&body);
    let rows = parse_knowledge_csv(&body).map_err(AppError::BadRequest)?;
    let mut by_track: BTreeMap<String, usize> = BTreeMap::new();
    for r in &rows {
        *by_track.entry(r.school_track.clone()).or_default() += 1;
    }

    let mut tx = state.db.begin().await?;
    store::lock_import(&mut tx, "knowledge").await?;
    let codes: Vec<&str> = rows.iter().map(|r| r.item_code.as_str()).collect();
    let existing = store::existing_items(&mut tx, &codes).await?;
    let existing: HashMap<&str, &ExistingItem> =
        existing.iter().map(|e| (e.item_code.as_str(), e)).collect();

    let mut counts = ImportCounts::default();
    let mut todo: Vec<(&KnowledgeRow, i32)> = Vec::new();
    for r in &rows {
        match existing.get(r.item_code.as_str()) {
            Some(e) if e.same_as(r) => counts.unchanged += 1,
            Some(e) => {
                counts.updated += 1;
                todo.push((r, e.version + 1));
            }
            None => {
                counts.inserted += 1;
                todo.push((r, 1));
            }
        }
    }
    if q.dry_run {
        return Ok(import_response(
            rows.len(),
            counts,
            ("by_track", by_track),
            &sha,
            true,
            None,
        ));
    }

    let batch_id =
        store::open_batch(&mut tx, "knowledge", &sha, rows.len(), counts, teacher.id()).await?;
    store::apply_knowledge(&mut tx, todo, &sha, &teacher.0.research_id, batch_id).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        "knowledge_imported",
        json!({ "batch_id": batch_id, "sha256": sha, "rows": rows.len(),
                "inserted": counts.inserted, "updated": counts.updated,
                "unchanged": counts.unchanged }),
    )
    .await?;
    tx.commit().await?;
    // Embed the new rows in the background, after the commit: the import never waits for (or
    // fails because of) the embedding provider.
    if counts.changes() > 0 {
        crate::kb_embeddings::spawn_sync(&state, "import", Some(teacher.id()), false);
    }
    Ok(import_response(
        rows.len(),
        counts,
        ("by_track", by_track),
        &sha,
        false,
        batch_id,
    ))
}

/// Imports the vocabulary list (one row per matchable word form). Same idempotency rules as the
/// knowledge import, keyed by (list_version, word, headword, pos, kind, appendix_category).
pub async fn import_vocabulary(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<ImportQuery>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::ManageKnowledge)?;
    let sha = auth::sha256_hex(&body);
    let rows = parse_vocabulary_csv(&body).map_err(AppError::BadRequest)?;
    let mut by_level: BTreeMap<String, usize> = BTreeMap::new();
    for r in &rows {
        let key = r
            .level
            .map_or_else(|| "appendix".to_string(), |l| l.to_string());
        *by_level.entry(key).or_default() += 1;
    }

    let mut tx = state.db.begin().await?;
    store::lock_import(&mut tx, "vocabulary").await?;
    let versions: Vec<&str> = rows
        .iter()
        .map(|r| r.list_version.as_str())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let existing = store::existing_words(&mut tx, &versions).await?;
    let existing: HashMap<VocabularyKey, &ExistingWord> = existing
        .iter()
        .map(|e| {
            (
                (
                    e.list_version.clone(),
                    e.word.clone(),
                    e.headword.clone(),
                    e.pos.clone(),
                    e.kind.clone(),
                    e.appendix_category.clone(),
                ),
                e,
            )
        })
        .collect();

    let mut counts = ImportCounts::default();
    let mut retire: Vec<i64> = Vec::new();
    let mut todo: Vec<(&VocabularyRow, i32)> = Vec::new();
    for r in &rows {
        match existing.get(&r.key()) {
            Some(e) if e.same_as(r) => counts.unchanged += 1,
            Some(e) => {
                counts.updated += 1;
                retire.push(e.id);
                todo.push((r, e.version + 1));
            }
            None => {
                counts.inserted += 1;
                todo.push((r, 1));
            }
        }
    }
    if q.dry_run {
        return Ok(import_response(
            rows.len(),
            counts,
            ("by_level", by_level),
            &sha,
            true,
            None,
        ));
    }

    let batch_id = store::open_batch(
        &mut tx,
        "vocabulary",
        &sha,
        rows.len(),
        counts,
        teacher.id(),
    )
    .await?;
    store::apply_vocabulary(&mut tx, &retire, &todo, batch_id).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        "vocabulary_imported",
        json!({ "batch_id": batch_id, "sha256": sha, "rows": rows.len(),
                "inserted": counts.inserted, "updated": counts.updated,
                "unchanged": counts.unchanged }),
    )
    .await?;
    tx.commit().await?;
    // The only writer of the list: the next read sees the import.
    state.lexicon.clear();
    Ok(import_response(
        rows.len(),
        counts,
        ("by_level", by_level),
        &sha,
        false,
        batch_id,
    ))
}

// ---------------------------------------------------------------- knowledge-base status

/// What is currently active in the knowledge base and the vocabulary list.
pub async fn knowledge_summary(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::ManageKnowledge)?;
    let groups = store::knowledge_groups(&state.db).await?;
    let vocabulary = store::vocabulary_groups(&state.db).await?;
    let batches = store::recent_batches(&state.db).await?;
    let total = |demo: bool| -> i64 {
        groups
            .iter()
            .filter(|g| g.demo == demo)
            .map(|g| g.count)
            .sum()
    };
    Ok(Json(json!({
        "knowledge": {
            "active": total(false) + total(true),
            "real_active": total(false),
            "demo_active": total(true),
            "groups": groups,
        },
        "vocabulary": {
            "active_forms": vocabulary.iter().map(|v| v.forms).sum::<i64>(),
            "groups": vocabulary,
        },
        "recent_batches": batches,
    })))
}

/// Retires the seeded `DEMO-*` knowledge items (they are never deleted). Explicit and PI-only
/// rather than automatic: the demo set also holds grammar / vocabulary-teaching / SIOP notes
/// that the curriculum import does not replace, so importing curriculum items must not silently
/// change what plan suggestions can cite. Refused while no real item is active, which would
/// leave the knowledge base empty. `?dry_run=true` only reports the counts.
pub async fn retire_demo_knowledge(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<ImportQuery>,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::ManageKnowledge)?;
    let mut tx = state.db.begin().await?;
    store::lock_import(&mut tx, "knowledge").await?;
    let (demo, real) = store::active_by_category(&mut tx).await?;
    let demo_total: i64 = demo.iter().map(|(_, n)| n).sum();
    let real_total: i64 = real.iter().map(|(_, n)| n).sum();
    // Categories that will have no active item left once the demo items are retired.
    let emptied: Vec<&str> = demo
        .iter()
        .map(|(c, _)| c.as_str())
        .filter(|c| !real.iter().any(|(rc, _)| rc == c))
        .collect();
    let body = |retired: i64| {
        json!({
            "dry_run": q.dry_run,
            "demo_active": demo_total,
            "demo_by_category": demo.iter().cloned().collect::<BTreeMap<_, _>>(),
            "real_active": real_total,
            "categories_left_empty": emptied,
            "retired": retired,
        })
    };
    if q.dry_run {
        return Ok(Json(body(0)));
    }
    if real_total == 0 {
        return Err(AppError::Conflict(
            "知識庫還沒有正式條目；請先匯入正式條目，再停用示範條目。".into(),
        ));
    }
    let retired = store::retire_demo(&mut tx).await?;
    log_usage(
        &mut *tx,
        teacher.id(),
        "demo_knowledge_retired",
        json!({ "retired": retired,
                "by_category": demo.iter().cloned().collect::<BTreeMap<_, _>>() }),
    )
    .await?;
    let out = body(retired);
    tx.commit().await?;
    Ok(Json(out))
}

/// Imports teacher cases (upsert by case_code). `in_rag` is never set here: whether cases may
/// enter RAG awaits the PI's decision (BLUEPRINT §8).
pub async fn import_teacher_cases(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    body: Bytes,
) -> AppResult<Json<Value>> {
    teacher.require_pi()?;
    let sha = auth::sha256_hex(&body);
    let rows = parse_cases_csv(&body).map_err(AppError::BadRequest)?;
    let mut tx = state.db.begin().await?;
    store::apply_teacher_cases(&mut tx, &rows, &sha).await?;
    tx.commit().await?;
    Ok(Json(json!({ "imported": rows.len(), "sha256": sha })))
}
