//! Reading, creating, changing and deleting library materials.
//!
//! Unlike plans and SOP documents, materials are not append-only: a pasted text is edited in
//! place and a delete is a real delete (see [`delete`]). That is the point of this table.

use std::collections::HashMap;

use bytes::Bytes;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Transaction};

use super::catalog::{Placement, PURPOSE_MATERIAL, SCOPE_PERSONAL, SCOPE_PLATFORM};
use super::detect;
use super::extract::{self, Extracted, TextStatus};
use super::ocr::{self, MaterialOcr};
use super::{
    allowed_extensions_label, clean_filename, content_matches, file_type_for_name, FileType, Kind,
    MAX_PASTED_CHARS, MSG_MATERIAL_NOT_FOUND, MSG_NO_TEXT, TEACHER_MAX_MATERIALS,
    TEACHER_QUOTA_BYTES,
};
use crate::audit::log_usage;
use crate::auth::{sha256_hex, AuthTeacher, Capability};
use crate::error::{AppError, AppResult};
use crate::lesson_text::{assign_paragraph_ids, split_paragraphs, word_count, Paragraph};
use crate::sop::{
    namespace_paragraph_refs, scrub_material_evidence, SopContent, DELETED_MATERIAL_MARK,
};
use crate::validation::max_chars_400;
use crate::AppState;

/// The selected paragraphs are not (any longer) paragraphs of the material.
pub const MSG_BAD_SELECTION: &str = "選的段落不在這份教材裡。請重新選一次。";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct MaterialRow {
    pub id: i64,
    pub teacher_id: i64,
    pub kind: String,
    pub origin: String,
    pub title: String,
    pub source_note: String,
    pub url: Option<String>,
    pub filename: Option<String>,
    pub ext: Option<String>,
    pub content_type: Option<String>,
    pub size_bytes: i64,
    pub sha256: Option<String>,
    pub storage_key: Option<String>,
    pub text_status: String,
    pub text: String,
    pub text_truncated: bool,
    pub paragraphs: Json<Vec<Paragraph>>,
    pub paragraph_seq: i32,
    pub page_count: Option<i32>,
    pub revision: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Computed from `text` whenever it is written ([`detect::looks_like_worksheet`]); `None`
    /// only for rows written before migration 0016 (computed and stored on their first read).
    pub looks_like_worksheet: Option<bool>,
    /// `personal` (owner-only) or `platform` (every teacher reads it; ManageKnowledge writes it).
    pub scope: String,
    /// `material` or `worksheet_sample`.
    pub purpose: String,
    pub category: String,
    pub tags: Vec<String>,
    /// OCR (migration 0018, docs/API.md「Phase 2.10」): `file` | `ocr`.
    pub text_source: String,
    /// `none` | `queued` | `running` | `done` | `failed`
    pub ocr_status: String,
    pub ocr_done_pages: i32,
    pub ocr_total_pages: i32,
    pub ocr_error: Option<String>,
    /// When the current OCR run started (it also identifies the run).
    pub ocr_started_at: Option<DateTime<Utc>>,
    /// [`word_count`] of `text`, written with it; `None` only for rows written before migration
    /// 0066 (computed and stored on their first list read).
    pub word_count: Option<i32>,
    /// How many paragraphs there are (also when a list leaves `paragraphs` out).
    pub paragraph_count: i32,
}

pub const COLS: &str = "id, teacher_id, kind, origin, title, source_note, url, filename, ext,
    content_type, size_bytes, sha256, storage_key, text_status, text, text_truncated, paragraphs,
    paragraph_seq, page_count, revision, created_at, updated_at, looks_like_worksheet, scope,
    purpose, category, tags, text_source, ocr_status, ocr_done_pages, ocr_total_pages, ocr_error,
    ocr_started_at, word_count, jsonb_array_length(paragraphs) AS paragraph_count";

/// [`COLS`] for a list: the text only while something must still be computed from it, and no
/// paragraphs (a list shows their count only).
fn list_cols() -> String {
    COLS.replacen(
        " text,",
        " CASE WHEN word_count IS NULL OR looks_like_worksheet IS NULL THEN text ELSE '' END
          AS text,",
        1,
    )
    .replacen(" paragraphs,", " '[]'::jsonb AS paragraphs,", 1)
}

/// [`word_count`] as stored.
pub fn words(text: &str) -> i32 {
    i32::try_from(word_count(text)).unwrap_or(i32::MAX)
}

/// The material a SOP version works on: a library material as the SOP steps need it.
#[derive(Debug, Clone, Serialize)]
pub struct MaterialText {
    pub id: i64,
    /// The material's revision (+1 whenever its text changes).
    pub version_no: i32,
    pub kind: String,
    pub origin: String,
    pub title: String,
    pub source_note: String,
    pub url: Option<String>,
    pub filename: Option<String>,
    pub has_file: bool,
    /// `ready` | `no_text` | `failed` | `not_applicable`: only `ready` has paragraphs.
    pub text_status: String,
    pub text_truncated: bool,
    pub page_count: Option<i32>,
    pub text: String,
    pub paragraphs: Vec<Paragraph>,
    pub word_count: usize,
    pub created_at: DateTime<Utc>,
}

impl From<MaterialRow> for MaterialText {
    fn from(r: MaterialRow) -> Self {
        Self {
            id: r.id,
            version_no: r.revision,
            kind: r.kind,
            origin: r.origin,
            title: r.title,
            source_note: r.source_note,
            url: r.url,
            filename: r.filename,
            has_file: r.storage_key.is_some(),
            text_status: r.text_status,
            text_truncated: r.text_truncated,
            page_count: r.page_count,
            word_count: crate::lesson_text::word_count(&r.text),
            text: r.text,
            paragraphs: r.paragraphs.0,
            created_at: r.created_at,
        }
    }
}

impl MaterialText {
    /// 「name（N 段，M 字）」: never the text itself, since the label is stored with job results.
    pub fn label(&self) -> String {
        let name = if self.title.trim().is_empty() {
            "未命名教材"
        } else {
            self.title.trim()
        };
        format!(
            "{name}（{} 段，{} 字）",
            self.paragraphs.len(),
            self.word_count
        )
    }
}

/// A lesson that uses a material.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LessonUse {
    pub lesson_id: i64,
    pub lesson_title: String,
    pub unit_title: String,
}

/// A material without its text (the library list).
#[derive(Debug, Clone, Serialize)]
pub struct Material {
    pub id: i64,
    pub kind: String,
    pub origin: String,
    pub title: String,
    pub source_note: String,
    pub url: Option<String>,
    pub filename: Option<String>,
    pub content_type: Option<String>,
    pub size_bytes: i64,
    pub sha256: Option<String>,
    /// There is an original file to preview or download.
    pub has_file: bool,
    pub text_status: String,
    pub text_truncated: bool,
    pub page_count: Option<i32>,
    pub paragraph_count: usize,
    pub word_count: usize,
    /// +1 whenever the text changes (pasted text only).
    pub revision: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub lessons: Vec<LessonUse>,
    pub worksheet_count: i64,
    pub annotation_count: i64,
    /// The text looks like a worksheet rather than a lesson text (the page then offers
    /// 「照我的學習單做」). Deterministic: [`detect::looks_like_worksheet`].
    pub looks_like_worksheet: bool,
    /// `personal` or `platform` (教材參考／平台範本: read-only for teachers).
    pub scope: String,
    /// `material` or `worksheet_sample`.
    pub purpose: String,
    pub category: String,
    pub tags: Vec<String>,
    /// Text recognition of a scanned file (docs/API.md「Phase 2.10」).
    pub ocr: MaterialOcr,
    /// `file` (extracted from the file or pasted) | `ocr` (recognised by OCR).
    pub text_source: String,
}

