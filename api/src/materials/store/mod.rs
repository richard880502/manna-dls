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
use sqlx::{PgConnection, PgExecutor, PgPool, Postgres, Transaction};

use super::catalog::{Placement, PURPOSE_MATERIAL, SCOPE_PERSONAL, SCOPE_PLATFORM};
use super::detect;
use super::extract::{self, Extracted, TextStatus};
use super::ocr::{self, MaterialOcr};
use super::{
    allowed_extensions_label, clean_filename, content_matches, file_type_for_name, shown_title,
    FileType, Kind, MAX_PASTED_CHARS, MSG_MATERIAL_NOT_FOUND, MSG_NO_TEXT, TEACHER_MAX_MATERIALS,
    TEACHER_QUOTA_BYTES,
};
use super::{catalog, pages, thumbnail, valid_link, MAX_SOURCE_NOTE_CHARS, MAX_TITLE_CHARS};
use crate::audit::log_usage;
use crate::auth::{sha256_hex, AuthTeacher, Capability};
use crate::error::{AppError, AppResult};
use crate::lesson_text::{assign_paragraph_ids, split_paragraphs, word_count, Paragraph};
use crate::validation::max_chars_400;
use crate::AppState;
#[cfg(test)]
use delete::DELETED_MATERIAL_MARK;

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
    /// How many paragraphs a lesson uses when it uses only some (then `text`, `paragraphs` and
    /// `word_count` are of those), and how many the material has; both null otherwise.
    pub selected: Option<i32>,
    pub total_paragraphs: Option<i32>,
    #[serde(skip)]
    pub selected_ids: Option<Vec<String>>,
    /// The 大題 the chosen paragraphs are, when they are one.
    #[serde(skip)]
    pub section: Option<String>,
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
            selected: None,
            total_paragraphs: None,
            selected_ids: None,
            section: None,
        }
    }
}

impl MaterialText {
    /// Keeps only the paragraphs `ids`, numbered from 1; the whole material when none of them
    /// is left.
    pub fn choose(&mut self, ids: &[String]) {
        if !self.paragraphs.iter().any(|p| ids.contains(&p.id)) {
            return;
        }
        let total = self.paragraphs.len();
        let mut chosen: Vec<Paragraph> = self
            .paragraphs
            .iter()
            .filter(|p| ids.contains(&p.id))
            .cloned()
            .collect();
        for (no, p) in (1..).zip(&mut chosen) {
            p.no = no;
        }
        let kept: Vec<String> = chosen.iter().map(|p| p.id.clone()).collect();
        self.section = super::exam::section_label(&self.paragraphs, &kept);
        self.text = chosen
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        self.word_count = word_count(&self.text);
        self.selected = i32::try_from(chosen.len()).ok();
        self.total_paragraphs = i32::try_from(total).ok();
        self.selected_ids = Some(kept);
        self.paragraphs = chosen;
    }

    /// 「name（N 段，M 字）」: never the text itself, since the label is stored with job results.
    pub fn label(&self) -> String {
        let name = shown_title(&self.title);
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
    /// +1 whenever the text changes (pasted text, or the text pasted for a link).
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

mod read;
use read::check_count;
pub use read::{
    by_id, check_selection, detail, list, lock_readable_id, ocr_pages, owned, platform,
    platform_used_bytes, readable, readable_or_400, usable_text, usage, writable, Usage,
    MSG_PLATFORM_READ_ONLY, READABLE_SQL,
};

mod create;
#[cfg(test)]
use create::megabytes;
pub use create::{
    accept_any, check_meta, check_pasted, create_link, create_text, create_text_placed,
    create_upload, in_use, insert_text, insert_text_placed, title_from_text, Upload, Uploaded,
};

mod change;
pub use change::{mark_sample, replace_text, set_catalog, set_meta, update, Patch};

mod links;
pub use links::{link, unlink, used_elsewhere, LinkTarget};

mod delete;
pub use delete::{delete, delete_rows, remove_files, scrub_evidence, Deleted};

#[cfg(test)]
mod tests;
