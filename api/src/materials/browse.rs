//! Browsing the library areas (docs/API.md「Phase 2.9」): the marketplace-style picker and pages.
//! Material cards (教材參考, 我的教材) and template cards (平台範本, 我的範本), with a search
//! (the shared rules of docs/SEARCH.md), filters, facet counts and a cursor. The admin lists
//! use the same queries over all platform rows and add who uploaded each and its size.
//!
//! Facets are counted over the rows that match the area and the search only (not the other
//! filters), so each chip shows how many rows choosing it would give.
//!
//! A material search (`reference`, `papers`, `mine` and the admin list) is also
//! semantic when embeddings are on (docs/SEARCH.md「語意搜尋」): materials whose text is near
//! the query join the keyword matches, and the relevance order fuses both rankings.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgPool, Postgres, QueryBuilder};

use super::catalog::{
    self, excerpt, FILE_TYPES, FILE_TYPE_SQL, OWNER_ME, OWNER_PLATFORM_MATERIAL,
    OWNER_PLATFORM_TEMPLATE, REFERENCE_CATEGORIES, SAMPLE_CATEGORIES, SCOPE_PLATFORM,
};
use super::exam_files;
use crate::embedding::Embedder;
use crate::error::{AppError, AppResult};
use crate::lesson_text::word_count;
use crate::material_embeddings::{self, Similar};
use crate::search::{self, weight, Field, Query};
use crate::worksheet::template::WsTemplate;

pub const DEFAULT_LIMIT: i64 = 24;
pub const MAX_LIMIT: i64 = 60;
/// At most this many tags are counted in the facets (the most used first).
pub const MAX_TAG_FACETS: i64 = 40;
/// How many section titles a template card shows.
pub const CARD_SECTION_TITLES: usize = 6;
/// `lang` values (a template's `instruction_language`), in facet order.
pub const LANGS: [&str; 3] = ["英文", "中文", "中英並用"];

// ---------------------------------------------------------------- query parameters

/// The query string as pairs (`tag` may repeat).
pub struct Params(pub Vec<(String, String)>);

impl Params {
    /// The last value of `key`, trimmed; `None` when absent or blank.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    }

    /// Every non-blank value of `key`, trimmed, in order, without repeats.
    pub fn all(&self, key: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (_, v) in self.0.iter().filter(|(k, _)| k == key) {
            let v = v.trim();
            if !v.is_empty() && !out.iter().any(|o| o == v) {
                out.push(v.to_string());
            }
        }
        out
    }

    fn search(&self) -> Query {
        Query::parse(self.get("q").unwrap_or_default())
    }

    fn tags(&self) -> Vec<String> {
        self.all("tag")
    }

    fn limit(&self) -> AppResult<i64> {
        match self.get("limit") {
            None => Ok(DEFAULT_LIMIT),
            Some(raw) => raw
                .parse::<i64>()
                .map(|n| n.clamp(1, MAX_LIMIT))
                .map_err(|_| AppError::bad_request("limit 需為 1 到 60 的數字。")),
        }
    }

    /// A search with terms defaults to relevance, a plain list to newest first; relevance
    /// without terms has nothing to rank by and orders like `new`.
    fn sort(&self, q: &Query) -> AppResult<Sort> {
        let searching = !q.is_empty();
        match self.get("sort") {
            None if searching => Ok(Sort::Relevance),
            None | Some("new") => Ok(Sort::New),
            Some("title") => Ok(Sort::Title),
            Some("relevance") if searching => Ok(Sort::Relevance),
            Some("relevance") => Ok(Sort::New),
            Some(_) => Err(AppError::bad_request("sort 需為 relevance、new 或 title。")),
        }
    }

    fn cursor(&self, sort: Sort) -> AppResult<Option<Cursor>> {
        self.get("cursor")
            .map(|raw| {
                Cursor::parse(raw, sort)
                    .ok_or_else(|| AppError::bad_request("cursor 不正確；請從第一頁重新載入。"))
            })
            .transpose()
    }