/// A material with its text and paragraphs (the viewer).
#[derive(Debug, Clone, Serialize)]
pub struct MaterialDetail {
    #[serde(flatten)]
    pub material: Material,
    pub text: String,
    pub paragraphs: Vec<Paragraph>,
}

impl MaterialRow {
    /// Text has been extracted and split into paragraphs.
    pub fn has_paragraphs(&self) -> bool {
        self.text_status == "ready" && !self.paragraphs.0.is_empty()
    }

    /// Whether the text looks like a worksheet: the stored value, or computed now for a row
    /// written before it was stored.
    pub fn looks_like_worksheet(&self) -> bool {
        self.looks_like_worksheet
            .unwrap_or_else(|| detect::looks_like_worksheet(&self.text))
    }

    pub fn summary(
        &self,
        lessons: Vec<LessonUse>,
        worksheet_count: i64,
        annotation_count: i64,
    ) -> Material {
        Material {
            id: self.id,
            kind: self.kind.clone(),
            origin: self.origin.clone(),
            title: self.title.clone(),
            source_note: self.source_note.clone(),
            url: self.url.clone(),
            filename: self.filename.clone(),
            content_type: self.content_type.clone(),
            size_bytes: self.size_bytes,
            sha256: self.sha256.clone(),
            has_file: self.storage_key.is_some(),
            text_status: self.text_status.clone(),
            text_truncated: self.text_truncated,
            page_count: self.page_count,
            paragraph_count: usize::try_from(self.paragraph_count).unwrap_or(0),
            word_count: self.word_count.map_or_else(
                || word_count(&self.text),
                |n| usize::try_from(n).unwrap_or(0),
            ),
            revision: self.revision,
            created_at: self.created_at,
            updated_at: self.updated_at,
            lessons,
            worksheet_count,
            annotation_count,
            looks_like_worksheet: self.looks_like_worksheet(),
            scope: self.scope.clone(),
            purpose: self.purpose.clone(),
            category: self.category.clone(),
            tags: self.tags.clone(),
            ocr: MaterialOcr::of(self),
            text_source: self.text_source.clone(),
        }
    }

    pub fn is_platform(&self) -> bool {
        self.scope == SCOPE_PLATFORM
    }
}

// ---------------------------------------------------------------- reading

pub const MSG_NOT_FOUND: &str = "找不到這份教材。";
pub const MSG_PLATFORM_READ_ONLY: &str =
    "這是 Manna 知識庫的教材，只有計畫主持人或知識庫管理員可以修改或刪除。";

/// SQL condition (on `materials`, unqualified, `$2` = the teacher) for the rows a teacher may
/// read: her own personal rows and every platform row.
pub const READABLE_SQL: &str = "(scope = 'platform' OR (scope = 'personal' AND teacher_id = $2))";

/// One of the teacher's own personal materials; anything else (another teacher's, a platform
/// row) is a 404 (no existence leak). For what only the owner may do: link it to a lesson, the
/// SOP, the per-teacher quota.
pub async fn owned(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<MaterialRow> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM materials WHERE id = $1 AND teacher_id = $2 AND scope = '{SCOPE_PERSONAL}'"
    ))
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

/// A material the teacher may read and use: her own personal one or any platform one; another
/// teacher's personal material is a 404.
pub async fn readable(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<MaterialRow> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM materials WHERE id = $1 AND {READABLE_SQL}"
    ))
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

