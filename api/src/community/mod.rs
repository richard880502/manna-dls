//! 社群 (phase 1, docs/COMMUNITY.md): a teacher opts in to share a worksheet; the other teachers
//! can browse it, save it and remix it into a private copy.
//!
//! What this module never hands out, whatever the caller asks: the owner's `teacher_id`, the
//! research id of an owner who shares anonymously, the owner's other worksheets, lessons, classes,
//! material library, requests, 備課對話, memory or AI logs. A shared worksheet is only ever read
//! as its student sheet (what is printed), and a remix copies the document without any of those
//! links ([`remix`]).

pub mod compose;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Postgres, QueryBuilder};

use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::search;
use crate::validation::max_chars_400;
use crate::worksheet::assemble::{project, Sheet};
use crate::worksheet::images::{self, SlotState};
use crate::worksheet::material::{MaterialSource, SOURCE_PASTED};
use crate::worksheet::store;
use crate::worksheet::template::store as template_store;
use crate::worksheet::template::{
    scaffold_kinds, SupportRole, WsTemplate, WsTemplateSection, WsTemplateSupport,
    MAX_INSTRUCTION_STYLE_CHARS, MAX_ITEM_PATTERN_CHARS, MAX_SECTIONS, MAX_SUPPORTS,
    MAX_SUPPORT_HEADING_CHARS, MAX_SUPPORT_PATTERN_CHARS, MAX_TITLE_CHARS,
};
use crate::worksheet::{
    auto_filename, student_tasks, Audience, Content, Level, Settings, ANSWER_FORMATS,
    GENERATION_OPTIONS,
};
use crate::AppState;

pub const MSG_DISABLED: &str = "社群功能目前沒有開放。";
pub const MSG_NOT_FOUND: &str = "找不到這份分享的學習單，它可能已經取消分享。";
/// What a worksheet's owner is called when they chose to be anonymous.
pub const ANONYMOUS_NAME: &str = "一位老師";

pub const DEFAULT_LIMIT: i64 = 24;
pub const MAX_LIMIT: i64 = 60;
const MAX_QUERY_CHARS: usize = 100;
/// A cover shows the top of the worksheet: this many blocks, this many questions in each.
const COVER_BLOCKS: usize = 2;
const COVER_ITEMS: usize = 3;
const COVER_WORDS: usize = 6;

/// Every community endpoint calls this first: with the switch off nothing is read or written.
pub async fn require_enabled(db: &PgPool) -> AppResult<()> {
    if crate::settings::community_enabled(db).await? {
        Ok(())
    } else {
        Err(AppError::Unavailable(MSG_DISABLED.into()))
    }
}

// ---------------------------------------------------------------- sharing

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareName {
    /// The owner's research id is shown.
    Code,
    /// 「一位老師」 is shown.
    Anonymous,
}