    fn flag(&self, key: &str) -> AppResult<bool> {
        match self.get(key) {
            None | Some("false") | Some("0") => Ok(false),
            Some("true") | Some("1") => Ok(true),
            Some(_) => Err(AppError::bad_request(format!("{key} 需為 true 或 false。"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// Newest first (`created_at, id` descending).
    New,
    /// By title (`title, id` ascending).
    Title,
    /// Best match first (score, then newest); only while the search has terms.
    Relevance,
}

/// Where the next page starts: after the last row of this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cursor {
    New(DateTime<Utc>, i64),
    Title(String, i64),
    /// Rows to skip: a relevance order has no stable key to continue after, and the lists
    /// are small enough for an offset.
    Relevance(i64),
}

impl Cursor {
    /// `n.<created_at µs>.<id>` or `t.<hex title>.<id>`; opaque to the client.
    pub fn encode(&self) -> String {
        match self {
            Self::New(at, id) => format!("n.{}.{id}", at.timestamp_micros()),
            Self::Title(title, id) => format!("t.{}.{id}", hex::encode(title.as_bytes())),
            Self::Relevance(skip) => format!("r.{skip}"),
        }
    }

    pub fn parse(raw: &str, sort: Sort) -> Option<Self> {
        if let Some(skip) = raw.strip_prefix("r.") {
            return match sort {
                Sort::Relevance => skip.parse().ok().filter(|n| *n >= 0).map(Self::Relevance),
                _ => None,
            };
        }
        let mut parts = raw.splitn(3, '.');
        let (tag, key, id) = (parts.next()?, parts.next()?, parts.next()?);
        let id: i64 = id.parse().ok()?;
        match (tag, sort) {
            ("n", Sort::New) => Some(Self::New(
                DateTime::from_timestamp_micros(key.parse().ok()?)?,
                id,
            )),
            ("t", Sort::Title) => Some(Self::Title(
                String::from_utf8(hex::decode(key).ok()?).ok()?,
                id,
            )),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------- cards

#[derive(Debug, Clone, Serialize)]
pub struct MaterialCard {
    pub id: i64,
    pub title: String,
    /// `personal` | `platform`
    pub scope: String,
    pub category: String,
    pub tags: Vec<String>,
    pub kind: String,
    /// `pdf` | `docx` | `text` | `image` | `audio` | `video` | `link`
    pub file_type: &'static str,
    pub page_count: Option<i32>,
    pub paragraph_count: i32,
    pub word_count: usize,
    /// The first ~280 characters of the text, whitespace collapsed ("" without text).
    pub excerpt: String,
    pub text_status: String,
    pub looks_like_worksheet: bool,
    /// A platform material that is an exam paper (試卷).
    pub exam_paper: bool,
    pub created_at: DateTime<Utc>,
    /// 「Manna 知識庫」 or 「我」.
    pub owner_label: &'static str,
    /// Text recognition of a scanned file (docs/API.md「Phase 2.10」).
    pub ocr: crate::materials::ocr::MaterialOcr,
    /// `file` | `ocr`
    pub text_source: String,
    /// Admin lists only: the research id of the admin who uploaded it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploaded_by: Option<String>,
    /// Admin lists only: bytes of the stored file (the text's bytes for pasted text).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<i64>,
    /// Why the card is in a search (docs/SEARCH.md); only while the search has terms.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<search::Match>,
}

#[derive(sqlx::FromRow)]
struct MaterialCardRow {
    id: i64,
    title: String,
    scope: String,
    category: String,
    tags: Vec<String>,
    kind: String,
    ext: Option<String>,
    page_count: Option<i32>,
    paragraph_count: i32,
    /// The whole text only while the counts below are not stored yet; otherwise its start.
    text: String,
    word_count: Option<i32>,
    text_status: String,
    looks_like_worksheet: Option<bool>,
    exam_paper: bool,
    created_at: DateTime<Utc>,
    size_bytes: i64,
    uploaded_by: String,
    text_source: String,
    ocr_status: String,
    ocr_done_pages: i32,
    ocr_total_pages: i32,
    ocr_error: Option<String>,
    source_note: String,
    /// The passage of the full text around the first hit (NULL without a search).
    snippet: Option<String>,
}

impl MaterialCardRow {
    fn card(self, admin: bool, q: &Query) -> MaterialCard {
        let matched = q.explain(
            &[
                ("title", &self.title),
                ("category", &self.category),
                ("note", &self.source_note),
            ],
            &[("tags", &self.tags)],
            Some(("text", self.snippet)),
        );
        MaterialCard {
            matched,
            file_type: catalog::file_type(&self.kind, self.ext.as_deref()),
            owner_label: if self.scope == SCOPE_PLATFORM {
                OWNER_PLATFORM_MATERIAL
            } else {
                OWNER_ME
            },
            word_count: self.word_count.map_or_else(
                || word_count(&self.text),
                |n| usize::try_from(n).unwrap_or(0),
            ),
            excerpt: excerpt(&self.text),
            looks_like_worksheet: self
                .looks_like_worksheet
                .unwrap_or_else(|| super::detect::looks_like_worksheet(&self.text)),
            uploaded_by: admin.then_some(self.uploaded_by),
            ocr: crate::materials::ocr::MaterialOcr {
                status: self.ocr_status,
                done_pages: self.ocr_done_pages,
                total_pages: self.ocr_total_pages,
                error: self.ocr_error,
            },
            text_source: self.text_source,
            size_bytes: admin.then_some(self.size_bytes),
            id: self.id,
            title: self.title,
            scope: self.scope,
            category: self.category,
            tags: self.tags,
            kind: self.kind,
            page_count: self.page_count,
            paragraph_count: self.paragraph_count,
            text_status: self.text_status,
            exam_paper: self.exam_paper,
            created_at: self.created_at,
        }
    }

    /// `skipped` is the offset the next relevance page starts at.
    fn cursor(&self, sort: Sort, skipped: i64) -> Cursor {
        match sort {
            Sort::New => Cursor::New(self.created_at, self.id),
            Sort::Title => Cursor::Title(self.title.clone(), self.id),
            Sort::Relevance => Cursor::Relevance(skipped),
        }
    }
}

const MATERIAL_COLUMNS: &str = "SELECT m.id, m.title, m.scope, m.category, m.tags, m.kind, m.ext,
       m.page_count, jsonb_array_length(m.paragraphs) AS paragraph_count,
       CASE WHEN m.word_count IS NULL OR m.looks_like_worksheet IS NULL THEN m.text
            ELSE left(m.text, 4000) END AS text,
       m.word_count, m.text_status, m.looks_like_worksheet, m.created_at, m.size_bytes, u.research_id AS uploaded_by,
       m.text_source, m.ocr_status, m.ocr_done_pages, m.ocr_total_pages, m.ocr_error,
       COALESCE(m.source_note, '') AS source_note,
       (m.scope = 'platform' AND m.purpose = 'material'
        AND EXISTS (SELECT 1 FROM exam_files f WHERE f.material_id = m.id AND f.paper))
         AS exam_paper";

const MATERIAL_FROM: &str = " FROM materials m JOIN teachers u ON u.id = m.teacher_id";

/// The original file of a template (its sample material), on a template card.
#[derive(Debug, Clone, Serialize)]
pub struct CardSource {
    pub id: i64,
    pub title: String,
    pub file_type: &'static str,
    pub page_count: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TemplateCard {
    pub id: i64,
    pub title: String,
    /// `personal` | `platform`
    pub scope: String,
    /// `extracting` | `ready` | `failed`
    pub status: String,
    pub category: String,
    pub tags: Vec<String>,
    /// "" while there is no version yet.
    pub worksheet_kind: String,
    pub instruction_language: String,
    pub section_count: usize,
    /// The first six `title_pattern`s.
    pub section_titles: Vec<String>,
    pub source_material: Option<CardSource>,
    pub updated_at: DateTime<Utc>,
    /// 「Manna 範本」 or 「我」.
    pub owner_label: &'static str,
    /// Admin lists only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uploaded_by: Option<String>,
    /// Admin lists only: bytes of the sample's file (0 when it is gone).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<i64>,
    /// Admin lists only: why the extraction failed (null otherwise).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Option<String>>,
    /// Why the card is in a search (docs/SEARCH.md); only while the search has terms.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<search::Match>,
}

#[derive(sqlx::FromRow)]
struct TemplateCardRow {
    id: i64,
    title: String,
    scope: String,
    status: String,
    error: Option<String>,
    category: String,
    tags: Vec<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    content: Option<serde_json::Value>,
    material_id: Option<i64>,
    material_title: Option<String>,
    material_kind: Option<String>,
    material_ext: Option<String>,
    material_page_count: Option<i32>,
    material_size: Option<i64>,
    uploaded_by: String,
}

impl TemplateCardRow {
    fn card(self, admin: bool, q: &Query) -> TemplateCard {
        let content: Option<WsTemplate> = self.content.and_then(|c| serde_json::from_value(c).ok());
        let worksheet_kind = content
            .as_ref()
            .map(|c| c.worksheet_kind.clone())
            .unwrap_or_default();
        let matched = q.explain(
            &[
                ("title", &self.title),
                ("category", &self.category),
                ("kind", &worksheet_kind),
                (
                    "material",
                    self.material_title.as_deref().unwrap_or_default(),
                ),
            ],
            &[("tags", &self.tags)],
            None,
        );
        let source_material = match (self.material_id, self.material_title) {
            (Some(id), Some(title)) => Some(CardSource {
                id,
                title,
                file_type: catalog::file_type(
                    self.material_kind.as_deref().unwrap_or_default(),
                    self.material_ext.as_deref(),
                ),
                page_count: self.material_page_count,
            }),
            _ => None,
        };
        TemplateCard {
            owner_label: if self.scope == SCOPE_PLATFORM {
                OWNER_PLATFORM_TEMPLATE
            } else {
                OWNER_ME
            },
            worksheet_kind,
            matched,
            instruction_language: content
                .as_ref()
                .map(|c| c.instruction_language.clone())
                .unwrap_or_default(),
            section_count: content.as_ref().map_or(0, |c| c.sections.len()),
            section_titles: content
                .as_ref()
                .map(|c| {
                    c.sections
                        .iter()
                        .take(CARD_SECTION_TITLES)
                        .map(|s| s.title_pattern.clone())
                        .collect()
                })
                .unwrap_or_default(),
            source_material,
            uploaded_by: admin.then_some(self.uploaded_by),
            size_bytes: admin.then_some(self.material_size.unwrap_or(0)),
            error: admin.then_some(self.error),
            id: self.id,
            title: self.title,
            scope: self.scope,
            status: self.status,
            category: self.category,
            tags: self.tags,
            updated_at: self.updated_at,
        }
    }

    /// `skipped` is the offset the next relevance page starts at.
    fn cursor(&self, sort: Sort, skipped: i64) -> Cursor {
        match sort {
            Sort::New => Cursor::New(self.created_at, self.id),
            Sort::Title => Cursor::Title(self.title.clone(), self.id),
            Sort::Relevance => Cursor::Relevance(skipped),
        }
    }
}

const TEMPLATE_FROM: &str = " FROM worksheet_templates t
  JOIN teachers u ON u.id = t.teacher_id
  LEFT JOIN materials m ON m.id = t.source_material_id
  LEFT JOIN LATERAL (SELECT content FROM worksheet_template_versions
                      WHERE template_id = t.id ORDER BY version_no DESC LIMIT 1) v ON TRUE";

const TEMPLATE_COLUMNS: &str = "SELECT t.id, t.title, t.scope, t.status, t.error, t.category,
       t.tags, t.created_at, t.updated_at, v.content, m.id AS material_id,
       m.title AS material_title, m.kind AS material_kind, m.ext AS material_ext,
       m.page_count AS material_page_count, m.size_bytes AS material_size,
       u.research_id AS uploaded_by";

/// One material's card (for the admin's create and edit answers).
pub async fn material_card(db: &PgPool, id: i64, admin: bool) -> AppResult<MaterialCard> {
    exam_files::sync(db).await?;
    let row: Option<MaterialCardRow> = sqlx::query_as(&format!(
        "{MATERIAL_COLUMNS}, NULL::text AS snippet{MATERIAL_FROM} WHERE m.id = $1"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.map(|r| r.card(admin, &Query::default()))
        .ok_or_else(|| AppError::not_found(crate::materials::MSG_MATERIAL_NOT_FOUND))
}

/// One template's card.
pub async fn template_card(db: &PgPool, id: i64, admin: bool) -> AppResult<TemplateCard> {
    let row: Option<TemplateCardRow> = sqlx::query_as(&format!(
        "{TEMPLATE_COLUMNS}{TEMPLATE_FROM} WHERE t.id = $1"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?;
    row.map(|r| r.card(admin, &Query::default()))
        .ok_or_else(|| AppError::not_found("找不到這個版型。"))
}

// ---------------------------------------------------------------- pages

#[derive(Debug, Clone, Serialize)]
pub struct FacetCount {
    pub key: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct MaterialFacets {
    /// Rows matching the area and the search, whatever their category (「全部」): the category
    /// counts leave out rows without a category, so their sum can be short.
    pub all: i64,
    pub categories: Vec<FacetCount>,
    pub tags: Vec<FacetCount>,
    pub file_types: Vec<FacetCount>,
}

#[derive(Debug, Serialize)]
pub struct TemplateFacets {
    /// Rows matching the area and the search, whatever their category (「全部」).
    pub all: i64,
    pub categories: Vec<FacetCount>,
    pub tags: Vec<FacetCount>,
    pub langs: Vec<FacetCount>,
}

#[derive(Debug, Serialize)]
pub struct Page<T, F> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub facets: F,
    /// Rows matching the area, the search and every filter.
    pub total: i64,
}

/// Category facets: the known list in its order first, then any other value; empty ones left
/// out.
fn order_categories(known: &[&str], mut counts: Vec<FacetCount>) -> Vec<FacetCount> {
    counts.retain(|c| !c.key.is_empty() && c.count > 0);
    counts.sort_by(|a, b| {
        let rank = |k: &str| known.iter().position(|c| *c == k).unwrap_or(known.len());
        (rank(&a.key), &a.key).cmp(&(rank(&b.key), &b.key))
    });
    counts
}

/// Facets in a fixed order (file types, languages), only those that occur.
fn order_fixed(order: &[&str], counts: Vec<FacetCount>) -> Vec<FacetCount> {
    order
        .iter()
        .filter_map(|k| counts.iter().find(|c| c.key == *k && c.count > 0).cloned())
        .collect()
}

#[derive(sqlx::FromRow)]
struct Counted {
    key: Option<String>,
    count: i64,
}

async fn facet_counts(
    db: &PgPool,
    mut qb: QueryBuilder<'_, Postgres>,
    tail: &str,
) -> sqlx::Result<Vec<FacetCount>> {
    qb.push(tail);
    let rows: Vec<Counted> = qb.build_query_as().fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            r.key.map(|key| FacetCount {
                key,
                count: r.count,
            })
        })
        .collect())
}

/// The keyset condition of a page after `cursor`, for rows aliased `a`.
fn push_keyset(qb: &mut QueryBuilder<'_, Postgres>, a: &str, cursor: &Option<Cursor>) {
    match cursor {
        Some(Cursor::New(at, id)) => {
            qb.push(format!(" AND ({a}.created_at, {a}.id) < ("));
            qb.push_bind(*at);
            qb.push(", ");
            qb.push_bind(*id);
            qb.push(")");
        }
        Some(Cursor::Title(title, id)) => {
            qb.push(format!(" AND ({a}.title, {a}.id) > ("));
            qb.push_bind(title.clone());
            qb.push(", ");
            qb.push_bind(*id);
            qb.push(")");
        }
        // A relevance page is cut by an offset, see `push_order`.
        Some(Cursor::Relevance(_)) | None => {}
    }
}

/// The rows a relevance cursor skips (0 for any other cursor).
fn skipped(cursor: &Option<Cursor>) -> i64 {
    match cursor {
        Some(Cursor::Relevance(n)) => *n,
        _ => 0,
    }
}

/// `ORDER BY` for `sort` (`score` pushes the relevance expression), a `LIMIT` of one row more
/// than the page (to see a next page) and the offset of a relevance cursor.
fn push_order(
    qb: &mut QueryBuilder<'_, Postgres>,
    a: &str,
    sort: Sort,
    limit: i64,
    cursor: &Option<Cursor>,
    score: impl FnOnce(&mut QueryBuilder<'_, Postgres>),
) {
    match sort {
        Sort::New => {
            qb.push(format!(" ORDER BY {a}.created_at DESC, {a}.id DESC"));
        }
        Sort::Title => {
            qb.push(format!(" ORDER BY {a}.title ASC, {a}.id ASC"));
        }
        Sort::Relevance => {
            qb.push(" ORDER BY ");
            score(qb);
            qb.push(format!(" DESC, {a}.created_at DESC, {a}.id DESC"));
        }
    }
    qb.push(" LIMIT ");
    qb.push_bind(limit + 1);
    if sort == Sort::Relevance {
        qb.push(" OFFSET ");
        qb.push_bind(skipped(cursor));
    }
}

/// Cuts the extra row off and encodes the cursor of the last row kept.
fn split_page<R>(
    mut rows: Vec<R>,
    limit: i64,
    cursor_of: impl Fn(&R) -> Cursor,
) -> (Vec<R>, Option<String>) {
    if rows.len() as i64 > limit {
        rows.truncate(limit as usize);
        let next = rows.last().map(|r| cursor_of(r).encode());
        (rows, next)
    } else {
        (rows, None)
    }
}

/// The total, the 「全部」 count and the three facets of a list.
struct Counts {
    total: i64,
    all: i64,
    categories: Vec<FacetCount>,
    tags: Vec<FacetCount>,
    third: Vec<FacetCount>,
}

/// Counts over `from` (the rows aliased `a`): `base` is the area and the search, `filters` the
/// rest; `third` is the key of the list's own facet. The queries are independent and run together.
async fn facets(
    db: &PgPool,
    a: &str,
    from: &str,
    third: &str,
    base: impl Fn(&mut QueryBuilder<'_, Postgres>),
    filters: impl Fn(&mut QueryBuilder<'_, Postgres>),
) -> sqlx::Result<Counts> {
    let (base, filters) = (&base, &filters);
    let count = |with_filters: bool| async move {
        let mut qb = QueryBuilder::new(format!("SELECT COUNT(*){from}"));
        base(&mut qb);
        if with_filters {
            filters(&mut qb);
        }
        qb.build_query_scalar::<i64>().fetch_one(db).await
    };
    let by = |select: String, tail: String| async move {
        let mut qb = QueryBuilder::new(select);
        base(&mut qb);
        facet_counts(db, qb, &tail).await
    };
    let (total, all, categories, tags, third) = tokio::try_join!(
        count(true),
        count(false),
        by(
            format!("SELECT {a}.category AS key, COUNT(*) AS count{from}"),
            format!(" GROUP BY {a}.category")
        ),
        by(
            format!(
                "SELECT tg AS key, COUNT(*) AS count{from} CROSS JOIN LATERAL unnest({a}.tags) AS tg"
            ),
            format!(" GROUP BY tg ORDER BY COUNT(*) DESC, tg LIMIT {MAX_TAG_FACETS}")
        ),
        by(
            format!("SELECT {third} AS key, COUNT(*) AS count{from}"),
            " GROUP BY 1".to_string()
        ),
    )?;
    Ok(Counts {
        total,
        all,
        categories,
        tags,
        third,
    })
}

// ---------------------------------------------------------------- materials

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialArea {
    /// 教材參考: platform materials.
    Reference,
    /// 平台教材 as teachers pick it: the platform materials that are exam papers.
    Papers,
    /// 我的教材: the teacher's own materials.
    Mine(i64),
    /// The admin list: every platform material (same rows as `Reference`).
    Admin,
}

#[derive(Debug, Clone)]
pub struct MaterialQuery {
    pub area: MaterialArea,
    pub q: Query,
    /// The search text as typed (trimmed), for the query embedding.
    pub q_text: String,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub file_type: Option<String>,
    pub fits_lesson: bool,
    pub sort: Sort,
    pub cursor: Option<Cursor>,
    pub limit: i64,
}

/// What a material search looks in. A category or a tag says what the file is, so it weighs
/// more than the note and the text.
const MATERIAL_FIELDS: [Field<'static>; 5] = [
    Field::text("title", "m.title", weight::TITLE),
    Field::text("category", "m.category", weight::LABEL),
    Field::tags("tags", "m.tags", weight::LABEL),
    Field::text("note", "COALESCE(m.source_note, '')", weight::SUMMARY),
    Field::text("text", "m.text", weight::BODY),
];

impl MaterialQuery {
    /// `GET /api/browse/materials`: `area=reference|papers|mine` (default `reference`), `q`, `category`,
    /// `tag` (repeatable; all must match), `file_type`, `fits_lesson=true`,
    /// `sort=relevance|new|title` (relevance while `q` has terms, else new), `cursor`,
    /// `limit` (24; at most 60).
    pub fn teacher(params: &Params, teacher_id: i64) -> AppResult<Self> {
        let area = match params.get("area") {
            None | Some("reference") => MaterialArea::Reference,
            Some("papers") => MaterialArea::Papers,
            Some("mine") => MaterialArea::Mine(teacher_id),
            Some(_) => {
                return Err(AppError::bad_request(
                    "area 需為 reference、papers 或 mine。",
                ))
            }
        };
        Self::parse(params, area)
    }

    /// The admin list (`GET /api/admin/library?kind=materials`): every platform material.
    pub fn admin(params: &Params) -> AppResult<Self> {
        Self::parse(params, MaterialArea::Admin)
    }

    fn parse(params: &Params, area: MaterialArea) -> AppResult<Self> {
        let file_type = params.get("file_type").map(str::to_string);
        if let Some(t) = &file_type {
            if !FILE_TYPES.contains(&t.as_str()) {
                return Err(AppError::bad_request(format!(
                    "file_type 需為 {} 其中之一。",
                    FILE_TYPES.join("、")
                )));
            }
        }
        let q = params.search();
        let sort = params.sort(&q)?;
        Ok(Self {
            area,
            q,
            q_text: params
                .get("q")
                .unwrap_or_default()
                .chars()
                .take(search::MAX_QUERY_CHARS)
                .collect(),
            category: params.get("category").map(str::to_string),
            tags: params.tags(),
            file_type,
            fits_lesson: params.flag("fits_lesson")?,
            sort,
            cursor: params.cursor(sort)?,
            limit: params.limit()?,
        })
    }

    /// `WHERE` for the area alone.
    fn push_area(&self, qb: &mut QueryBuilder<'_, Postgres>) {
        qb.push(" WHERE m.purpose = 'material' AND ");
        match self.area {
            MaterialArea::Reference | MaterialArea::Admin => {
                qb.push("m.scope = 'platform'");
            }
            MaterialArea::Papers => {
                qb.push(
                    "m.scope = 'platform' AND EXISTS (SELECT 1 FROM exam_files f
                      WHERE f.material_id = m.id AND f.paper)",
                );
            }
            MaterialArea::Mine(teacher_id) => {
                qb.push("m.scope = 'personal' AND m.teacher_id = ");
                qb.push_bind(teacher_id);
            }
        }
    }

    /// `WHERE` for the area and the search (what the facets count over). `similar` are the
    /// materials that join the keyword matches by similarity.
    fn push_base(&self, qb: &mut QueryBuilder<'_, Postgres>, similar: &[i64]) {
        self.push_area(qb);
        if similar.is_empty() {
            self.q.push_filter(qb, &MATERIAL_FIELDS);
        } else {
            // `true AND (keywords) OR id = ANY(..)`: AND binds first.
            qb.push(" AND (true");
            self.q.push_filter(qb, &MATERIAL_FIELDS);
            qb.push(" OR m.id = ANY(");
            qb.push_bind(similar.to_vec());
            qb.push("))");
        }
    }

    /// The other filters.
    fn push_filters(&self, qb: &mut QueryBuilder<'_, Postgres>) {
        if let Some(category) = &self.category {
            qb.push(" AND m.category = ");
            qb.push_bind(category.clone());
        }
        if !self.tags.is_empty() {
            qb.push(" AND m.tags @> ");
            qb.push_bind(self.tags.clone());
        }
        if let Some(file_type) = &self.file_type {
            qb.push(format!(" AND {FILE_TYPE_SQL} = "));
            qb.push_bind(file_type.clone());
        }
        if self.fits_lesson {
            qb.push(
                " AND m.text_status = 'ready'
                  AND jsonb_array_length(m.paragraphs) >= 1",
            );
        }
    }
}

/// The semantic side of a material search.
struct Semantic {
    /// The nearest materials, best first (all of them take part in the vector ranking).
    hits: Vec<Similar>,
    /// Those that join the results without matching by keyword.
    only: Vec<Similar>,
}

impl MaterialQuery {
    /// The nearest materials to the search text in the area searched, when the search has terms
    /// and embeddings are on and usable. Any failure means `None` (keyword search only), never an
    /// error.
    async fn semantic(&self, db: &PgPool, embedder: &Embedder) -> Option<Semantic> {
        if self.q.is_empty() {
            return None;
        }
        let owner = match self.area {
            MaterialArea::Mine(id) => Some(id),
            MaterialArea::Reference | MaterialArea::Papers | MaterialArea::Admin => None,
        };
        let hits = material_embeddings::similar(db, embedder, &self.q_text, owner).await?;
        // How many materials the keywords find, and which of the candidates are among them.
        let mut qb = QueryBuilder::new("SELECT m.id FROM materials m WHERE m.id = ANY(");
        qb.push_bind(hits.iter().map(|h| h.id).collect::<Vec<i64>>());
        qb.push(")");
        self.q.push_filter(&mut qb, &MATERIAL_FIELDS);
        let mut count = QueryBuilder::new("SELECT COUNT(*) FROM materials m");
        self.push_area(&mut count);
        self.q.push_filter(&mut count, &MATERIAL_FIELDS);
        let found = tokio::try_join!(
            qb.build_query_scalar::<i64>().fetch_all(db),
            count.build_query_scalar::<i64>().fetch_one(db),
        );
        let (matched, total) = match found {
            Ok((ids, total)) => (ids.into_iter().collect::<HashSet<i64>>(), total),
            Err(e) => {
                tracing::warn!(error = %e, "material search: keyword check failed; keyword only");
                return None;
            }
        };
        let only = material_embeddings::semantic_only(&hits, &matched, total);
        Some(Semantic { hits, only })
    }
}

/// A card's `match` when it is in the results by similarity only.
fn similar_match(passage: &str) -> search::Match {
    search::Match {
        fields: vec!["similar"],
        snippet: material_embeddings::passage_snippet(passage),
    }
}

/// One page of material cards with the facets and the total.
pub async fn materials(
    db: &PgPool,
    embedder: &Embedder,
    query: &MaterialQuery,
) -> AppResult<Page<MaterialCard, MaterialFacets>> {
    let admin = query.area == MaterialArea::Admin;
    // The teacher's own materials are never exam papers.
    if !matches!(query.area, MaterialArea::Mine(_)) {
        exam_files::sync(db).await?;
    }
    let semantic = query.semantic(db, embedder).await;
    let similar: Vec<i64> = semantic
        .as_ref()
        .map(|s| s.only.iter().map(|h| h.id).collect())
        .unwrap_or_default();
    let base = |qb: &mut QueryBuilder<'_, Postgres>| query.push_base(qb, &similar);
    let counts = facets(db, "m", " FROM materials m", FILE_TYPE_SQL, &base, |qb| {
        query.push_filters(qb)
    });
    let (rows, next_cursor, counts) = match (&semantic, query.sort) {
        (Some(semantic), Sort::Relevance) => {
            let (page, counts) = tokio::try_join!(fused_page(db, query, semantic, &base), async {
                counts.await.map_err(AppError::from)
            })?;
            (page.0, page.1, counts)
        }
        _ => {
            let mut qb = QueryBuilder::new(MATERIAL_COLUMNS);
            qb.push(", ");
            query.q.push_snippet(&mut qb, &MATERIAL_FIELDS, "text");
            qb.push(" AS snippet");
            qb.push(MATERIAL_FROM);
            base(&mut qb);
            query.push_filters(&mut qb);
            push_keyset(&mut qb, "m", &query.cursor);
            push_order(&mut qb, "m", query.sort, query.limit, &query.cursor, |qb| {
                query.q.push_score(qb, &MATERIAL_FIELDS)
            });
            let (rows, counts) = tokio::try_join!(
                async { qb.build_query_as::<MaterialCardRow>().fetch_all(db).await },
                counts,
            )?;
            let next_skip = skipped(&query.cursor) + query.limit;
            let (rows, next) = split_page(rows, query.limit, |r| r.cursor(query.sort, next_skip));
            (rows, next, counts)
        }
    };
    let Counts {
        total,
        all,
        categories,
        tags,
        third: file_types,
    } = counts;
    let passages: HashMap<i64, &str> = semantic
        .iter()
        .flat_map(|s| s.only.iter())
        .map(|h| (h.id, h.passage.as_str()))
        .collect();

    Ok(Page {
        items: rows
            .into_iter()
            .map(|r| {
                let passage = passages.get(&r.id).copied();
                let mut card = r.card(admin, &query.q);
                if let Some(passage) = passage {
                    card.matched = Some(similar_match(passage));
                }
                card
            })
            .collect(),
        next_cursor,
        facets: MaterialFacets {
            all,
            categories: order_categories(&REFERENCE_CATEGORIES, categories),
            tags,
            file_types: order_fixed(&FILE_TYPES, file_types),
        },
        total,
    })
}

/// A relevance page of a semantic search. Lists are small, so every matching row is read
/// (id, keyword score, date), ordered in Rust by fusing the keyword ranking (score, then
/// newest) with the vector ranking, cut at the cursor's offset, and only then are the cards
/// of the page fetched, in that order.
async fn fused_page(
    db: &PgPool,
    query: &MaterialQuery,
    semantic: &Semantic,
    base: &impl Fn(&mut QueryBuilder<'_, Postgres>),
) -> AppResult<(Vec<MaterialCardRow>, Option<String>)> {
    let mut qb = QueryBuilder::new("SELECT m.id, ");
    query.q.push_score(&mut qb, &MATERIAL_FIELDS);
    qb.push(" AS score, m.created_at FROM materials m");
    base(&mut qb);
    query.push_filters(&mut qb);
    let mut found: Vec<(i64, i32, DateTime<Utc>)> = qb.build_query_as().fetch_all(db).await?;

    let in_results: HashSet<i64> = found.iter().map(|r| r.0).collect();
    let by_similarity: HashSet<i64> = semantic.only.iter().map(|h| h.id).collect();
    found.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(b.0.cmp(&a.0)));
    // A row found by similarity only may still contain some of the words; it is not a
    // keyword match.
    let keyword: Vec<(i64, usize)> = found
        .iter()
        .filter(|r| !by_similarity.contains(&r.0))
        .map(|r| (r.0, r.1.max(0) as usize))
        .collect();
    let vector: Vec<(i64, f32)> = semantic
        .hits
        .iter()
        .filter(|h| in_results.contains(&h.id))
        .map(|h| (h.id, h.similarity))
        .collect();
    let order: Vec<i64> = search::fuse(&keyword, &vector)
        .into_iter()
        .map(|c| c.key)
        .collect();

    let skip = skipped(&query.cursor) as usize;
    let end = (skip + query.limit as usize).min(order.len());
    let ids: Vec<i64> = order.get(skip..end).unwrap_or_default().to_vec();
    let next = (order.len() > end).then(|| Cursor::Relevance(end as i64).encode());
    if ids.is_empty() {
        return Ok((Vec::new(), None));
    }

    let mut qb = QueryBuilder::new(MATERIAL_COLUMNS);
    qb.push(", ");
    query.q.push_snippet(&mut qb, &MATERIAL_FIELDS, "text");
    qb.push(" AS snippet");
    qb.push(MATERIAL_FROM);
    qb.push(" WHERE m.id = ANY(");
    qb.push_bind(ids.clone());
    qb.push(")");
    let mut rows: Vec<MaterialCardRow> = qb.build_query_as().fetch_all(db).await?;
    rows.sort_by_key(|r| ids.iter().position(|id| *id == r.id));
    Ok((rows, next))
}

// ---------------------------------------------------------------- templates

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateArea {
    /// 平台範本: platform templates that are `ready`.
    Platform,
    /// 我的範本: the teacher's own templates, any status.
    Mine(i64),
    /// The admin list: every platform template, any status.
    Admin,
}

#[derive(Debug, Clone)]
pub struct TemplateQuery {
    pub area: TemplateArea,
    pub q: Query,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub lang: Option<String>,
    pub sort: Sort,
    pub cursor: Option<Cursor>,
    pub limit: i64,
}

/// What a template search looks in (no full text): the title first, then what it is filed
/// under, then the file it was made from.
const TEMPLATE_FIELDS: [Field<'static>; 5] = [
    Field::text("title", "t.title", weight::TITLE),
    Field::text("category", "t.category", weight::LABEL),
    Field::tags("tags", "t.tags", weight::LABEL),
    Field::text(
        "kind",
        "COALESCE(v.content ->> 'worksheet_kind', '')",
        weight::LABEL,
    ),
    Field::text("material", "COALESCE(m.title, '')", weight::SUMMARY),
];

impl TemplateQuery {
    /// `GET /api/browse/templates`: `area=platform|mine` (default `platform`), `q`, `category`,
    /// `tag` (repeatable), `lang=英文|中文|中英並用`, `sort=relevance|new|title`, `cursor`, `limit`.
    pub fn teacher(params: &Params, teacher_id: i64) -> AppResult<Self> {
        let area = match params.get("area") {
            None | Some("platform") => TemplateArea::Platform,
            Some("mine") => TemplateArea::Mine(teacher_id),
            Some(_) => return Err(AppError::bad_request("area 需為 platform 或 mine。")),
        };
        Self::parse(params, area)
    }

    pub fn admin(params: &Params) -> AppResult<Self> {
        Self::parse(params, TemplateArea::Admin)
    }

    fn parse(params: &Params, area: TemplateArea) -> AppResult<Self> {
        let lang = params.get("lang").map(str::to_string);
        if let Some(l) = &lang {
            if !LANGS.contains(&l.as_str()) {
                return Err(AppError::bad_request(format!(
                    "lang 需為 {} 其中之一。",
                    LANGS.join("、")
                )));
            }
        }
        let q = params.search();
        let sort = params.sort(&q)?;
        Ok(Self {
            area,
            q,
            category: params.get("category").map(str::to_string),
            tags: params.tags(),
            lang,
            sort,
            cursor: params.cursor(sort)?,
            limit: params.limit()?,
        })
    }

    fn push_base(&self, qb: &mut QueryBuilder<'_, Postgres>) {
        qb.push(" WHERE ");
        match self.area {
            TemplateArea::Platform => {
                qb.push("t.scope = 'platform' AND t.status = 'ready'");
            }
            TemplateArea::Admin => {
                qb.push("t.scope = 'platform'");
            }
            TemplateArea::Mine(teacher_id) => {
                qb.push("t.scope = 'personal' AND t.teacher_id = ");
                qb.push_bind(teacher_id);
            }
        }
        self.q.push_filter(qb, &TEMPLATE_FIELDS);
    }

    fn push_filters(&self, qb: &mut QueryBuilder<'_, Postgres>) {
        if let Some(category) = &self.category {
            qb.push(" AND t.category = ");
            qb.push_bind(category.clone());
        }
        if !self.tags.is_empty() {
            qb.push(" AND t.tags @> ");
            qb.push_bind(self.tags.clone());
        }
        if let Some(lang) = &self.lang {
            qb.push(" AND v.content ->> 'instruction_language' = ");
            qb.push_bind(lang.clone());
        }
    }
}

/// One page of template cards with the facets and the total.
pub async fn templates(
    db: &PgPool,
    query: &TemplateQuery,
) -> AppResult<Page<TemplateCard, TemplateFacets>> {
    let admin = query.area == TemplateArea::Admin;
    let mut qb = QueryBuilder::new(format!("{TEMPLATE_COLUMNS}{TEMPLATE_FROM}"));
    query.push_base(&mut qb);
    query.push_filters(&mut qb);
    push_keyset(&mut qb, "t", &query.cursor);
    push_order(&mut qb, "t", query.sort, query.limit, &query.cursor, |qb| {
        query.q.push_score(qb, &TEMPLATE_FIELDS)
    });
    let (rows, counts) = tokio::try_join!(
        async { qb.build_query_as::<TemplateCardRow>().fetch_all(db).await },
        facets(
            db,
            "t",
            TEMPLATE_FROM,
            "v.content ->> 'instruction_language'",
            |qb| query.push_base(qb),
            |qb| query.push_filters(qb),
        ),
    )?;
    let next_skip = skipped(&query.cursor) + query.limit;
    let (rows, next_cursor) = split_page(rows, query.limit, |r| r.cursor(query.sort, next_skip));
    let Counts {
        total,
        all,
        categories,
        tags,
        third: langs,
    } = counts;

    Ok(Page {
        items: rows.into_iter().map(|r| r.card(admin, &query.q)).collect(),
        next_cursor,
        facets: TemplateFacets {
            all,
            categories: order_categories(&SAMPLE_CATEGORIES, categories),
            tags,
            langs: order_fixed(&LANGS, langs),
        },
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(pairs: &[(&str, &str)]) -> Params {
        Params(
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    #[test]
    fn cursors_round_trip_and_belong_to_their_sort() {
        let at = DateTime::from_timestamp_micros(1_763_280_000_123_456).unwrap();
        let c = Cursor::New(at, 42);
        assert_eq!(Cursor::parse(&c.encode(), Sort::New), Some(c.clone()));
        assert_eq!(Cursor::parse(&c.encode(), Sort::Title), None);
        let r = Cursor::Relevance(48);
        assert_eq!(r.encode(), "r.48");
        assert_eq!(Cursor::parse("r.48", Sort::Relevance), Some(r));
        assert_eq!(Cursor::parse("r.48", Sort::New), None);
        assert_eq!(Cursor::parse(&c.encode(), Sort::Relevance), None);
        assert_eq!(Cursor::parse("r.-1", Sort::Relevance), None);
        assert_eq!(Cursor::parse("r.x", Sort::Relevance), None);
        let t = Cursor::Title("學測 114. 英文".into(), 7);
        assert_eq!(Cursor::parse(&t.encode(), Sort::Title), Some(t));
        for junk in ["", "n", "n.1", "n.x.1", "t.zz.1", "x.1.1", "n.1.y"] {
            assert_eq!(Cursor::parse(junk, Sort::New), None, "{junk}");
        }
    }

    #[test]
    fn material_queries_are_parsed_and_checked() {
        let q = MaterialQuery::teacher(
            &params(&[
                ("area", "mine"),
                ("q", "  trust "),
                ("tag", "114"),
                ("tag", "試題"),
                ("tag", "114"),
                ("tag", " "),
                ("file_type", "pdf"),
                ("fits_lesson", "true"),
                ("limit", "500"),
            ]),
            9,
        )
        .unwrap();
        assert_eq!(q.area, MaterialArea::Mine(9));
        assert_eq!(q.q, Query::parse("trust"));
        assert_eq!(q.sort, Sort::Relevance);
        assert_eq!(q.tags, ["114", "試題"]);
        assert_eq!(q.limit, MAX_LIMIT);
        assert!(q.fits_lesson);
        let d = MaterialQuery::teacher(&params(&[]), 9).unwrap();
        assert_eq!(
            (d.area, d.limit, d.sort, d.fits_lesson),
            (MaterialArea::Reference, DEFAULT_LIMIT, Sort::New, false)
        );
        let sorted =
            |pairs: &[(&str, &str)]| MaterialQuery::teacher(&params(pairs), 9).unwrap().sort;
        assert_eq!(sorted(&[("q", "a"), ("sort", "new")]), Sort::New);
        assert_eq!(sorted(&[("q", "a"), ("sort", "title")]), Sort::Title);
        assert_eq!(sorted(&[("sort", "relevance")]), Sort::New);
        assert_eq!(sorted(&[("q", "、"), ("sort", "relevance")]), Sort::New);
        for bad in [
            ("area", "all"),
            ("file_type", "doc"),
            ("fits_lesson", "maybe"),
            ("limit", "x"),
            ("sort", "old"),
            ("cursor", "t.00.1"),
        ] {
            assert!(
                MaterialQuery::teacher(&params(&[bad]), 9).is_err(),
                "{bad:?}"
            );
        }
        assert!(TemplateQuery::teacher(&params(&[("lang", "日文")]), 1).is_err());
        assert_eq!(
            TemplateQuery::teacher(&params(&[("lang", "中英並用")]), 1)
                .unwrap()
                .lang
                .as_deref(),
            Some("中英並用")
        );
    }

    #[test]
    fn facets_keep_the_list_order() {
        let f = |k: &str, n: i64| FacetCount {
            key: k.into(),
            count: n,
        };
        let ordered = order_categories(
            &REFERENCE_CATEGORIES,
            vec![f("其他", 1), f("", 4), f("自訂", 2), f("學測英文", 3)],
        );
        let keys: Vec<&str> = ordered.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["學測英文", "其他", "自訂"]);
        let fixed = order_fixed(&FILE_TYPES, vec![f("text", 2), f("pdf", 1), f("link", 0)]);
        let keys: Vec<&str> = fixed.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["pdf", "text"]);
    }
}