/// [`readable`] for a request that names the material: a missing one is the 400 a teacher can
/// act on; a database error stays a 500.
pub async fn readable_or_400(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<MaterialRow> {
    match readable(db, id, teacher_id).await {
        Err(AppError::NotFound(_)) => Err(AppError::bad_request(MSG_MATERIAL_NOT_FOUND)),
        other => other,
    }
}

/// A readable material that is not being read by OCR and has text to work with (409 / 400).
pub async fn usable_text(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<MaterialRow> {
    let row = readable_or_400(db, id, teacher_id).await?;
    ocr::check_idle(&row)?;
    if !row.has_paragraphs() {
        return Err(AppError::bad_request(MSG_NO_TEXT));
    }
    Ok(row)
}

/// How many of `ids` are paragraphs of the material; 400 unless all of them are.
pub fn check_selection(row: &MaterialRow, ids: &[String]) -> AppResult<usize> {
    let known = row
        .paragraphs
        .0
        .iter()
        .filter(|p| ids.contains(&p.id))
        .count();
    if known != ids.len() {
        return Err(AppError::bad_request(MSG_BAD_SELECTION));
    }
    Ok(known)
}

/// A material the teacher may change or delete: her own personal one, or a platform one when
/// she holds ManageKnowledge (403 otherwise). Another teacher's personal material is a 404.
pub async fn writable(db: &PgPool, id: i64, teacher: &AuthTeacher) -> AppResult<MaterialRow> {
    let row = readable(db, id, teacher.id()).await?;
    if row.is_platform() && !teacher.can(Capability::ManageKnowledge) {
        return Err(AppError::Forbidden(MSG_PLATFORM_READ_ONLY.into()));
    }
    Ok(row)
}

/// The platform row `id` (any purpose), for the admin endpoints; anything else is a 404.
pub async fn platform(db: &PgPool, id: i64) -> AppResult<MaterialRow> {
    sqlx::query_as(&format!(
        "SELECT {COLS} FROM materials WHERE id = $1 AND scope = '{SCOPE_PLATFORM}'"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found("找不到這份平台教材。"))
}

pub async fn by_id(db: &PgPool, id: i64) -> sqlx::Result<Option<MaterialRow>> {
    sqlx::query_as(&format!("SELECT {COLS} FROM materials WHERE id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

/// The viewer's lessons that use these materials (a platform material can be in many teachers'
/// lessons; each sees only her own).
async fn lesson_uses(
    db: &PgPool,
    material_ids: &[i64],
    viewer: i64,
) -> sqlx::Result<Vec<(i64, LessonUse)>> {
    #[derive(sqlx::FromRow)]
    struct Use {
        material_id: i64,
        lesson_id: i64,
        lesson_title: String,
        unit_title: String,
    }
    let rows: Vec<Use> = sqlx::query_as(
        "SELECT k.material_id, l.id AS lesson_id, l.title AS lesson_title, u.title AS unit_title
           FROM material_links k
           JOIN lessons l ON l.id = k.target_id AND l.deleted_at IS NULL
           JOIN units u ON u.id = l.unit_id AND u.deleted_at IS NULL
          WHERE k.target_kind = 'lesson' AND k.material_id = ANY($1) AND u.teacher_id = $2
          ORDER BY l.id",
    )
    .bind(material_ids)
    .bind(viewer)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.material_id,
                LessonUse {
                    lesson_id: r.lesson_id,
                    lesson_title: r.lesson_title,
                    unit_title: r.unit_title,
                },
            )
        })
        .collect())
}

async fn counts(
    db: &PgPool,
    sql: &str,
    material_ids: &[i64],
    viewer: i64,
) -> sqlx::Result<Vec<(i64, i64)>> {
    sqlx::query_as(sql)
        .bind(material_ids)
        .bind(viewer)
        .fetch_all(db)
        .await
}

/// Stores `looks_like_worksheet` and `word_count` for rows written before they existed
/// (computed from their text, which a list reads for those rows only).
async fn fill_derived(db: &PgPool, rows: &[MaterialRow]) -> sqlx::Result<()> {
    let mut ids = Vec::new();
    let mut flags = Vec::new();
    let mut counts = Vec::new();
    for r in rows
        .iter()
        .filter(|r| r.looks_like_worksheet.is_none() || r.word_count.is_none())
    {
        ids.push(r.id);
        flags.push(r.looks_like_worksheet());
        counts.push(r.word_count.unwrap_or_else(|| words(&r.text)));
    }
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE materials m
            SET looks_like_worksheet = COALESCE(m.looks_like_worksheet, x.flag),
                word_count = COALESCE(m.word_count, x.words)
           FROM UNNEST($1::BIGINT[], $2::BOOLEAN[], $3::INT[]) AS x(id, flag, words)
          WHERE m.id = x.id AND (m.looks_like_worksheet IS NULL OR m.word_count IS NULL)",
    )
    .bind(&ids)
    .bind(&flags)
    .bind(&counts)
    .execute(db)
    .await?;
    Ok(())
}

/// The list entries as `viewer` sees them: lessons, worksheet and annotation counts are her own
/// (a platform material is used and annotated by many teachers, each privately).
async fn summaries(db: &PgPool, rows: &[MaterialRow], viewer: i64) -> sqlx::Result<Vec<Material>> {
    fill_derived(db, rows).await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let uses = lesson_uses(db, &ids, viewer).await?;
    let worksheets = counts(
        db,
        "SELECT k.material_id, COUNT(*) FROM material_links k
           JOIN worksheets w ON w.id = k.target_id AND w.teacher_id = $2
          WHERE k.target_kind = 'worksheet' AND k.material_id = ANY($1) GROUP BY k.material_id",
        &ids,
        viewer,
    )
    .await?;
    let annotations = counts(
        db,
        "SELECT material_id, COUNT(*) FROM material_annotations
          WHERE material_id = ANY($1) AND teacher_id = $2 GROUP BY material_id",
        &ids,
        viewer,
    )
    .await?;
    let mut lessons: HashMap<i64, Vec<LessonUse>> = HashMap::new();
    for (m, u) in uses {
        lessons.entry(m).or_default().push(u);
    }
    let worksheets: HashMap<i64, i64> = worksheets.into_iter().collect();
    let annotations: HashMap<i64, i64> = annotations.into_iter().collect();
    Ok(rows
        .iter()
        .map(|row| {
            row.summary(
                lessons.remove(&row.id).unwrap_or_default(),
                worksheets.get(&row.id).copied().unwrap_or(0),
                annotations.get(&row.id).copied().unwrap_or(0),
            )
        })
        .collect())
}

/// The material with its text, as `viewer` sees it (her own lessons, worksheets and notes).
pub async fn detail(db: &PgPool, row: MaterialRow, viewer: i64) -> sqlx::Result<MaterialDetail> {
    let material = summaries(db, std::slice::from_ref(&row), viewer)
        .await?
        .pop()
        .expect("one row in, one summary out");
    Ok(MaterialDetail {
        material,
        text: row.text,
        paragraphs: row.paragraphs.0,
    })
}

/// The teacher's own (personal) materials, newest first. `purpose` keeps one purpose
/// (`material`: 我的教材, `worksheet_sample`: her samples); `None` keeps both. With `lesson_id`,
/// only those linked to that lesson. `orphaned` keeps only those no template uses: samples left
/// behind by templates deleted before a sample went with its template, and uploads that never
/// became a template.
pub async fn list(
    db: &PgPool,
    teacher_id: i64,
    lesson_id: Option<i64>,
    purpose: Option<&str>,
    orphaned: bool,
) -> sqlx::Result<Vec<Material>> {
    let rows: Vec<MaterialRow> = sqlx::query_as(&format!(
        "SELECT {} FROM materials m
          WHERE teacher_id = $1 AND scope = '{SCOPE_PERSONAL}'
            AND ($3::TEXT IS NULL OR purpose = $3)
            AND ($2::BIGINT IS NULL OR EXISTS (
                 SELECT 1 FROM material_links k
                  WHERE k.material_id = m.id AND k.target_kind = 'lesson' AND k.target_id = $2))
            AND (NOT $4 OR NOT EXISTS (
                 SELECT 1 FROM worksheet_templates t WHERE t.source_material_id = m.id))
          ORDER BY id DESC",
        list_cols()
    ))
    .bind(teacher_id)
    .bind(lesson_id)
    .bind(purpose)
    .bind(orphaned)
    .fetch_all(db)
    .await?;
    summaries(db, &rows, teacher_id).await
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Usage {
    pub used_bytes: i64,
    pub quota_bytes: i64,
    pub count: i64,
    pub max_count: i64,
}

/// The teacher's own (personal) materials against her quota. Platform rows she uploaded as an
/// admin do not count.
pub async fn usage(db: &PgPool, teacher_id: i64) -> sqlx::Result<Usage> {
    let (used, count): (i64, i64) = sqlx::query_as(&format!(
        "SELECT COALESCE(SUM(size_bytes) FILTER (WHERE storage_key IS NOT NULL), 0)::BIGINT,
                COUNT(*)
           FROM materials WHERE teacher_id = $1 AND scope = '{SCOPE_PERSONAL}'"
    ))
    .bind(teacher_id)
    .fetch_one(db)
    .await?;
    Ok(Usage {
        used_bytes: used,
        quota_bytes: TEACHER_QUOTA_BYTES as i64,
        count,
        max_count: TEACHER_MAX_MATERIALS,
    })
}

/// Bytes of all stored files of the platform library.
pub async fn platform_used_bytes(db: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar(&format!(
        "SELECT COALESCE(SUM(size_bytes) FILTER (WHERE storage_key IS NOT NULL), 0)::BIGINT
           FROM materials WHERE scope = '{SCOPE_PLATFORM}'"
    ))
    .fetch_one(db)
    .await
}

async fn check_count(db: &PgPool, teacher_id: i64) -> AppResult<Usage> {
    let usage = usage(db, teacher_id).await?;
    if usage.count >= TEACHER_MAX_MATERIALS {
        return Err(AppError::bad_request(format!(
            "教材庫最多 {TEACHER_MAX_MATERIALS} 份教材。請先刪除不再使用的教材。"
        )));
    }
    Ok(usage)
}

// ---------------------------------------------------------------- creating

pub fn check_meta(title: &str, source_note: &str) -> AppResult<()> {
    max_chars_400("教材標題", title, super::MAX_TITLE_CHARS)?;
    max_chars_400("來源說明", source_note, super::MAX_SOURCE_NOTE_CHARS)?;
    Ok(())
}

pub fn check_pasted(text: &str) -> AppResult<()> {
    max_chars_400("教材", text, MAX_PASTED_CHARS)?;
    Ok(())
}

/// Inserts a pasted-text material of the teacher's own library (我的教材). `previous` continues
/// another material's paragraph ids (a paragraph with the same text keeps its id), `None`
/// starts at `p1`.
pub async fn insert_text(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    text: &str,
    previous: Option<(&[Paragraph], i32)>,
) -> sqlx::Result<MaterialRow> {
    insert_text_placed(
        tx,
        teacher_id,
        title,
        source_note,
        text,
        previous,
        &Placement::personal(PURPOSE_MATERIAL),
    )
    .await
}

/// [`insert_text`] into any area.
pub async fn insert_text_placed(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    text: &str,
    previous: Option<(&[Paragraph], i32)>,
    placement: &Placement,
) -> sqlx::Result<MaterialRow> {
    let (prev, seq) = previous.unwrap_or((&[], 0));
    let (paragraphs, seq) = assign_paragraph_ids(prev, seq, split_paragraphs(text));
    let title = if title.trim().is_empty() {
        title_from_text(text)
    } else {
        title.to_string()
    };
    sqlx::query_as(&format!(
        "INSERT INTO materials (teacher_id, kind, origin, title, source_note, size_bytes, sha256,
                                text_status, text, paragraphs, paragraph_seq, looks_like_worksheet,
                                scope, purpose, category, tags, word_count)
         VALUES ($1, 'text', 'paste', $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
         RETURNING {COLS}"
    ))
    .bind(teacher_id)
    .bind(&title)
    .bind(source_note)
    .bind(text.len() as i64)
    .bind(sha256_hex(text))
    .bind(if paragraphs.is_empty() {
        TextStatus::NoText.as_str()
    } else {
        TextStatus::Ready.as_str()
    })
    .bind(text)
    .bind(Json(&paragraphs))
    .bind(seq)
    .bind(detect::looks_like_worksheet(text))
    .bind(placement.scope)
    .bind(placement.purpose)
    .bind(&placement.category)
    .bind(&placement.tags)
    .bind(words(text))
    .fetch_one(&mut **tx)
    .await
}

/// Remove footnote markers from a line so they don't bleed into a title.
///
/// Three kinds are stripped:
/// 1. 1–3 ASCII digits glued to a word of ≥3 lowercase letters when the digits
///    are followed by whitespace, punctuation, or end-of-line ("theory1" -> "theory").
///    Tokens like "COVID19", "B2B", "mp3", "2026", "Grade 10" are kept: the letters
///    before the digits are not three lowercase ones.
/// 2. Unicode superscript digits (¹²³⁴⁵⁶⁷⁸⁹⁰) anywhere.
/// 3. Bracketed numeric markers like "[1]", "[12]" together with a preceding
///    space.
fn without_footnote_marks(line: &str) -> String {
    const SUPERSCRIPTS: &str = "¹²³⁴⁵⁶⁷⁸⁹⁰";
    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < len {
        // Strip bracketed numeric markers (and the space before them).
        if chars[i] == '[' {
            let mut j = i + 1;
            while j < len && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < len && chars[j] == ']' {
                if out.ends_with(' ') && j + 1 < len && chars[j + 1].is_whitespace() {
                    out.pop();
                }
                i = j + 1;
                continue;
            }
        }
        if SUPERSCRIPTS.contains(chars[i]) {
            i += 1;
            continue;
        }
        // A run of letters, and the digits glued to its end.
        if chars[i].is_alphabetic() {
            let mut j = i;
            while j < len && chars[j].is_alphabetic() {
                j += 1;
            }
            let mut d = j;
            while d < len && chars[d].is_ascii_digit() {
                d += 1;
            }
            out.extend(&chars[i..j]);
            let marker = (1..=3).contains(&(d - j))
                && j - i >= 3
                && chars[i..j].iter().all(|c| c.is_lowercase())
                && (d >= len || !chars[d].is_alphanumeric());
            i = if marker { d } else { j };
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// A title for pasted text that came without one (「未命名教材」 told the teacher nothing
/// about which text it was).
///
/// The first non-empty line is chosen after stripping footnote markers
/// (trailing digit-glued markers, superscript digits, bracketed numbers)
/// so that a body sentence like "…theory1…" does not produce a title
/// with a stray footnote number glued to a word (issue #289).
///
/// A line of at most 80 characters (after stripping) is a heading and is
/// used whole. A longer line yields its first sentence (up to and
/// including the first '.', '!' or '?' followed by a space or end-of-line)
/// without the final punctuation, if that sentence fits in 80 characters.
/// Otherwise the line is cut at a word boundary to 60 characters and
/// "…" is appended.
pub fn title_from_text(text: &str) -> String {
    const MAX: usize = 60;
    const HEADING_MAX: usize = 80;

    let raw = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let line = without_footnote_marks(raw);

    if line.chars().count() <= HEADING_MAX {
        return line;
    }

    // Try the first sentence (up to and including the first sentence-ending
    // punctuation that is followed by a space or end-of-line).
    let mut sent_end: Option<usize> = None;
    for (ci, c) in line.char_indices() {
        if c == '.' || c == '!' || c == '?' {
            let next_byte = ci + c.len_utf8();
            if next_byte >= line.len() || line.as_bytes()[next_byte].is_ascii_whitespace() {
                sent_end = Some(next_byte);
                break;
            }
        }
    }

    if let Some(end) = sent_end {
        let sentence = &line[..end];
        if sentence.chars().count() <= HEADING_MAX {
            // Drop the final punctuation mark.
            return sentence.trim_end_matches(['.', '!', '?']).to_string();
        }
    }

    // Fall back: cut at a word boundary to MAX characters.
    let cut: String = line.chars().take(MAX).collect();
    let at = cut
        .rfind(' ')
        .filter(|&i| i >= MAX / 2)
        .unwrap_or(cut.len());
    format!("{}…", cut[..at].trim_end())
}

/// Pasted text into the teacher's own library (我的教材).
pub async fn create_text(
    db: &PgPool,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    text: &str,
) -> AppResult<MaterialRow> {
    create_text_placed(
        db,
        teacher_id,
        title,
        source_note,
        text,
        &Placement::personal(PURPOSE_MATERIAL),
    )
    .await
}

/// Pasted text into any area. The per-teacher count applies to personal rows only.
pub async fn create_text_placed(
    db: &PgPool,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    text: &str,
    placement: &Placement,
) -> AppResult<MaterialRow> {
    check_meta(title, source_note)?;
    check_pasted(text)?;
    if text.trim().is_empty() {
        return Err(AppError::bad_request("請貼上教材文字。"));
    }
    if !placement.is_platform() {
        check_count(db, teacher_id).await?;
    }
    let mut tx = db.begin().await?;
    let row = insert_text_placed(
        &mut tx,
        teacher_id,
        title,
        source_note,
        text,
        None,
        placement,
    )
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "material_created",
        json!({ "material_id": row.id, "kind": "text", "origin": "paste",
                "scope": row.scope, "purpose": row.purpose }),
    )
    .await?;
    tx.commit().await?;
    Ok(row)
}

/// A link the teacher wants to keep with the lesson. Only the address, a title and a note are
/// stored: nothing is fetched or copied from the site.
pub async fn create_link(
    db: &PgPool,
    teacher_id: i64,
    title: &str,
    source_note: &str,
    url: &str,
    purpose: &str,
) -> AppResult<MaterialRow> {
    check_meta(title, source_note)?;
    if !super::valid_link(url) {
        return Err(AppError::bad_request(
            "網址需以 http:// 或 https:// 開頭，且不能有空白。",
        ));
    }
    check_count(db, teacher_id).await?;
    let mut tx = db.begin().await?;
    let row: MaterialRow = sqlx::query_as(&format!(
        "INSERT INTO materials (teacher_id, kind, origin, title, source_note, url, text_status,
                                looks_like_worksheet, purpose, word_count)
         VALUES ($1, 'link', 'url', $2, $3, $4, 'not_applicable', FALSE, $5, 0)
         RETURNING {COLS}"
    ))
    .bind(teacher_id)
    .bind(title)
    .bind(source_note)
    .bind(url)
    .bind(purpose)
    .fetch_one(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "material_created",
        json!({ "material_id": row.id, "kind": "link", "origin": "url" }),
    )
    .await?;
    tx.commit().await?;
    Ok(row)
}

fn megabytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 10.0 || mb.fract() == 0.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

/// An uploaded file and what the uploader said about it.
pub struct Upload<'a> {
    pub filename: &'a str,
    /// Blank: the file name without its extension.
    pub title: &'a str,
    pub source_note: &'a str,
    pub data: Bytes,
}

/// Accepts every extraction result (the usual upload).
pub fn accept_any(_: Kind, _: &Extracted) -> AppResult<()> {
    Ok(())
}

/// What an upload became: a new row, or (a file the teacher already has in her library for the
/// same purpose) that row again.
#[derive(Debug, Clone)]
pub struct Uploaded {
    pub row: MaterialRow,
    /// The same file was already there: nothing was stored, `row` is the existing one.
    pub reused: bool,
}

/// Stores an uploaded file: type and size checks, quota (the teacher's for a personal row, the
/// platform library's for a platform row), SHA-256, text extraction, `accept` (a caller's check
/// of the extracted text, e.g. that a worksheet sample has text), then the object and the row.
/// Nothing is left behind when a step fails.
///
/// The same file again: in the teacher's own library for the same purpose it is not stored twice,
/// the existing row is returned (`reused`), so uploading a worksheet sample again simply reads it
/// again; for another purpose (a 教材 she now uploads as a sample, or the other way round) it is
/// stored as a new row. The platform library refuses a file it already has (409).
pub async fn create_upload(
    state: &AppState,
    teacher_id: i64,
    upload: Upload<'_>,
    placement: &Placement,
    accept: &(dyn Fn(Kind, &Extracted) -> AppResult<()> + Sync),
) -> AppResult<Uploaded> {
    let Upload {
        filename,
        title,
        source_note,
        data,
    } = upload;
    let storage = state.storage()?;
    let (filename, file_type) = validate_upload(filename, title, source_note, &data)?;
    let size = data.len() as u64;
    let db = &state.db;
    check_room(state, teacher_id, placement, size).await?;

    let (sha256, extracted) = {
        let data = data.clone();
        tokio::task::spawn_blocking(move || {
            let sha256 = sha256_hex(&data);
            // Not a document: `extract` answers `NotApplicable`.
            (sha256, extract::extract(file_type, &data))
        })
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("extraction task failed: {e}")))?
    };
    if let Some(row) = find_duplicate(db, teacher_id, placement, &sha256).await? {
        return Ok(Uploaded { row, reused: true });
    }
    accept(file_type.kind, &extracted)?;

    let text = extracted.text();
    let (mut paragraphs, seq) = assign_paragraph_ids(
        &[],
        0,
        extracted.blocks.iter().map(|b| b.text.clone()).collect(),
    );
    for (p, block) in paragraphs.iter_mut().zip(&extracted.blocks) {
        p.page = block.page;
        p.group = block.group.clone();
        p.front = block.front;
    }
    let title = if title.trim().is_empty() {
        filename
            .rsplit_once('.')
            .map(|(stem, _)| stem.to_string())
            .unwrap_or_else(|| filename.clone())
    } else {
        title.to_string()
    };

    let key = object_key(teacher_id, placement, file_type.ext);
    storage
        .put(&key, file_type.content_type, data)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "storing an uploaded material failed");
            crate::storage::write_failed()
        })?;
    let new = NewUpload {
        teacher_id,
        file_type,
        title: &title,
        source_note,
        filename: &filename,
        size,
        sha256: &sha256,
        key: &key,
        extracted: &extracted,
        text: &text,
        paragraphs: &paragraphs,
        seq,
        placement,
    };
    match insert_upload_row(state, &new).await {
        Ok(row) => Ok(Uploaded { row, reused: false }),
        Err(e) => {
            // The row is what makes the object reachable and deletable: without it, remove it.
            if let Err(cleanup) = storage.delete(&key).await {
                tracing::error!(key, error = %cleanup, "orphaned object after a failed insert");
            }
            Err(e.into())
        }
    }
}

