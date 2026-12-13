//! Knowledge base and vocabulary: what teachers can look up, and the read-only browse for
//! knowledge-base managers (docs/API.md「Phase 2.0：知識庫與詞彙」).
//!
//! * Teachers (any signed-in account): curriculum search. Curriculum text always comes from the
//!   database.
//! * Managers ([`Capability::ManageKnowledge`]): browse every knowledge item and vocabulary row,
//!   retired ones included. Imports live in `routes::admin`.

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Postgres, QueryBuilder};

use crate::auth::{valid_track, AuthTeacher, Capability};
use crate::db::escape_like;
use crate::error::{ApiQuery, AppError, AppResult};
use crate::retrieval::{self, CurriculumFilter};
use crate::search;
use crate::AppState;

const DEFAULT_LIMIT: i64 = 20;
const MAX_LIMIT: i64 = 100;

fn some_text(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn limit_of(limit: Option<i64>) -> i64 {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

/// The track to search: the caller's own unless a valid one is asked for (a teacher may teach
/// a class of another school type).
fn track_of(teacher: &AuthTeacher, track: Option<String>) -> AppResult<String> {
    match some_text(track) {
        None => Ok(teacher.track().to_string()),
        Some(t) if valid_track(&t) => Ok(t),
        Some(_) => Err(AppError::bad_request(
            "track 需為 general、vocational 或 comprehensive。",
        )),
    }
}

// ---------------------------------------------------------------- curriculum (teachers)

#[derive(Debug, Deserialize)]
pub struct CurriculumQuery {
    pub q: Option<String>,
    pub track: Option<String>,
    pub kind: Option<String>,
    pub stage: Option<String>,
    pub subject: Option<String>,
    pub limit: Option<i64>,
}

/// Curriculum items for a track, ranked by `q` — keywords, fused with embedding similarity
/// when an embedding model is configured (`method`) — or listed in code order without `q`. Defaults to senior-high items of English subjects; `stage=all` / `subject=all` widen.
pub async fn search_curriculum(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<CurriculumQuery>,
) -> AppResult<Json<Value>> {
    let track = track_of(&teacher, q.track)?;
    let kind = some_text(q.kind);
    if let Some(k) = &kind {
        if !matches!(k.as_str(), "learning_performance" | "learning_content") {
            return Err(AppError::bad_request(
                "kind 需為 learning_performance 或 learning_content。",
            ));
        }
    }
    let filter = CurriculumFilter {
        kind,
        stage: some_text(q.stage),
        subject: some_text(q.subject),
    };
    let query = q.q.unwrap_or_default();
    let limit = limit_of(q.limit) as usize;
    let found = retrieval::retrieve_curriculum_hybrid(
        &state.db,
        &state.embedder,
        &track,
        &filter,
        &query,
        limit,
    )
    .await?;
    let method = found.trace.method;
    let items = found.items;
    Ok(Json(json!({
        "track": track,
        "filter": {
            "kind": filter.kind,
            "stage": filter.stage.as_deref().unwrap_or(retrieval::SENIOR_HIGH_STAGE),
            "subject": match filter.subject.as_deref() {
                None => json!(retrieval::ENGLISH_SUBJECTS),
                Some(s) => json!(s),
            },
        },
        "ranked": method == retrieval::Method::Hybrid || !crate::text::tokenize(&query).is_empty(),
        "method": method,
        "items": items,
    })))
}

// ---------------------------------------------------------------- browse (managers)

#[derive(Debug, Deserialize)]
pub struct BrowseQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub track: Option<String>,
    pub kind: Option<String>,
    /// `active` (default) | `retired` | `all`
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct BrowseItem {
    item_code: String,
    version: i32,
    category: String,
    school_track: String,
    title: String,
    content: String,
    official_code: String,
    item_kind: String,
    strand_name: String,
    stage: String,
    subject: String,
    advanced: bool,
    recurring: bool,
    source_doc: String,
    source_version: String,
    source_page: String,
    source_sha256: String,
    import_batch_id: Option<i64>,
    created_at: chrono::DateTime<chrono::Utc>,
    retired_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The passage of `content` around the first search hit (selected only to build `match`).
    #[serde(skip)]
    content_snippet: Option<String>,
    /// Why the item is in the results; only while a search is active.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    #[sqlx(skip)]
    matched: Option<search::Match>,
}

fn status_of(status: Option<String>) -> AppResult<Option<bool>> {
    match some_text(status).as_deref() {
        None | Some("active") => Ok(Some(false)),
        Some("retired") => Ok(Some(true)),
        Some("all") => Ok(None),
        Some(_) => Err(AppError::bad_request(
            "status 需為 active、retired 或 all。",
        )),
    }
}

/// The searched fields of a knowledge item (docs/SEARCH.md). Both codes are the `code` field.
const ITEM_FIELDS: [search::Field<'static>; 5] = [
    search::Field::text("code", "item_code", search::weight::CODE),
    search::Field::text("code", "official_code", search::weight::CODE),
    search::Field::text("title", "title", search::weight::TITLE),
    search::Field::text("category", "category", search::weight::LABEL),
    search::Field::text("text", "content", search::weight::BODY),
];

struct ItemFilter<'a> {
    retired: Option<bool>,
    category: Option<&'a str>,
    track: Option<&'a str>,
    kind: Option<&'a str>,
}

/// ` WHERE ...` of the browse list: the filters, then the search words.
fn push_item_where<'a>(
    qb: &mut QueryBuilder<'a, Postgres>,
    f: &ItemFilter<'a>,
    words: &search::Query,
) {
    qb.push(" WHERE (");
    qb.push_bind(f.retired);
    qb.push("::bool IS NULL OR (retired_at IS NOT NULL) = ");
    qb.push_bind(f.retired);
    for (value, column) in [
        (f.category, "category"),
        (f.track, "school_track"),
        (f.kind, "item_kind"),
    ] {
        qb.push(") AND (");
        qb.push_bind(value);
        qb.push(format!("::text IS NULL OR {column} = "));
        qb.push_bind(value);
    }
    qb.push(")");
    words.push_filter(qb, &ITEM_FIELDS);
}

