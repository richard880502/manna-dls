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

use crate::kb_import::*;
use axum::body::Bytes;
#[derive(sqlx::FromRow)]
struct ExistingItem {
    item_code: String,
    version: i32,
    category: String,
    school_track: String,
    title: String,
    content: String,
    source_doc: String,
    source_version: String,
    source_page: String,
    source_sha256: String,
    official_code: String,
    item_kind: String,
    strand: String,
    strand_name: String,
    stage: String,
    subject: String,
    advanced: bool,
    recurring: bool,
    retired_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl ExistingItem {
    fn same_as(&self, r: &KnowledgeRow) -> bool {
        self.retired_at.is_none()
            && self.category == r.category
            && self.school_track == r.school_track
            && self.title == r.title
            && self.content == r.content
            && self.source_doc == r.source_doc
            && self.source_version == r.source_version
            && self.source_page == r.source_page
            && self.official_code == r.official_code
            && self.item_kind == r.item_kind
            && self.strand == r.strand
            && self.strand_name == r.strand_name
            && self.stage == r.stage
            && self.subject == r.subject
            && self.advanced == r.advanced
            && self.recurring == r.recurring
            // Without a source_sha256 column the stored hash is the CSV's own, which changes
            // with any edit to the file and so says nothing about this row.
            && (r.source_sha256.is_empty()
                || self.source_sha256.eq_ignore_ascii_case(&r.source_sha256))
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct ImportQuery {
    /// `true`: validate and count only; nothing is written.
    #[serde(default)]
    pub dry_run: bool,
}

/// What an import did (or, for a dry run, would do).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ImportCounts {
    pub inserted: usize,
    pub updated: usize,
    pub unchanged: usize,
}

impl ImportCounts {
    fn changes(&self) -> usize {
        self.inserted + self.updated
    }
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

/// Serializes imports of one kind and records the batch; `None` when nothing changes.
async fn open_batch(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    kind: &str,
    sha: &str,
    rows: usize,
    counts: ImportCounts,
    teacher_id: i64,
) -> AppResult<Option<i64>> {
    if counts.changes() == 0 {
        return Ok(None);
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO import_batches
           (kind, file_sha256, row_count, inserted, updated, unchanged, imported_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(kind)
    .bind(sha)
    .bind(rows as i32)
    .bind(counts.inserted as i32)
    .bind(counts.updated as i32)
    .bind(counts.unchanged as i32)
    .bind(teacher_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(Some(id))
}

async fn lock_import(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, kind: &str) -> AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("import:{kind}"))
        .execute(&mut **tx)
        .await?;
    Ok(())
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
    lock_import(&mut tx, "knowledge").await?;
    let codes: Vec<&str> = rows.iter().map(|r| r.item_code.as_str()).collect();
    let existing: Vec<ExistingItem> = sqlx::query_as(
        "SELECT DISTINCT ON (item_code)
                item_code, version, category, school_track, title, content, source_doc,
                source_version, source_page, source_sha256, official_code, item_kind, strand,
                strand_name, stage, subject, advanced, recurring, retired_at
           FROM knowledge_items WHERE item_code = ANY($1)
          ORDER BY item_code, version DESC",
    )
    .bind(&codes)
    .fetch_all(&mut *tx)
    .await?;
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

    let batch_id = open_batch(&mut tx, "knowledge", &sha, rows.len(), counts, teacher.id()).await?;
    let changed: Vec<&str> = todo.iter().map(|(r, _)| r.item_code.as_str()).collect();
    sqlx::query(
        "UPDATE knowledge_items SET retired_at = now()
          WHERE item_code = ANY($1) AND retired_at IS NULL",
    )
    .bind(&changed)
    .execute(&mut *tx)
    .await?;
    for (r, version) in todo {
        sqlx::query(
            "INSERT INTO knowledge_items
               (item_code, version, category, school_track, title, content, source_doc,
                source_version, source_page, source_sha256, approved_by, approved_at,
                official_code, item_kind, strand, strand_name, stage, subject, advanced,
                recurring, import_batch_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now(),
                     $12, $13, $14, $15, $16, $17, $18, $19, $20)",
        )
        .bind(&r.item_code)
        .bind(version)
        .bind(&r.category)
        .bind(&r.school_track)
        .bind(&r.title)
        .bind(&r.content)
        .bind(&r.source_doc)
        .bind(&r.source_version)
        .bind(&r.source_page)
        .bind(if r.source_sha256.is_empty() {
            sha.clone()
        } else {
            r.source_sha256.to_ascii_lowercase()
        })
        .bind(&teacher.0.research_id)
        .bind(&r.official_code)
        .bind(&r.item_kind)
        .bind(&r.strand)
        .bind(&r.strand_name)
        .bind(&r.stage)
        .bind(&r.subject)
        .bind(r.advanced)
        .bind(r.recurring)
        .bind(batch_id)
        .execute(&mut *tx)
        .await?;
    }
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

#[derive(sqlx::FromRow)]
struct ExistingWord {
    id: i64,
    list_version: String,
    word: String,
    headword: String,
    pos: String,
    kind: String,
    level: Option<i16>,
    appendix_category: String,
    source_doc: String,
    source_page: String,
    source_sha256: String,
    version: i32,
    retired_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl ExistingWord {
    fn same_as(&self, r: &VocabularyRow) -> bool {
        self.retired_at.is_none()
            && self.level == r.level
            && self.source_doc == r.source_doc
            && self.source_page == r.source_page
            && self.source_sha256.eq_ignore_ascii_case(&r.source_sha256)
    }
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
    lock_import(&mut tx, "vocabulary").await?;
    let versions: Vec<&str> = rows
        .iter()
        .map(|r| r.list_version.as_str())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let existing: Vec<ExistingWord> = sqlx::query_as(
        "SELECT DISTINCT ON (list_version, word, headword, pos, kind, appendix_category)
                id, list_version, word, headword, pos, kind, level, appendix_category,
                source_doc, source_page, source_sha256, version, retired_at
           FROM vocabulary_items WHERE list_version = ANY($1)
          ORDER BY list_version, word, headword, pos, kind, appendix_category, version DESC",
    )
    .bind(&versions)
    .fetch_all(&mut *tx)
    .await?;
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

    let batch_id = open_batch(
        &mut tx,
        "vocabulary",
        &sha,
        rows.len(),
        counts,
        teacher.id(),
    )
    .await?;
    sqlx::query(
        "UPDATE vocabulary_items SET retired_at = now() WHERE id = ANY($1) AND retired_at IS NULL",
    )
    .bind(&retire)
    .execute(&mut *tx)
    .await?;
    // One statement per chunk: the list has several thousand rows.
    for chunk in todo.chunks(1000) {
        let col = |f: fn(&VocabularyRow) -> &str| -> Vec<&str> {
            chunk.iter().map(|(r, _)| f(r)).collect()
        };
        sqlx::query(
            "INSERT INTO vocabulary_items
               (word, headword, level, pos, kind, appendix_category, list_version, source_doc,
                source_page, source_sha256, version, import_batch_id)
             SELECT u.word, u.headword, u.level, u.pos, u.kind, u.appendix_category,
                    u.list_version, u.source_doc, u.source_page, lower(u.source_sha256),
                    u.version, $12
               FROM UNNEST($1::text[], $2::text[], $3::smallint[], $4::text[], $5::text[],
                           $6::text[], $7::text[], $8::text[], $9::text[], $10::text[],
                           $11::int[])
                    AS u(word, headword, level, pos, kind, appendix_category, list_version,
                         source_doc, source_page, source_sha256, version)",
        )
        .bind(col(|r| &r.word))
        .bind(col(|r| &r.headword))
        .bind(chunk.iter().map(|(r, _)| r.level).collect::<Vec<_>>())
        .bind(col(|r| &r.pos))
        .bind(col(|r| &r.kind))
        .bind(col(|r| &r.appendix_category))
        .bind(col(|r| &r.list_version))
        .bind(col(|r| &r.source_doc))
        .bind(col(|r| &r.source_page))
        .bind(col(|r| &r.source_sha256))
        .bind(chunk.iter().map(|(_, v)| *v).collect::<Vec<_>>())
        .bind(batch_id)
        .execute(&mut *tx)
        .await?;
    }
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

#[derive(serde::Serialize, sqlx::FromRow)]
struct KnowledgeGroup {
    school_track: String,
    category: String,
    item_kind: String,
    demo: bool,
    count: i64,
}

#[derive(serde::Serialize, sqlx::FromRow)]
struct VocabularyGroup {
    list_version: String,
    level: Option<i16>,
    forms: i64,
    entries: i64,
}

#[derive(serde::Serialize, sqlx::FromRow)]
struct BatchRow {
    id: i64,
    kind: String,
    file_sha256: String,
    row_count: i32,
    inserted: i32,
    updated: i32,
    unchanged: i32,
    imported_by: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
}

/// What is currently active in the knowledge base and the vocabulary list.
pub async fn knowledge_summary(
    State(state): State<AppState>,
    teacher: AuthTeacher,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::ManageKnowledge)?;
    let groups: Vec<KnowledgeGroup> = sqlx::query_as(
        "SELECT school_track, category, item_kind, item_code LIKE 'DEMO-%' AS demo,
                COUNT(*) AS count
           FROM knowledge_items WHERE retired_at IS NULL
          GROUP BY 1, 2, 3, 4 ORDER BY 4, 1, 2, 3",
    )
    .fetch_all(&state.db)
    .await?;
    let vocabulary: Vec<VocabularyGroup> = sqlx::query_as(
        "SELECT list_version, level, COUNT(*) AS forms,
                COUNT(DISTINCT headword) AS entries
           FROM vocabulary_items WHERE retired_at IS NULL
          GROUP BY 1, 2 ORDER BY 1, 2 NULLS LAST",
    )
    .fetch_all(&state.db)
    .await?;
    let batches: Vec<BatchRow> = sqlx::query_as(
        "SELECT b.id, b.kind, b.file_sha256, b.row_count, b.inserted, b.updated, b.unchanged,
                t.research_id AS imported_by, b.created_at
           FROM import_batches b LEFT JOIN teachers t ON t.id = b.imported_by
          ORDER BY b.id DESC LIMIT 10",
    )
    .fetch_all(&state.db)
    .await?;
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
    lock_import(&mut tx, "knowledge").await?;
    let demo: Vec<(String, i64)> = sqlx::query_as(
        "SELECT category, COUNT(*) FROM knowledge_items
          WHERE retired_at IS NULL AND item_code LIKE 'DEMO-%' GROUP BY 1 ORDER BY 1",
    )
    .fetch_all(&mut *tx)
    .await?;
    let real: Vec<(String, i64)> = sqlx::query_as(
        "SELECT category, COUNT(*) FROM knowledge_items
          WHERE retired_at IS NULL AND item_code NOT LIKE 'DEMO-%' GROUP BY 1 ORDER BY 1",
    )
    .fetch_all(&mut *tx)
    .await?;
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
    let retired = sqlx::query(
        "UPDATE knowledge_items SET retired_at = now()
          WHERE retired_at IS NULL AND item_code LIKE 'DEMO-%'",
    )
    .execute(&mut *tx)
    .await?
    .rows_affected() as i64;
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
    for r in &rows {
        sqlx::query(
            "INSERT INTO teacher_cases
               (case_code, school_track, grade, topic, summary, details, source_sha256, approved)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (case_code) DO UPDATE
               SET school_track = EXCLUDED.school_track, grade = EXCLUDED.grade,
                   topic = EXCLUDED.topic, summary = EXCLUDED.summary, details = EXCLUDED.details,
                   source_sha256 = EXCLUDED.source_sha256, approved = EXCLUDED.approved",
        )
        .bind(&r.case_code)
        .bind(&r.school_track)
        .bind(&r.grade)
        .bind(&r.topic)
        .bind(&r.summary)
        .bind(&r.details)
        .bind(&sha)
        .bind(r.approved)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({ "imported": rows.len(), "sha256": sha })))
}