/// Whether anything is built on a material's paragraphs: annotations, lessons it is linked to
/// or whose SOP quotes it, prep sessions, worksheet templates, and worksheets or draft reviews that
/// took it as their text. Replacing its text (an OCR run) would move or break their references.
/// Worksheets and reviews are looked up among the owner's: nobody else uses her materials.
pub async fn in_use(db: &PgPool, id: i64, teacher_id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM material_annotations WHERE material_id = $1)
             OR EXISTS (SELECT 1 FROM material_links WHERE material_id = $1)
             OR EXISTS (SELECT 1 FROM lesson_sop_versions WHERE material_id = $1)
             OR EXISTS (SELECT 1 FROM prep_sessions WHERE material_id = $1)
             OR EXISTS (SELECT 1 FROM worksheet_templates WHERE source_material_id = $1)
             OR EXISTS (SELECT 1 FROM worksheets
                         WHERE teacher_id = $2 AND material #>> '{source,material_id}' = $1::text)
             OR EXISTS (SELECT 1 FROM draft_reviews
                         WHERE teacher_id = $2 AND passage #>> '{source,material_id}' = $1::text)",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_one(db)
    .await
}

/// The cleaned file name and type of an upload, after the checks on its metadata, type, size
/// and content.
fn validate_upload(
    filename: &str,
    title: &str,
    source_note: &str,
    data: &[u8],
) -> AppResult<(String, FileType)> {
    check_meta(title, source_note)?;
    let filename = clean_filename(filename);
    let Some(file_type) = file_type_for_name(&filename) else {
        return Err(AppError::bad_request(format!(
            "不支援這種檔案。可以上傳：{}。",
            allowed_extensions_label()
        )));
    };
    let size = data.len() as u64;
    if size == 0 {
        return Err(AppError::bad_request("這個檔案是空的。"));
    }
    if size > file_type.kind.max_bytes() {
        return Err(AppError::bad_request(format!(
            "{}檔案最大 {}，這個檔案是 {}。",
            file_type.kind.label(),
            megabytes(file_type.kind.max_bytes()),
            megabytes(size)
        )));
    }
    if !content_matches(file_type, data) {
        return Err(AppError::bad_request(format!(
            "檔案內容不是 .{} 格式，可能是副檔名被改過或檔案已損壞。",
            file_type.ext
        )));
    }
    Ok((filename, file_type))
}

/// The quota: the platform library's for a platform row, the teacher's own otherwise.
async fn check_room(
    state: &AppState,
    teacher_id: i64,
    placement: &Placement,
    size: u64,
) -> AppResult<()> {
    let db = &state.db;
    if placement.is_platform() {
        let used = platform_used_bytes(db).await?.max(0) as u64;
        let cap = state.config.platform_library_bytes;
        if used + size > cap {
            return Err(AppError::bad_request(format!(
                "平台教材庫的空間不夠：上限 {}，已使用 {}，這個檔案 {}。請先刪除不再使用的教材。",
                megabytes(cap),
                megabytes(used),
                megabytes(size)
            )));
        }
    } else {
        let usage = check_count(db, teacher_id).await?;
        if usage.used_bytes as u64 + size > TEACHER_QUOTA_BYTES {
            return Err(AppError::bad_request(format!(
                "教材庫的空間不夠：上限 {}，已使用 {}，這個檔案 {}。請先刪除不再使用的教材。",
                megabytes(TEACHER_QUOTA_BYTES),
                megabytes(usage.used_bytes as u64),
                megabytes(size)
            )));
        }
    }
    Ok(())
}

/// The same file twice in one library: the teacher's own, or the platform's. One with the same
/// purpose first. The teacher's own copy for the same purpose is returned to be used again; the
/// platform's copy is a 409; her own copy for another purpose is stored again, as this purpose.
async fn find_duplicate(
    db: &PgPool,
    teacher_id: i64,
    placement: &Placement,
    sha256: &str,
) -> AppResult<Option<MaterialRow>> {
    let existing: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT id, title, purpose FROM materials
          WHERE sha256 = $2 AND storage_key IS NOT NULL
            AND CASE WHEN $3 = 'platform' THEN scope = 'platform'
                     ELSE scope = 'personal' AND teacher_id = $1 END
          ORDER BY (purpose = $4) DESC, id DESC
          LIMIT 1",
    )
    .bind(teacher_id)
    .bind(sha256)
    .bind(placement.scope)
    .bind(placement.purpose)
    .fetch_optional(db)
    .await?;
    let existing = match existing {
        Some((id, _, purpose)) if !placement.is_platform() && purpose == placement.purpose => {
            if let Some(row) = by_id(db, id).await? {
                return Ok(Some(row));
            }
            None
        }
        Some(_) if !placement.is_platform() => None,
        Some((_, title, _)) => Some(title),
        None => None,
    };
    if let Some(existing) = existing {
        return Err(AppError::Conflict(format!(
            "這個檔案已經在{}裡了（{}）。",
            if placement.is_platform() {
                "平台教材庫"
            } else {
                "教材庫"
            },
            if existing.trim().is_empty() {
                "未命名教材"
            } else {
                existing.trim()
            }
        )));
    }
    Ok(None)
}