/// Read-only list of knowledge items (every category), filtered and paged. With search words
/// every word must occur in the codes, title, category or text; the best matches come first,
/// then the import order.
pub async fn browse_items(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<BrowseQuery>,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::ManageKnowledge)?;
    let retired = status_of(q.status)?;
    let words = search::Query::parse(q.q.as_deref().unwrap_or_default());
    let (category, track, kind) = (some_text(q.category), some_text(q.track), some_text(q.kind));
    let filter = ItemFilter {
        retired,
        category: category.as_deref(),
        track: track.as_deref(),
        kind: kind.as_deref(),
    };
    let mut count = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM knowledge_items");
    push_item_where(&mut count, &filter, &words);
    let total: i64 = count.build_query_scalar().fetch_one(&state.db).await?;
    let mut list = QueryBuilder::<Postgres>::new(
        "SELECT item_code, version, category, school_track, title, content, official_code,
                item_kind, strand_name, stage, subject, advanced, recurring, source_doc,
                source_version, source_page, source_sha256, import_batch_id, created_at,
                retired_at, ",
    );
    words.push_snippet(&mut list, &ITEM_FIELDS, "text");
    list.push(" AS content_snippet FROM knowledge_items");
    push_item_where(&mut list, &filter, &words);
    list.push(" ORDER BY ");
    if !words.is_empty() {
        words.push_score(&mut list, &ITEM_FIELDS);
        list.push(" DESC, ");
    }
    list.push("id LIMIT ");
    list.push_bind(limit_of(q.limit));
    list.push(" OFFSET ");
    list.push_bind(q.offset.unwrap_or(0).max(0));
    let mut items: Vec<BrowseItem> = list.build_query_as().fetch_all(&state.db).await?;
    for item in &mut items {
        let codes = format!("{} {}", item.item_code, item.official_code);
        item.matched = words.explain(
            &[
                ("code", codes.as_str()),
                ("title", item.title.as_str()),
                ("category", item.category.as_str()),
            ],
            &[],
            Some(("text", item.content_snippet.take())),
        );
    }
    Ok(Json(json!({ "total": total, "items": items })))
}

#[derive(Debug, Deserialize)]
pub struct VocabularyBrowseQuery {
    /// Matches the start of a word form or of the printed entry.
    pub q: Option<String>,
    /// 1–6, or `appendix`.
    pub level: Option<String>,
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct BrowseWord {
    word: String,
    headword: String,
    level: Option<i16>,
    pos: String,
    kind: String,
    appendix_category: String,
    list_version: String,
    source_doc: String,
    source_page: String,
    source_sha256: String,
    version: i32,
    import_batch_id: Option<i64>,
    retired_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Read-only list of vocabulary rows, filtered and paged.
pub async fn browse_vocabulary(
    State(state): State<AppState>,
    teacher: AuthTeacher,
    ApiQuery(q): ApiQuery<VocabularyBrowseQuery>,
) -> AppResult<Json<Value>> {
    teacher.require(Capability::ManageKnowledge)?;
    let retired = status_of(q.status)?;
    let pattern = some_text(q.q).map(|s| format!("{}%", escape_like(&s)));
    let (level, appendix): (Option<i16>, bool) = match some_text(q.level).as_deref() {
        None => (None, false),
        Some("appendix") => (None, true),
        Some(l) => match l.parse::<i16>() {
            Ok(n) if (1..=6).contains(&n) => (Some(n), false),
            _ => return Err(AppError::bad_request("level 需為 1 到 6 或 appendix。")),
        },
    };
    const WHERE: &str = "($1::bool IS NULL OR (retired_at IS NOT NULL) = $1)
        AND ($2::text IS NULL OR word ILIKE $2 OR headword ILIKE $2)
        AND ($3::smallint IS NULL OR level = $3)
        AND (NOT $4 OR kind = 'appendix')";
    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM vocabulary_items WHERE {WHERE}"
    ))
    .bind(retired)
    .bind(&pattern)
    .bind(level)
    .bind(appendix)
    .fetch_one(&state.db)
    .await?;
    let items: Vec<BrowseWord> = sqlx::query_as(&format!(
        "SELECT word, headword, level, pos, kind, appendix_category, list_version, source_doc,
                source_page, source_sha256, version, import_batch_id, retired_at
           FROM vocabulary_items WHERE {WHERE}
          ORDER BY lower(word), id LIMIT $5 OFFSET $6"
    ))
    .bind(retired)
    .bind(&pattern)
    .bind(level)
    .bind(appendix)
    .bind(limit_of(q.limit))
    .bind(q.offset.unwrap_or(0).max(0))
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({ "total": total, "items": items })))
}
