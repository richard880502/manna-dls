//! Writes and reads behind the knowledge-base, vocabulary and teacher-case imports. The handlers
//! in `routes::admin::imports` keep the permission checks, the dry-run decision, the usage log,
//! the commit and the response; everything here takes the handler's open transaction (or the pool
//! for the read-only summary).

use sqlx::{PgPool, Postgres, Transaction};

use super::{CaseRow, KnowledgeRow, VocabularyRow};
use crate::error::AppResult;

/// What an import did (or, for a dry run, would do).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ImportCounts {
    pub inserted: usize,
    pub updated: usize,
    pub unchanged: usize,
}

impl ImportCounts {
    pub fn changes(&self) -> usize {
        self.inserted + self.updated
    }
}

/// Serializes imports of one kind and records the batch; `None` when nothing changes.
pub async fn open_batch(
    tx: &mut Transaction<'_, Postgres>,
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

pub async fn lock_import(tx: &mut Transaction<'_, Postgres>, kind: &str) -> AppResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("import:{kind}"))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct ExistingItem {
    pub item_code: String,
    pub version: i32,
    pub category: String,
    pub school_track: String,
    pub title: String,
    pub content: String,
    pub source_doc: String,
    pub source_version: String,
    pub source_page: String,
    pub source_sha256: String,
    pub official_code: String,
    pub item_kind: String,
    pub strand: String,
    pub strand_name: String,
    pub stage: String,
    pub subject: String,
    pub advanced: bool,
    pub recurring: bool,
    pub retired_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl ExistingItem {
    pub fn same_as(&self, r: &KnowledgeRow) -> bool {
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

#[derive(sqlx::FromRow)]
pub struct ExistingWord {
    pub id: i64,
    pub list_version: String,
    pub word: String,
    pub headword: String,
    pub pos: String,
    pub kind: String,
    pub level: Option<i16>,
    pub appendix_category: String,
    pub source_doc: String,
    pub source_page: String,
    pub source_sha256: String,
    pub version: i32,
    pub retired_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl ExistingWord {
    pub fn same_as(&self, r: &VocabularyRow) -> bool {
        self.retired_at.is_none()
            && self.level == r.level
            && self.source_doc == r.source_doc
            && self.source_page == r.source_page
            && self.source_sha256.eq_ignore_ascii_case(&r.source_sha256)
    }
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct KnowledgeGroup {
    pub school_track: String,
    pub category: String,
    pub item_kind: String,
    pub demo: bool,
    pub count: i64,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct VocabularyGroup {
    pub list_version: String,
    pub level: Option<i16>,
    pub forms: i64,
    pub entries: i64,
}

#[derive(serde::Serialize, sqlx::FromRow)]
pub struct BatchRow {
    pub id: i64,
    pub kind: String,
    pub file_sha256: String,
    pub row_count: i32,
    pub inserted: i32,
    pub updated: i32,
    pub unchanged: i32,
    pub imported_by: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn existing_items(
    tx: &mut Transaction<'_, Postgres>,
    codes: &[&str],
) -> sqlx::Result<Vec<ExistingItem>> {
    sqlx::query_as(
        "SELECT DISTINCT ON (item_code)
                item_code, version, category, school_track, title, content, source_doc,
                source_version, source_page, source_sha256, official_code, item_kind, strand,
                strand_name, stage, subject, advanced, recurring, retired_at
           FROM knowledge_items WHERE item_code = ANY($1)
          ORDER BY item_code, version DESC",
    )
    .bind(codes)
    .fetch_all(&mut **tx)
    .await
}

pub async fn apply_knowledge(
    tx: &mut Transaction<'_, Postgres>,
    todo: Vec<(&KnowledgeRow, i32)>,
    sha: &str,
    approved_by: &str,
    batch_id: Option<i64>,
) -> sqlx::Result<()> {
    let changed: Vec<&str> = todo.iter().map(|(r, _)| r.item_code.as_str()).collect();
    sqlx::query(
        "UPDATE knowledge_items SET retired_at = now()
          WHERE item_code = ANY($1) AND retired_at IS NULL",
    )
    .bind(&changed)
    .execute(&mut **tx)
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
            sha.to_owned()
        } else {
            r.source_sha256.to_ascii_lowercase()
        })
        .bind(approved_by)
        .bind(&r.official_code)
        .bind(&r.item_kind)
        .bind(&r.strand)
        .bind(&r.strand_name)
        .bind(&r.stage)
        .bind(&r.subject)
        .bind(r.advanced)
        .bind(r.recurring)
        .bind(batch_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn existing_words(
    tx: &mut Transaction<'_, Postgres>,
    versions: &[&str],
) -> sqlx::Result<Vec<ExistingWord>> {
    sqlx::query_as(
        "SELECT DISTINCT ON (list_version, word, headword, pos, kind, appendix_category)
                id, list_version, word, headword, pos, kind, level, appendix_category,
                source_doc, source_page, source_sha256, version, retired_at
           FROM vocabulary_items WHERE list_version = ANY($1)
          ORDER BY list_version, word, headword, pos, kind, appendix_category, version DESC",
    )
    .bind(versions)
    .fetch_all(&mut **tx)
    .await
}

pub async fn apply_vocabulary(
    tx: &mut Transaction<'_, Postgres>,
    retire: &[i64],
    todo: &[(&VocabularyRow, i32)],
    batch_id: Option<i64>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE vocabulary_items SET retired_at = now() WHERE id = ANY($1) AND retired_at IS NULL",
    )
    .bind(retire)
    .execute(&mut **tx)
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
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn knowledge_groups(db: &PgPool) -> sqlx::Result<Vec<KnowledgeGroup>> {
    sqlx::query_as(
        "SELECT school_track, category, item_kind, item_code LIKE 'DEMO-%' AS demo,
                COUNT(*) AS count
           FROM knowledge_items WHERE retired_at IS NULL
          GROUP BY 1, 2, 3, 4 ORDER BY 4, 1, 2, 3",
    )
    .fetch_all(db)
    .await
}

pub async fn vocabulary_groups(db: &PgPool) -> sqlx::Result<Vec<VocabularyGroup>> {
    sqlx::query_as(
        "SELECT list_version, level, COUNT(*) AS forms,
                COUNT(DISTINCT headword) AS entries
           FROM vocabulary_items WHERE retired_at IS NULL
          GROUP BY 1, 2 ORDER BY 1, 2 NULLS LAST",
    )
    .fetch_all(db)
    .await
}

pub async fn recent_batches(db: &PgPool) -> sqlx::Result<Vec<BatchRow>> {
    sqlx::query_as(
        "SELECT b.id, b.kind, b.file_sha256, b.row_count, b.inserted, b.updated, b.unchanged,
                t.research_id AS imported_by, b.created_at
           FROM import_batches b LEFT JOIN teachers t ON t.id = b.imported_by
          ORDER BY b.id DESC LIMIT 10",
    )
    .fetch_all(db)
    .await
}

pub async fn active_by_category(
    tx: &mut Transaction<'_, Postgres>,
) -> sqlx::Result<(Vec<(String, i64)>, Vec<(String, i64)>)> {
    let demo: Vec<(String, i64)> = sqlx::query_as(
        "SELECT category, COUNT(*) FROM knowledge_items
          WHERE retired_at IS NULL AND item_code LIKE 'DEMO-%' GROUP BY 1 ORDER BY 1",
    )
    .fetch_all(&mut **tx)
    .await?;
    let real: Vec<(String, i64)> = sqlx::query_as(
        "SELECT category, COUNT(*) FROM knowledge_items
          WHERE retired_at IS NULL AND item_code NOT LIKE 'DEMO-%' GROUP BY 1 ORDER BY 1",
    )
    .fetch_all(&mut **tx)
    .await?;
    Ok((demo, real))
}

pub async fn retire_demo(tx: &mut Transaction<'_, Postgres>) -> sqlx::Result<i64> {
    Ok(sqlx::query(
        "UPDATE knowledge_items SET retired_at = now()
          WHERE retired_at IS NULL AND item_code LIKE 'DEMO-%'",
    )
    .execute(&mut **tx)
    .await?
    .rows_affected() as i64)
}

pub async fn apply_teacher_cases(
    tx: &mut Transaction<'_, Postgres>,
    rows: &[CaseRow],
    sha: &str,
) -> sqlx::Result<()> {
    for r in rows {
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
        .bind(sha)
        .bind(r.approved)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}