/// A fresh storage key under the platform's or the teacher's prefix.
fn object_key(teacher_id: i64, placement: &Placement, ext: &str) -> String {
    if placement.is_platform() {
        format!("platform/{}.{ext}", crate::auth::new_token())
    } else {
        format!("t{teacher_id}/{}.{ext}", crate::auth::new_token())
    }
}

/// Everything the row of an upload is made of.
struct NewUpload<'a> {
    teacher_id: i64,
    file_type: FileType,
    title: &'a str,
    source_note: &'a str,
    filename: &'a str,
    size: u64,
    sha256: &'a str,
    key: &'a str,
    extracted: &'a Extracted,
    text: &'a str,
    paragraphs: &'a [Paragraph],
    seq: i32,
    placement: &'a Placement,
}

/// The row, its usage log and, for a scan or a broken text layer, the queued OCR run: one
/// transaction.
async fn insert_upload_row(state: &AppState, new: &NewUpload<'_>) -> sqlx::Result<MaterialRow> {
    let NewUpload {
        teacher_id,
        file_type,
        extracted,
        placement,
        ..
    } = *new;
    let mut tx = state.db.begin().await?;
    let row: MaterialRow = sqlx::query_as(&format!(
        "INSERT INTO materials
           (teacher_id, kind, origin, title, source_note, filename, ext, content_type,
            size_bytes, sha256, storage_key, text_status, text, text_truncated, paragraphs,
            paragraph_seq, page_count, looks_like_worksheet, scope, purpose, category, tags,
            word_count)
         VALUES ($1, $2, 'upload', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                 $17, $18, $19, $20, $21, $22)
         RETURNING {COLS}"
    ))
    .bind(teacher_id)
    .bind(file_type.kind.as_str())
    .bind(new.title)
    .bind(new.source_note)
    .bind(new.filename)
    .bind(file_type.ext)
    .bind(file_type.content_type)
    .bind(new.size as i64)
    .bind(new.sha256)
    .bind(new.key)
    .bind(extracted.status.as_str())
    .bind(new.text)
    .bind(extracted.truncated)
    .bind(Json(new.paragraphs))
    .bind(new.seq)
    .bind(extracted.page_count)
    .bind(detect::looks_like_worksheet(new.text))
    .bind(placement.scope)
    .bind(placement.purpose)
    .bind(&placement.category)
    .bind(&placement.tags)
    .bind(words(new.text))
    .fetch_one(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "material_created",
        json!({ "material_id": row.id, "kind": row.kind, "origin": "upload",
                "ext": file_type.ext, "size_bytes": new.size, "text_status": row.text_status,
                "scope": row.scope, "purpose": row.purpose }),
    )
    .await?;
    // A scan, a photo or a broken text layer: OCR is queued now and started by the route
    // once it has read its response (docs/API.md「Phase 2.10」).
    let max_pages = state.ocr.config().max_pages;
    let row = if state.ocr.enabled() && ocr::wants_auto(file_type, extracted, max_pages) {
        let pages = ocr::known_pages(file_type.kind.as_str(), extracted.page_count, max_pages);
        ocr::open_run(&mut *tx, row.id, pages).await?.unwrap_or(row)
    } else {
        row
    };
    tx.commit().await?;
    Ok(row)
}