impl ShareName {
    fn as_str(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Anonymous => "anonymous",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s {
            "code" => Some(Self::Code),
            "anonymous" => Some(Self::Anonymous),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareRequest {
    pub shared: bool,
    /// Required when sharing for the first time: the choice is the teacher's, there is no default.
    #[serde(default)]
    pub name: Option<ShareName>,
    /// Default: allowed for a new share, unchanged for a share that is updated.
    #[serde(default)]
    pub allow_remix: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct ShareState {
    pub id: i64,
    pub shared: bool,
    pub shared_at: Option<DateTime<Utc>>,
    pub name: Option<ShareName>,
    pub allow_remix: bool,
}

#[derive(sqlx::FromRow)]
struct ShareRow {
    generated: bool,
    shared_at: Option<DateTime<Utc>>,
    share_name: Option<String>,
    allow_remix: bool,
}

/// Shares, updates or withdraws one of the caller's own worksheets. Unsharing is immediate: every
/// read of the community checks `shared_at`.
pub async fn set_share(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    req: ShareRequest,
) -> AppResult<ShareState> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    // Only the owner finds it (a 404 for anybody else, like every other worksheet endpoint).
    let current: Option<ShareRow> = sqlx::query_as(
        "SELECT generated, shared_at, share_name, share_allow_remix AS allow_remix FROM worksheets
          WHERE id = $1 AND teacher_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(ShareRow {
        generated,
        shared_at,
        share_name: name,
        allow_remix,
    }) = current
    else {
        return Err(AppError::not_found("找不到這份學習單。"));
    };
    let name = name.as_deref().and_then(ShareName::parse);
    if !req.shared {
        if shared_at.is_some() {
            sqlx::query("UPDATE worksheets SET shared_at = NULL, share_name = NULL WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            log_usage(
                &mut *tx,
                teacher_id,
                "community_unshare",
                json!({"worksheet_id": id}),
            )
            .await?;
        }
        tx.commit().await?;
        return Ok(ShareState {
            id,
            shared: false,
            shared_at: None,
            name: None,
            allow_remix,
        });
    }
    if !generated {
        return Err(AppError::Conflict(
            "這份學習單還沒有內容，產生之後才能分享。".into(),
        ));
    }
    let update = shared_at.is_some();
    let Some(name) = req.name.or(name) else {
        return Err(AppError::bad_request(
            "分享時請選擇顯示的名字：name 需為 code 或 anonymous。",
        ));
    };
    let allow_remix = req
        .allow_remix
        .unwrap_or(if update { allow_remix } else { true });
    let shared_at: DateTime<Utc> = sqlx::query_scalar(
        "UPDATE worksheets SET shared_at = COALESCE(shared_at, now()), share_name = $2,
                share_allow_remix = $3
          WHERE id = $1 RETURNING shared_at",
    )
    .bind(id)
    .bind(name.as_str())
    .bind(allow_remix)
    .fetch_one(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "community_share",
        json!({"worksheet_id": id, "name": name, "allow_remix": allow_remix, "update": update}),
    )
    .await?;
    tx.commit().await?;
    Ok(ShareState {
        id,
        shared: true,
        shared_at: Some(shared_at),
        name: Some(name),
        allow_remix,
    })
}

// ---------------------------------------------------------------- cards

/// What a card and the preview header say about a shared worksheet. No id of anybody.
#[derive(Debug, Serialize)]
pub struct Meta {
    pub id: i64,
    pub title: String,
    /// The research id (the owner chose 代號) or 「一位老師」.
    pub owner_name: String,
    pub shared_at: DateTime<Utc>,
    pub saves: i64,
    pub remixes: i64,
    pub is_mine: bool,
    pub saved: bool,
    pub allow_remix: bool,
    /// `worksheet`, `comprehension` or `tiered`: the kind of worksheet.
    pub output: Option<String>,
    pub levels: Vec<Level>,
}

#[derive(Debug, Serialize)]
pub struct Card {
    #[serde(flatten)]
    pub meta: Meta,
    /// The top of the student sheet (a few questions, no answers, no pictures), to be drawn small.
    pub cover: Option<Sheet>,
    /// 我的收藏 only: when the teacher saved it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at: Option<DateTime<Utc>>,
    /// Why the card is in the results (the fields the search words occur in); only while a
    /// search is active.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<search::Match>,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub items: Vec<Card>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    /// 我的收藏 only: saved worksheets that are not available now (withdrawn or deleted).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<i64>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Newest,
    Remixed,
    Saved,
    /// Best match first (needs search words; without them it is `newest`).
    Relevance,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// Search words (docs/SEARCH.md): every word must occur in the title, the material kinds,
    /// tasks or the objectives.
    pub q: Option<String>,
    /// Default: `relevance` while `q` has words, `newest` otherwise.
    pub sort: Option<Sort>,
    /// `worksheet`, `comprehension` or `tiered`.
    pub output: Option<String>,
    /// `basic`, `standard` or `advanced`: worksheets that have this version.
    pub level: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// The student sheet of the first version, cut to the top of the page.
fn cover(title: &str, content: &Content) -> Option<Sheet> {
    let level = *content.levels.first()?;
    let mut sheet = project(title, content, level, Audience::Student);
    if sheet.blocks.is_empty() {
        return None;
    }
    sheet.blocks.truncate(COVER_BLOCKS);
    for b in &mut sheet.blocks {
        b.items.truncate(COVER_ITEMS);
        b.vocabulary.truncate(COVER_WORDS);
        b.images.clear();
        b.glosses.clear();
    }
    sheet.end_words.clear();
    Some(sheet)
}

fn content_of(value: serde_json::Value) -> Content {
    serde_json::from_value(value).unwrap_or_default()
}

pub(crate) fn owner_name(code: Option<String>) -> String {
    code.unwrap_or_else(|| ANONYMOUS_NAME.to_string())
}

/// The research id of the owner `w` (aliased `t` for its teacher) when it chose to show one.
macro_rules! owner_code {
    () => {
        "CASE WHEN w.share_name = 'code' THEN t.research_id END"
    };
}

pub(crate) const OWNER_CODE: &str = owner_code!();

const CARD_COLUMNS: &str = concat!(
    "w.id, w.title, w.shared_at, w.share_allow_remix AS allow_remix,
        ",
    owner_code!(),
    " AS owner_code,
        (w.teacher_id = $1) AS is_mine, w.settings ->> 'output' AS output,
        (SELECT COUNT(*) FROM worksheet_saves s WHERE s.worksheet_id = w.id) AS saves,
        (SELECT COUNT(*) FROM worksheets r WHERE r.remixed_from = w.id)
          + (SELECT COUNT(*) FROM worksheet_compose_sources c WHERE c.source_id = w.id) AS remixes,
        EXISTS (SELECT 1 FROM worksheet_saves s
                 WHERE s.worksheet_id = w.id AND s.teacher_id = $1) AS saved,
        v.content"
);

const CARD_FROM: &str = "FROM worksheets w
        JOIN teachers t ON t.id = w.teacher_id
        JOIN LATERAL (SELECT content FROM worksheet_versions
                       WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE";

/// Shared, not deleted: the only worksheets the community ever shows.
/// `alias` is empty for a query over `worksheets` alone.
pub(crate) fn visible(alias: &str) -> String {
    let p = if alias.is_empty() {
        String::new()
    } else {
        format!("{alias}.")
    };
    format!("{p}shared_at IS NOT NULL AND {p}deleted_at IS NULL")
}

#[derive(sqlx::FromRow)]
struct CardRow {
    id: i64,
    title: String,
    owner_code: Option<String>,
    shared_at: DateTime<Utc>,
    saves: i64,
    remixes: i64,
    is_mine: bool,
    saved: bool,
    allow_remix: bool,
    output: Option<String>,
    content: serde_json::Value,
    saved_at: Option<DateTime<Utc>>,
    total: i64,
    /// Selected by the list only: the labels and the objectives the search looks in.
    #[sqlx(default)]
    labels: Vec<String>,
    #[sqlx(default)]
    objectives: String,
}

struct CardParts {
    meta: Meta,
    content: Content,
    saved_at: Option<DateTime<Utc>>,
    total: i64,
    labels: Vec<String>,
    objectives: String,
}

impl CardRow {
    fn parts(self) -> CardParts {
        let content = content_of(self.content);
        CardParts {
            meta: Meta {
                id: self.id,
                title: self.title,
                owner_name: owner_name(self.owner_code),
                shared_at: self.shared_at,
                saves: self.saves,
                remixes: self.remixes,
                is_mine: self.is_mine,
                saved: self.saved,
                allow_remix: self.allow_remix,
                output: self.output,
                levels: content.levels.clone(),
            },
            saved_at: self.saved_at,
            total: self.total,
            labels: self.labels,
            objectives: self.objectives,
            content,
        }
    }
}

fn clamp(q: &Query) -> (i64, i64) {
    (
        q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT),
        q.offset.unwrap_or(0).max(0),
    )
}

/// The searched fields of a worksheet card (docs/SEARCH.md). `w` is the worksheet; only its
/// short descriptive fields, never the document text.
const LABELS: &str = "ARRAY(SELECT jsonb_array_elements_text(
        COALESCE(w.settings -> 'material_types', '[]'::jsonb)
        || COALESCE(w.settings -> 'student_tasks', '[]'::jsonb)))";
const OBJECTIVES: &str = "concat_ws(' ', COALESCE(w.settings ->> 'content_objective',
                                     w.settings ->> 'objective'),
                          w.settings ->> 'language_objective')";
const FIELDS: [search::Field<'static>; 3] = [
    search::Field::text("title", "w.title", search::weight::TITLE),
    search::Field::tags("labels", LABELS, search::weight::LABEL),
    search::Field::text("objectives", OBJECTIVES, search::weight::SUMMARY),
];

fn check_query(q: &Query) -> AppResult<(search::Query, Option<&str>, Option<&str>)> {
    let text = q.q.as_deref().map(str::trim).filter(|t| !t.is_empty());
    max_chars_400("搜尋字", text.unwrap_or_default(), MAX_QUERY_CHARS)?;
    let output = q.output.as_deref().filter(|o| !o.is_empty());
    if output.is_some_and(|o| crate::worksheet::Output::parse(o).is_none()) {
        return Err(AppError::bad_request(
            "output 需為 worksheet、comprehension 或 tiered。",
        ));
    }
    let level = q.level.as_deref().filter(|l| !l.is_empty());
    if level.is_some_and(|l| Level::parse(l).is_none()) {
        return Err(AppError::bad_request(
            "level 需為 basic、standard 或 advanced。",
        ));
    }
    Ok((
        search::Query::parse(text.unwrap_or_default()),
        output,
        level,
    ))
}

fn explain(
    words: &search::Query,
    title: &str,
    labels: &[String],
    objectives: &str,
) -> Option<search::Match> {
    words.explain(
        &[("title", title), ("objectives", objectives)],
        &[("labels", labels)],
        None,
    )
}

async fn page(db: &PgPool, viewer: i64, q: &Query, saved_only: bool) -> AppResult<Page> {
    let (words, output, level) = check_query(q)?;
    let (limit, offset) = clamp(q);
    let relevance = !words.is_empty() && q.sort.is_none_or(|sort| sort == Sort::Relevance);
    let order = if saved_only {
        "ss.created_at DESC, w.id DESC"
    } else {
        match q.sort.unwrap_or_default() {
            Sort::Newest | Sort::Relevance => "w.shared_at DESC, w.id DESC",
            Sort::Remixed => "remixes DESC, w.shared_at DESC, w.id DESC",
            Sort::Saved => "saves DESC, w.shared_at DESC, w.id DESC",
        }
    };
    // The viewer is a number, so it goes in as text and the columns keep their `$1`.
    let me = viewer.to_string();
    let (saved_col, saved_join) = if saved_only {
        (
            "ss.created_at",
            "JOIN worksheet_saves ss ON ss.worksheet_id = w.id AND ss.teacher_id = $1",
        )
    } else {
        ("NULL::timestamptz", "")
    };
    let visible_sql = visible("w");
    let head = format!(
        "SELECT {CARD_COLUMNS}, {saved_col} AS saved_at, {LABELS} AS labels,
                {OBJECTIVES} AS objectives, COUNT(*) OVER () AS total
           {CARD_FROM} {saved_join}
          WHERE {visible_sql} AND ("
    )
    .replace("$1", &me);
    let mut qb = QueryBuilder::<Postgres>::new(head);
    qb.push_bind(output);
    qb.push("::TEXT IS NULL OR w.settings ->> 'output' = ");
    qb.push_bind(output);
    qb.push(") AND (");
    qb.push_bind(level);
    qb.push("::TEXT IS NULL OR jsonb_exists(v.content -> 'levels', ");
    qb.push_bind(level);
    qb.push("))");
    words.push_filter(&mut qb, &FIELDS);
    qb.push(" ORDER BY ");
    if relevance {
        words.push_score(&mut qb, &FIELDS);
        qb.push(" DESC, ");
    }
    qb.push(order);
    qb.push(" LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);
    let rows: Vec<CardRow> = qb.build_query_as().fetch_all(db).await?;
    let mut total = 0;
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let row = r.parts();
        total = row.total;
        let cover = cover(&row.meta.title, &row.content);
        let matched = explain(&words, &row.meta.title, &row.labels, &row.objectives);
        items.push(Card {
            meta: row.meta,
            cover,
            saved_at: row.saved_at,
            matched,
        });
    }
    let unavailable = if saved_only {
        Some(
            sqlx::query_scalar(
                format!(
                    "SELECT COUNT(*) FROM worksheet_saves ss
                   JOIN worksheets w ON w.id = ss.worksheet_id
                  WHERE ss.teacher_id = $1 AND NOT ({})",
                    visible("w")
                )
                .as_str(),
            )
            .bind(viewer)
            .fetch_one(db)
            .await?,
        )
    } else {
        None
    };
    Ok(Page {
        items,
        total,
        limit,
        offset,
        unavailable,
    })
}

/// 探索: the shared worksheets of every teacher, the caller's own included (marked `is_mine`).
pub async fn explore(state: &AppState, viewer: i64, q: &Query) -> AppResult<Page> {
    require_enabled(&state.db).await?;
    page(&state.db, viewer, q, false).await
}

/// 我的收藏: what the caller saved and is still shared, newest save first.
pub async fn saved(state: &AppState, viewer: i64, q: &Query) -> AppResult<Page> {
    require_enabled(&state.db).await?;
    page(&state.db, viewer, q, true).await
}

// ---------------------------------------------------------------- my shares

/// One of the caller's own worksheets in 我的分享.
#[derive(Debug, Serialize)]
pub struct Mine {
    pub id: i64,
    pub title: String,
    pub updated_at: DateTime<Utc>,
    pub shared: bool,
    pub shared_at: Option<DateTime<Utc>>,
    pub name: Option<ShareName>,
    pub allow_remix: bool,
    pub saves: i64,
    pub remixes: i64,
    pub output: Option<String>,
    pub levels: Vec<Level>,
    pub cover: Option<Sheet>,
    /// Why the worksheet is in the results; only while a search is active.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<search::Match>,
}

#[derive(Debug, Serialize)]
pub struct MinePage {
    pub items: Vec<Mine>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[derive(sqlx::FromRow)]
struct MineRow {
    id: i64,
    title: String,
    updated_at: DateTime<Utc>,
    shared_at: Option<DateTime<Utc>>,
    share_name: Option<String>,
    share_allow_remix: bool,
    output: Option<String>,
    saves: i64,
    remixes: i64,
    content: serde_json::Value,
    labels: Vec<String>,
    objectives: String,
    total: i64,
}

/// The caller's worksheets that have content (the ones that can be shared), newest edit first.
pub async fn mine(state: &AppState, teacher_id: i64, q: &Query) -> AppResult<MinePage> {
    require_enabled(&state.db).await?;
    let (words, _, _) = check_query(q)?;
    let (limit, offset) = clamp(q);
    let mut qb = QueryBuilder::<Postgres>::new(format!(
        "SELECT w.id, w.title, w.updated_at, w.shared_at, w.share_name, w.share_allow_remix,
                w.settings ->> 'output' AS output,
                (SELECT COUNT(*) FROM worksheet_saves s WHERE s.worksheet_id = w.id) AS saves,
                (SELECT COUNT(*) FROM worksheets r WHERE r.remixed_from = w.id)
                  + (SELECT COUNT(*) FROM worksheet_compose_sources c WHERE c.source_id = w.id) AS remixes,
                v.content, {LABELS} AS labels, {OBJECTIVES} AS objectives,
                COUNT(*) OVER () AS total
           FROM worksheets w
           JOIN LATERAL (SELECT content FROM worksheet_versions
                          WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE
          WHERE w.teacher_id = "
    ));
    qb.push_bind(teacher_id);
    qb.push(" AND w.deleted_at IS NULL AND w.generated");
    words.push_filter(&mut qb, &FIELDS);
    qb.push(" ORDER BY ");
    if !words.is_empty() {
        words.push_score(&mut qb, &FIELDS);
        qb.push(" DESC, ");
    }
    qb.push("w.updated_at DESC, w.id DESC LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);
    let rows: Vec<MineRow> = qb.build_query_as().fetch_all(&state.db).await?;
    let mut total = 0;
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        total = r.total;
        let content = content_of(r.content);
        let matched = explain(&words, &r.title, &r.labels, &r.objectives);
        items.push(Mine {
            id: r.id,
            cover: cover(&r.title, &content),
            title: r.title,
            updated_at: r.updated_at,
            shared: r.shared_at.is_some(),
            shared_at: r.shared_at,
            name: r.share_name.as_deref().and_then(ShareName::parse),
            allow_remix: r.share_allow_remix,
            saves: r.saves,
            remixes: r.remixes,
            output: r.output,
            levels: content.levels,
            matched,
        });
    }
    Ok(MinePage {
        items,
        total,
        limit,
        offset,
    })
}

// ---------------------------------------------------------------- preview

#[derive(Debug, Serialize)]
pub struct Preview {
    #[serde(flatten)]
    pub meta: Meta,
    pub level: Level,
    /// The student version: what is printed on the worksheet, nothing else.
    pub sheet: Sheet,
    /// The blocks that version prints, in order: what 挑大題 offers (compose.rs).
    pub blocks: Vec<compose::PrintedBlock>,
}

async fn visible_meta(db: &PgPool, viewer: i64, id: i64) -> AppResult<(Meta, Content)> {
    let sql = format!(
        "SELECT {CARD_COLUMNS}, NULL::timestamptz AS saved_at, 1::BIGINT AS total
           {CARD_FROM} WHERE w.id = $2 AND {}",
        visible("w")
    );
    let row: CardRow = sqlx::query_as(&sql)
        .bind(viewer)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let row = row.parts();
    Ok((row.meta, row.content))
}

/// Read-only content of one shared worksheet: its student sheet at `level` (the first version
/// when none is asked for), with the pictures it prints. Logged as `community_view`.
pub async fn preview(
    state: &AppState,
    viewer: i64,
    id: i64,
    level: Option<&str>,
) -> AppResult<Preview> {
    require_enabled(&state.db).await?;
    let (meta, content) = visible_meta(&state.db, viewer, id).await?;
    let level = match level.filter(|l| !l.is_empty()) {
        Some(l) => Level::parse(l)
            .ok_or_else(|| AppError::bad_request("level 需為 basic、standard 或 advanced。"))?,
        None => content.levels.first().copied().unwrap_or(Level::Standard),
    };
    if !content.levels.contains(&level) {
        return Err(AppError::bad_request(format!(
            "這份學習單沒有{}。",
            level.label()
        )));
    }
    let mut sheet = project(&meta.title, &content, level, Audience::Student);
    // The passage is printed only where the version prints its own simplified text.
    if let Some(ws) = store::by_id(&state.db, id).await? {
        crate::worksheet::assemble::keep_original_text(&mut sheet, &content, &ws.material);
    }
    let slots: Vec<SlotState> = images::current(&state.db, id).await?;
    images::decorate(&mut sheet, &content, &slots);
    log_usage(
        &state.db,
        viewer,
        "community_view",
        json!({"worksheet_id": id, "own": meta.is_mine, "level": level}),
    )
    .await?;
    let blocks = compose::printed_blocks(&sheet);
    Ok(Preview {
        meta,
        level,
        sheet,
        blocks,
    })
}

/// A picture of a shared worksheet that its sheet prints: the storage key and SHA-256.
pub async fn picture(state: &AppState, id: i64, image_id: i64) -> AppResult<(String, String)> {
    require_enabled(&state.db).await?;
    let shared: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT id FROM worksheets w WHERE w.id = $1 AND {}",
        visible("w")
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    if shared.is_none() {
        return Err(AppError::not_found(MSG_NOT_FOUND));
    }
    // Only the current picture of a slot (what the sheet prints), never an older one.
    let current: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM worksheet_images WHERE id = $1 AND worksheet_id = $2 AND current",
    )
    .bind(image_id)
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    if current.is_none() {
        return Err(AppError::not_found("找不到這張圖。"));
    }
    images::stored(&state.db, id, image_id)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這張圖。"))
}

// ---------------------------------------------------------------- save, unsave

/// The owner of a shared worksheet (to refuse saving and remixing one's own) and whether it may
/// be remixed. 404 when it is not shared or deleted.
async fn shared_owner(db: &PgPool, id: i64) -> AppResult<(i64, bool)> {
    sqlx::query_as(&format!(
        "SELECT teacher_id, share_allow_remix FROM worksheets WHERE id = $1 AND {}",
        visible("")
    ))
    .bind(id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

pub async fn save(state: &AppState, teacher_id: i64, id: i64) -> AppResult<()> {
    require_enabled(&state.db).await?;
    let (owner, _) = shared_owner(&state.db, id).await?;
    if owner == teacher_id {
        return Err(AppError::bad_request("這是你自己的學習單，不必收藏。"));
    }
    let mut tx = state.db.begin().await?;
    let inserted = sqlx::query(
        "INSERT INTO worksheet_saves (teacher_id, worksheet_id) VALUES ($1, $2)
         ON CONFLICT DO NOTHING",
    )
    .bind(teacher_id)
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if inserted > 0 {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_save",
            json!({"worksheet_id": id}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Removing a save needs no visible worksheet: a teacher can always clean up their own list.
pub async fn unsave(state: &AppState, teacher_id: i64, id: i64) -> AppResult<()> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let removed =
        sqlx::query("DELETE FROM worksheet_saves WHERE teacher_id = $1 AND worksheet_id = $2")
            .bind(teacher_id)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if removed > 0 {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_unsave",
            json!({"worksheet_id": id}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

fn clipped(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect::<String>()
}

fn language_of(content: &Content) -> String {
    let instructions = content
        .blocks
        .iter()
        .map(|b| b.instructions.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let has_han = crate::text::contains_cjk(&instructions);
    let has_latin = instructions.chars().any(|c| c.is_ascii_alphabetic());
    match (has_han, has_latin) {
        (true, true) => "中英並用",
        (true, false) => "中文",
        _ => "英文",
    }
    .to_string()
}

/// Reconstruct the reusable design only from the shared worksheet's printable document. This
/// deliberately does not read the author's personal template: style notes and other private
/// template metadata that were not printed on the shared sheet must not cross accounts.
fn template_of(settings: &Settings, content: &Content) -> AppResult<WsTemplate> {
    let allowed_scaffolds = scaffold_kinds();
    let allowed_tasks = student_tasks();
    let sections: Vec<WsTemplateSection> = content
        .blocks
        .iter()
        .filter(|b| b.enabled)
        .take(MAX_SECTIONS)
        .enumerate()
        .map(|(index, block)| {
            let answer_formats = ANSWER_FORMATS
                .iter()
                .filter(|format| {
                    block
                        .items
                        .iter()
                        .any(|item| item.answer_format.as_deref() == Some(**format))
                })
                .map(|s| s.to_string())
                .collect();
            let scaffolds = allowed_scaffolds
                .iter()
                .filter(|kind| block.scaffolds.iter().any(|s| s.kind == **kind))
                .map(|s| s.to_string())
                .collect();
            let supports = block
                .scaffolds
                .iter()
                .filter_map(|s| {
                    let role = SupportRole::of_kind(&s.kind)?;
                    let heading = s.own_heading().unwrap_or_else(|| role.default_heading());
                    let pattern = if s.steps.is_empty() {
                        s.content.clone()
                    } else {
                        s.steps.join("；")
                    };
                    Some(WsTemplateSupport {
                        heading: clipped(heading, MAX_SUPPORT_HEADING_CHARS),
                        role,
                        pattern: clipped(&pattern, MAX_SUPPORT_PATTERN_CHARS),
                    })
                })
                .take(MAX_SUPPORTS)
                .collect();
            let mut title = clipped(&block.title, MAX_TITLE_CHARS);
            if title.is_empty() {
                title = format!("區塊 {}", index + 1);
            }
            WsTemplateSection {
                id: format!("s{}", index + 1),
                title_pattern: title,
                purpose: String::new(),
                block_kind: block.kind,
                per_paragraph: false,
                student_tasks: allowed_tasks
                    .iter()
                    .filter(|task| block.student_tasks.iter().any(|t| t == **task))
                    .map(|task| task.to_string())
                    .collect(),
                answer_formats,
                item_count: block.items.len().clamp(1, 12) as i64,
                text_scope: if block.paragraph_ids.is_empty() {
                    "全文".to_string()
                } else {
                    "對應段落".to_string()
                },
                scaffolds,
                supports,
                instruction_style: clipped(&block.instructions, MAX_INSTRUCTION_STYLE_CHARS),
                item_patterns: block
                    .items
                    .iter()
                    .map(|item| clipped(&item.prompt, MAX_ITEM_PATTERN_CHARS))
                    .filter(|p| !p.is_empty())
                    .take(6)
                    .collect(),
                needs_external_material: false,
            }
        })
        .collect();
    if sections.is_empty() {
        return Err(AppError::Conflict(
            "這份收藏的學習單沒有可做成範本的區塊。".into(),
        ));
    }
    let mut template = WsTemplate {
        worksheet_kind: settings.output.label().to_string(),
        instruction_language: language_of(content),
        header_fields: vec!["Name".into(), "Class".into(), "No".into()],
        shows_objectives: content.show_objectives,
        includes_passage_text: false,
        sections,
        generation_options: GENERATION_OPTIONS
            .iter()
            .filter(|option| settings.generation.iter().any(|g| g == **option))
            .map(|s| s.to_string())
            .collect(),
        style_notes: Vec::new(),
    };
    template.validate().map_err(AppError::bad_request)?;
    Ok(template)
}

fn saved_template_title(title: &str) -> String {
    crate::text::with_suffix(title, "（收藏範本）", MAX_TITLE_CHARS)
}

/// Turns one still-shared worksheet in 我的收藏 into the caller's ready personal template.
pub async fn use_as_template(
    state: &AppState,
    teacher_id: i64,
    id: i64,
) -> AppResult<template_store::Detail> {
    require_enabled(&state.db).await?;
    let saved_and_visible: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (
           SELECT 1 FROM worksheet_saves s
           JOIN worksheets w ON w.id = s.worksheet_id
          WHERE s.teacher_id = $1 AND s.worksheet_id = $2 AND {})",
        visible("w")
    ))
    .bind(teacher_id)
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    if !saved_and_visible {
        return Err(AppError::not_found(MSG_NOT_FOUND));
    }
    let source = store::by_id(&state.db, id)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let content = store::latest(&state.db, id).await?.content;
    let template = template_of(&source.settings, &content)?;
    let title = saved_template_title(&source.title);
    let category =
        crate::materials::catalog::suggest_sample_category(&template.worksheet_kind, &title);
    let row =
        template_store::insert_ready(&state.db, teacher_id, &title, category, &template).await?;
    log_usage(
        &state.db,
        teacher_id,
        "community_template_created",
        json!({"worksheet_id": id, "template_id": row.id}),
    )
    .await?;
    template_store::detail(&state.db, row.id).await
}

// ---------------------------------------------------------------- remix

/// 拿來改: a private copy of a shared worksheet for the caller. Returns the copy's id.
///
/// The copy is the printed document (material text, settings and the latest version, with its
/// pictures) and nothing that belongs to the owner: no lesson, class, 備課對話, template, SOP,
/// library material, 教師的要求 or brief, no comments, proposals or history, and the ids that
/// point into the owner's SOP and templates are cleared. It starts private. `remixed_from` is
/// the only link back.
pub async fn remix(state: &AppState, teacher_id: i64, id: i64) -> AppResult<i64> {
    let db = &state.db;
    require_enabled(db).await?;
    let (owner, allow_remix) = shared_owner(db, id).await?;
    if owner == teacher_id {
        return Err(AppError::bad_request(
            "這是你自己的學習單，直接在我的作品裡編修就好。",
        ));
    }
    if !allow_remix {
        return Err(AppError::Forbidden("這份學習單的老師沒有開放改編。".into()));
    }
    let source = store::by_id(db, id)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let mut content = store::latest(db, id).await?.content;
    for objective in &mut content.objectives {
        objective.sop_id = None;
    }
    for block in &mut content.blocks {
        block.sop_block_id = None;
        block.template_section_id = None;
    }
    let mut material = source.material.clone();
    material.source = MaterialSource {
        kind: SOURCE_PASTED.to_string(),
        ..MaterialSource::default()
    };
    let filename = auto_filename(&material, None);
    let brief = crate::worksheet::Brief::default();

    let mut tx = db.begin().await?;
    // Re-check inside the transaction: a withdrawal that came in meanwhile wins.
    let still: Option<bool> = sqlx::query_scalar(&format!(
        "SELECT share_allow_remix FROM worksheets WHERE id = $1 AND {} FOR SHARE",
        visible("")
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if still != Some(true) {
        return Err(if still.is_some() {
            AppError::Forbidden("這份學習單的老師沒有開放改編。".into())
        } else {
            AppError::not_found(MSG_NOT_FOUND)
        });
    }
    let copy: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, title, filename, material, paragraph_seq, settings,
                                 suggested, brief, generated, remixed_from, entry)
         VALUES ($1, $2, $3, $4, $5, $6, $6, $7, TRUE, $8, 'community_remix') RETURNING id",
    )
    .bind(teacher_id)
    .bind(&source.title)
    .bind(&filename)
    .bind(sqlx::types::Json(&material))
    .bind(source.paragraph_seq)
    .bind(sqlx::types::Json(&source.settings))
    .bind(sqlx::types::Json(&brief))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    // The pictures of the slots: the same stored files (a picture never changes and is never
    // deleted), their own rows without the owner's model call.
    sqlx::query(
        "INSERT INTO worksheet_images (worksheet_id, teacher_id, block_id, slot_id, source, status,
                                       current, storage_key, content_type, bytes, width, height,
                                       sha256, finished_at)
         SELECT $1, $2, block_id, slot_id, source, status, TRUE, storage_key, content_type, bytes,
                width, height, sha256, now()
           FROM worksheet_images
          WHERE worksheet_id = $3 AND current AND status IN ('done', 'removed')",
    )
    .bind(copy)
    .bind(teacher_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    store::insert_version(&mut tx, copy, &content, &store::VersionSource::Created).await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "community_remix",
        json!({"worksheet_id": id, "copy_id": copy}),
    )
    .await?;
    tx.commit().await?;
    Ok(copy)
}

/// Where a copy came from, for 「改編自 …」: only while the original is still shared (and the
/// switch is on). Afterwards the copy says nothing about it.
#[derive(Debug, Serialize)]
pub struct RemixSource {
    pub id: i64,
    pub title: String,
    pub owner_name: String,
}

pub async fn remix_source(db: &PgPool, worksheet_id: i64) -> AppResult<Option<RemixSource>> {
    if !crate::settings::community_enabled(db).await? {
        return Ok(None);
    }
    let row: Option<(i64, String, Option<String>)> = sqlx::query_as(&format!(
        "SELECT w.id, w.title, {OWNER_CODE}
           FROM worksheets c
           JOIN worksheets w ON w.id = c.remixed_from
           JOIN teachers t ON t.id = w.teacher_id
          WHERE c.id = $1 AND {}",
        visible("w")
    ))
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(id, title, code)| RemixSource {
        id,
        title,
        owner_name: owner_name(code),
    }))
}