// ---------------------------------------------------------------- changing

/// New text for a pasted material, in place: paragraphs are split again, unchanged ones keep
/// their ids, and the revision goes up. The previous text is not kept anywhere.
pub async fn replace_text(
    tx: &mut Transaction<'_, Postgres>,
    row: &MaterialRow,
    text: &str,
) -> sqlx::Result<MaterialRow> {
    let (paragraphs, seq) =
        assign_paragraph_ids(&row.paragraphs.0, row.paragraph_seq, split_paragraphs(text));
    sqlx::query_as(&format!(
        "UPDATE materials
            SET text = $2, paragraphs = $3, paragraph_seq = $4, revision = revision + 1,
                size_bytes = $5, sha256 = $6, text_status = $7, looks_like_worksheet = $8,
                word_count = $9, updated_at = now()
          WHERE id = $1
          RETURNING {COLS}"
    ))
    .bind(row.id)
    .bind(text)
    .bind(Json(&paragraphs))
    .bind(seq)
    .bind(text.len() as i64)
    .bind(sha256_hex(text))
    .bind(if paragraphs.is_empty() {
        TextStatus::NoText.as_str()
    } else {
        TextStatus::Ready.as_str()
    })
    .bind(detect::looks_like_worksheet(text))
    .bind(words(text))
    .fetch_one(&mut **tx)
    .await
}

pub async fn set_meta(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    title: &str,
    source_note: &str,
) -> sqlx::Result<MaterialRow> {
    sqlx::query_as(&format!(
        "UPDATE materials SET title = $2, source_note = $3, updated_at = now()
          WHERE id = $1 RETURNING {COLS}"
    ))
    .bind(id)
    .bind(title)
    .bind(source_note)
    .fetch_one(&mut **tx)
    .await
}

/// The admin's catalogue fields of a platform row (already validated).
pub async fn set_catalog(
    db: &PgPool,
    id: i64,
    title: &str,
    category: &str,
    tags: &[String],
) -> sqlx::Result<MaterialRow> {
    sqlx::query_as(&format!(
        "UPDATE materials
            SET title = $2, category = $3, tags = $4,
                updated_at = CASE WHEN (title, category, tags) IS DISTINCT FROM ($2, $3, $4)
                                  THEN now() ELSE updated_at END
          WHERE id = $1 RETURNING {COLS}"
    ))
    .bind(id)
    .bind(title)
    .bind(category)
    .bind(tags)
    .fetch_one(db)
    .await
}

/// A personal material a template was made from is a worksheet sample from now on: it leaves
/// 我的教材 for 我的範本 (docs/API.md「Phase 2.9」). Platform rows are not touched.
pub async fn mark_sample<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    material_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "UPDATE materials SET purpose = '{}' WHERE id = $1 AND scope = '{SCOPE_PERSONAL}'",
        super::catalog::PURPOSE_SAMPLE
    ))
    .bind(material_id)
    .execute(executor)
    .await?;
    Ok(())
}

#[derive(Debug, Default)]
pub struct Patch {
    pub title: Option<String>,
    pub source_note: Option<String>,
    /// Pasted text only.
    pub text: Option<String>,
    /// Link materials only.
    pub url: Option<String>,
}

/// Changes a material the caller has checked she may write ([`writable`]).
pub async fn update(db: &PgPool, row: MaterialRow, patch: Patch) -> AppResult<MaterialRow> {
    let mut row = row;
    let id = row.id;
    let title = patch.title.unwrap_or_else(|| row.title.clone());
    let source_note = patch.source_note.unwrap_or_else(|| row.source_note.clone());
    check_meta(&title, &source_note)?;
    let mut tx = db.begin().await?;
    if title != row.title || source_note != row.source_note {
        row = set_meta(&mut tx, id, &title, &source_note).await?;
    }
    if let Some(text) = patch.text {
        if row.origin != "paste" {
            return Err(AppError::bad_request(
                "上傳的檔案不能改文字；請刪除後重新上傳，或另外貼上文字。",
            ));
        }
        check_pasted(&text)?;
        if text.trim().is_empty() {
            return Err(AppError::bad_request(
                "教材文字不能是空的。不需要這份教材時請刪除它。",
            ));
        }
        if text != row.text {
            row = replace_text(&mut tx, &row, &text).await?;
        }
    }
    if let Some(url) = patch.url {
        if row.origin != "url" {
            return Err(AppError::bad_request("只有網址教材可以改網址。"));
        }
        if !super::valid_link(&url) {
            return Err(AppError::bad_request(
                "網址需以 http:// 或 https:// 開頭，且不能有空白。",
            ));
        }
        row = sqlx::query_as(&format!(
            "UPDATE materials SET url = $2, updated_at = now() WHERE id = $1 RETURNING {COLS}"
        ))
        .bind(id)
        .bind(&url)
        .fetch_one(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(row)
}

// ---------------------------------------------------------------- links

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTarget {
    Lesson(i64),
    /// For the worksheet generator: it checks that the worksheet is the teacher's.
    Worksheet(i64),
}

impl LinkTarget {
    fn parts(self) -> (&'static str, i64) {
        match self {
            Self::Lesson(id) => ("lesson", id),
            Self::Worksheet(id) => ("worksheet", id),
        }
    }
}

/// Records that `target` uses the material (idempotent). The caller has checked that both
/// belong to the same teacher.
pub async fn link<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    material_id: i64,
    target: LinkTarget,
) -> sqlx::Result<()> {
    let (kind, id) = target.parts();
    sqlx::query(
        "INSERT INTO material_links (material_id, target_kind, target_id) VALUES ($1, $2, $3)
         ON CONFLICT (material_id, target_kind, target_id) DO NOTHING",
    )
    .bind(material_id)
    .bind(kind)
    .bind(id)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn unlink<'e, E: sqlx::PgExecutor<'e>>(
    executor: E,
    material_id: i64,
    target: LinkTarget,
) -> sqlx::Result<()> {
    let (kind, id) = target.parts();
    sqlx::query(
        "DELETE FROM material_links WHERE material_id = $1 AND target_kind = $2 AND target_id = $3",
    )
    .bind(material_id)
    .bind(kind)
    .bind(id)
    .execute(executor)
    .await?;
    Ok(())
}

/// Whether anything other than `except` uses the material.
pub async fn used_elsewhere(
    tx: &mut Transaction<'_, Postgres>,
    material_id: i64,
    except: LinkTarget,
) -> sqlx::Result<bool> {
    let (kind, id) = except.parts();
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM material_links
                         WHERE material_id = $1 AND NOT (target_kind = $2 AND target_id = $3))",
    )
    .bind(material_id)
    .bind(kind)
    .bind(id)
    .fetch_one(&mut **tx)
    .await
}

// ---------------------------------------------------------------- deleting

/// Replaces every non-empty string under an `evidence` key. Model outputs of the SOP analysis
/// quote the material verbatim there and nowhere else (an output cut off at `max_tokens` keeps
/// an excerpt that may, under [`crate::ai::RUNAWAY_EXCERPT_KEY`]).
pub fn scrub_evidence(value: &mut Value) -> bool {
    match value {
        Value::Object(map) => {
            let mut changed = false;
            for (key, v) in map.iter_mut() {
                if key == "evidence"
                    || key == "context_sentence"
                    || key == crate::ai::RUNAWAY_EXCERPT_KEY
                {
                    if let Value::String(s) = v {
                        if !s.trim().is_empty() && s != DELETED_MATERIAL_MARK {
                            *s = DELETED_MATERIAL_MARK.to_string();
                            changed = true;
                        }
                        continue;
                    }
                }
                changed |= scrub_evidence(v);
            }
            changed
        }
        Value::Array(list) => list.iter_mut().fold(false, |c, v| scrub_evidence(v) | c),
        _ => false,
    }
}

/// A stored job result names the material it read (「教材：<title>（3 段，120 字）」) next to
/// the quotes: both go.
fn scrub_job_result(result: &mut Value) -> bool {
    let mut changed = scrub_evidence(result);
    if let Some(items) = result.get_mut("context").and_then(Value::as_array_mut) {
        for item in items {
            if item["label"] == "教材" && item["preview"] != DELETED_MATERIAL_MARK {
                item["preview"] = Value::String(DELETED_MATERIAL_MARK.to_string());
                changed = true;
            }
        }
    }
    changed
}

#[derive(Debug, Serialize)]
pub struct Deleted {
    pub deleted: bool,
    /// How many annotations went with it.
    pub annotations: i64,
    /// Lessons whose SOP now shows 「教材已刪除」.
    pub lessons: Vec<i64>,
}

/// Deletes a material for good (docs/BLUEPRINT.md §13.3):
///
/// 1. the original object (and its preview image, unless another material holds the same file)
///    is removed from the store first ([`remove_files`]). If that fails nothing else happens and
///    the teacher is told, so a file can never be left behind unreachable;
/// 2. in one transaction ([`delete_rows`]): the row (with the extracted text and paragraphs), its
///    annotations and links; SOP versions that pointed at it keep `material_deleted`
///    (「教材已刪除」) and lose the verbatim quotes taken from it; the same quotes are removed from
///    the logged AI outputs and job results. The teacher's own analysis, objectives and tasks
///    stay;
/// 3. a row in `material_deletions` records that a material was deleted: no title, no text.
///
/// `row` is one the caller may delete ([`writable`]); `actor_id` is who deletes it (the owner,
/// or the admin deleting a platform row) and is logged.
pub async fn delete(state: &AppState, actor_id: i64, row: MaterialRow) -> AppResult<Deleted> {
    remove_files(state, &row).await?;
    let mut tx = state.db.begin().await?;
    let deleted = delete_rows(&mut tx, actor_id, &row)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    tx.commit().await?;
    Ok(deleted)
}

/// Step 1 of [`delete`]: removes the original object, its preview and its kept pages from the
/// store. On an error (503, said in Chinese) the caller deletes no rows. An object that is
/// already gone is not an error, so a delete whose rows failed after this step can simply be
/// tried again.
pub async fn remove_files(state: &AppState, row: &MaterialRow) -> AppResult<()> {
    let id = row.id;
    if let Some(key) = &row.storage_key {
        let Some(storage) = state.storage.as_ref() else {
            return Err(AppError::Unavailable(
                "這個環境目前沒有連上檔案儲存空間，無法刪除原檔，所以這份教材還沒有刪除。請聯絡計畫團隊。"
                    .into(),
            ));
        };
        // Its preview (知識庫) and kept pages (看原檔) first: a failure there also leaves
        // everything in place.
        super::thumbnail::forget(state, row).await?;
        super::pages::forget(state, row).await?;
        match storage.delete(key).await {
            Ok(()) => {}
            Err(e) => {
                tracing::error!(material_id = id, error = %e, "deleting a material object failed");
                return Err(AppError::Unavailable(
                    "原檔沒有刪除成功（儲存空間暫時無法使用），所以這份教材還沒有刪除。請稍後再試一次。".into(),
                ));
            }
        }
    }
    Ok(())
}

/// Steps 2 and 3 of [`delete`], in the caller's transaction and after [`remove_files`], so the
/// caller can delete more in the same transaction (a template together with its sample). `None`
/// when the row is already gone.
pub async fn delete_rows(
    tx: &mut Transaction<'_, Postgres>,
    actor_id: i64,
    row: &MaterialRow,
) -> AppResult<Option<Deleted>> {
    let id = row.id;
    // Lock the row: a concurrent SOP save must not link it again halfway through.
    let still_there: Option<i64> =
        sqlx::query_scalar("SELECT id FROM materials WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    if still_there.is_none() {
        return Ok(None);
    }

    // ---- SOP versions: tombstone, no quotes, references marked as belonging to the deleted one
    #[derive(sqlx::FromRow)]
    struct VersionRow {
        id: i64,
        lesson_id: i64,
        material_id: Option<i64>,
        content: Value,
    }
    let versions: Vec<VersionRow> = sqlx::query_as(
        "SELECT id, lesson_id, material_id, content FROM lesson_sop_versions
          WHERE material_id = $1
             OR lesson_id IN (SELECT lesson_id FROM lesson_sop_versions WHERE material_id = $1)
          ORDER BY id",
    )
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    let mut lessons: Vec<i64> = Vec::new();
    for v in versions {
        if !lessons.contains(&v.lesson_id) {
            lessons.push(v.lesson_id);
        }
        let current = v.material_id == Some(id);
        let mut content: SopContent = serde_json::from_value(v.content).unwrap_or_default();
        let mut changed = scrub_material_evidence(&mut content, id, current);
        if current {
            let before = content.clone();
            namespace_paragraph_refs(&mut content, id);
            changed |= content != before;
        }
        if changed || current {
            sqlx::query(
                "UPDATE lesson_sop_versions
                    SET content = $2,
                        material_deleted = material_deleted OR $3,
                        material_id = CASE WHEN $3 THEN NULL ELSE material_id END
                  WHERE id = $1",
            )
            .bind(v.id)
            .bind(serde_json::to_value(&content).map_err(anyhow::Error::from)?)
            .bind(current)
            .execute(&mut **tx)
            .await?;
        }
    }

    // ---- logged AI outputs and job results of those lessons: no verbatim quotes
    #[derive(sqlx::FromRow)]
    struct Logged {
        id: i64,
        body: Value,
    }
    let outputs: Vec<Logged> = sqlx::query_as(
        "SELECT id, output AS body FROM ai_interactions
          WHERE lesson_id = ANY($1) AND module IN ('sop_analysis', 'sop_paragraph_tasks', 'sop_warmup', 'sop_exit_ticket')
            AND output IS NOT NULL
            AND COALESCE(input_snapshot #>> '{sop,material_id}', $2) = $2",
    )
    .bind(&lessons)
    .bind(id.to_string())
    .fetch_all(&mut **tx)
    .await?;
    for mut o in outputs {
        if scrub_evidence(&mut o.body) {
            sqlx::query("UPDATE ai_interactions SET output = $2 WHERE id = $1")
                .bind(o.id)
                .bind(&o.body)
                .execute(&mut **tx)
                .await?;
        }
    }
    let results: Vec<Logged> = sqlx::query_as(
        "SELECT id, result AS body FROM lesson_sop_jobs
          WHERE lesson_id = ANY($1) AND result IS NOT NULL
            AND COALESCE(material_id, $2) = $2",
    )
    .bind(&lessons)
    .bind(id)
    .fetch_all(&mut **tx)
    .await?;
    for mut r in results {
        if scrub_job_result(&mut r.body) {
            sqlx::query("UPDATE lesson_sop_jobs SET result = $2 WHERE id = $1")
                .bind(r.id)
                .bind(&r.body)
                .execute(&mut **tx)
                .await?;
        }
    }
    sqlx::query("UPDATE lesson_sop_jobs SET material_id = NULL WHERE material_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;

    // ---- the material itself; annotations and links go with it (ON DELETE CASCADE)
    let annotations: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM material_annotations WHERE material_id = $1")
            .bind(id)
            .fetch_one(&mut **tx)
            .await?;
    sqlx::query("DELETE FROM materials WHERE id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO material_deletions (material_id, teacher_id, kind, size_bytes, had_file, annotations)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(row.teacher_id)
    .bind(&row.kind)
    .bind(row.size_bytes)
    .bind(row.storage_key.is_some())
    .bind(annotations as i32)
    .execute(&mut **tx)
    .await?;
    log_usage(
        &mut **tx,
        actor_id,
        "material_deleted",
        json!({ "material_id": id, "kind": row.kind, "lessons": lessons.len(),
                "scope": row.scope }),
    )
    .await?;
    Ok(Some(Deleted {
        deleted: true,
        annotations,
        lessons,
    }))
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_list_reads_the_text_only_while_it_must_and_never_the_paragraphs() {
        let cols = super::list_cols();
        assert!(cols.contains("THEN text ELSE '' END"));
        assert!(cols.contains("'[]'::jsonb AS paragraphs,"));
        assert!(cols.contains("AS paragraph_count"));
    }

    #[test]
    fn pasted_text_without_a_title_is_named_after_its_first_line() {
        assert_eq!(
            title_from_text("\n  Why Bees Matter \n\nBees are small."),
            "Why Bees Matter"
        );
        let long = "Most people think of bees as small insects that make honey and sometimes sting, but bees do much more.";
        let t = title_from_text(long);
        assert!(t.ends_with('…') && t.chars().count() <= 61, "{t}");
        assert!(
            t.starts_with("Most people think of bees as small insects"),
            "{t}"
        );
        assert_eq!(title_from_text("   "), "");
    }

    #[test]
    fn footnote_marks_and_long_first_lines_make_a_clean_title() {
        // Trailing ASCII digits on a lowercase word are stripped.
        assert_eq!(
            title_from_text("The about seven percent of communication involving theory1"),
            "The about seven percent of communication involving theory"
        );
        // Digits after capitals, short words or alone are kept.
        assert_eq!(
            title_from_text("COVID19, B2B and mp3 formats in 2026"),
            "COVID19, B2B and mp3 formats in 2026"
        );
        // Bracketed numeric markers are removed.
        assert_eq!(
            title_from_text("Some claim [3] that it works"),
            "Some claim that it works"
        );
        // Unicode superscript digits are removed.
        assert_eq!(
            title_from_text("The result² was surprising"),
            "The result was surprising"
        );
        // A line of exactly 80 characters is a heading and kept whole.
        let heading = "a".repeat(80);
        assert_eq!(title_from_text(&heading), heading);
        // A long line whose first sentence is short yields that sentence.
        let long = "Bees matter. They pollinate crops worldwide and support entire ecosystems on every continent.";
        assert!(long.chars().count() > 80);
        assert_eq!(title_from_text(long), "Bees matter");
    }

    use super::*;

    #[test]
    fn evidence_is_scrubbed_wherever_it_sits() {
        let mut v = json!({
            "status": "shown",
            "data": {
                "main_idea": "信任",
                "language_focus": [{ "item": "however", "evidence": "However, something followed." }],
                "paragraphs": [
                    { "paragraph_no": 1, "summary": "開場",
                      "features": [{ "feature": "故事", "evidence": "Mrs. Lin put an umbrella stand" },
                                   { "feature": "空的", "evidence": "" }] }
                ]
            }
        });
        assert!(scrub_evidence(&mut v));
        let text = v.to_string();
        assert!(
            !text.contains("umbrella") && !text.contains("However"),
            "{text}"
        );
        assert_eq!(
            v["data"]["paragraphs"][0]["features"][0]["evidence"],
            DELETED_MATERIAL_MARK
        );
        assert_eq!(v["data"]["paragraphs"][0]["features"][1]["evidence"], "");
        assert_eq!(v["data"]["paragraphs"][0]["summary"], "開場");
        assert_eq!(v["data"]["language_focus"][0]["item"], "however");
        assert!(!scrub_evidence(&mut v), "second pass changes nothing");
    }

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(megabytes(20 * 1024 * 1024), "20 MB");
        assert_eq!(megabytes(1024 * 1024 * 3 / 2), "1.5 MB");
        assert_eq!(megabytes(1024 * 1024 * 1024), "1024 MB");
    }
}
