//! 資源: a community post that is not a worksheet (a video, an article, a picture, with the
//! teacher's own words). Everything here needs both community switches (`require_resources`).
//!
//! Like worksheets, a 資源 is shared under a name the teacher chooses (`code` or `anonymous`);
//! the research id of an anonymous post is never selected. A post is a draft (never shared),
//! shared, withdrawn (the row stays with its saves) or hidden by the PI (moderation.rs).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Postgres, QueryBuilder};

use super::attachments::{self, ImageRef, Link, LinkInput};
use super::{clamp_paging, owner_name, require_resources, ShareName, Sort, OWNER_CODE};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::search;
use crate::validation::max_chars_400;
use crate::AppState;

const MSG_NOT_FOUND: &str = "找不到這則資源，它可能已經取消分享。";
const MSG_NOTHING: &str = "分享資源時，請至少寫說明文字、附上連結或圖片其中一項。";
const MSG_NEEDS_NAME: &str = "分享時請選擇顯示的名字：name 需為 code 或 anonymous。";
const MAX_QUERY_CHARS: usize = 100;
/// A card shows this many characters of the body.
const EXCERPT_CHARS: usize = 140;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRequest {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub links: Vec<LinkInput>,
    #[serde(default)]
    pub name: Option<ShareName>,
    /// Put on the wall now (needs `name`). A post with pictures is first made with `false`,
    /// because the pictures can only be added to a post that exists, and then shared by the
    /// update that publishes them.
    #[serde(default)]
    pub shared: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRequest {
    pub title: Option<String>,
    pub body: Option<String>,
    /// The whole list: it replaces the stored one.
    pub links: Option<Vec<LinkInput>>,
    /// The name to show; only read while the post is shared (or becomes shared).
    pub name: Option<ShareName>,
    pub shared: Option<bool>,
    /// The pictures to keep, in order (≤ 4): these are published and every other picture of the
    /// post is deleted ([`attachments::keep_images`]). Absent: unchanged.
    pub images: Option<Vec<i64>>,
}

/// The wall, 我的收藏 and the search: what a card says about a post. No id of anybody.
#[derive(Debug, Serialize)]
pub struct Card {
    pub id: i64,
    pub title: String,
    /// The research id (the owner chose 代號) or 「一位老師」.
    pub owner_name: String,
    /// `null` for the owner's own draft or withdrawn post.
    pub shared_at: Option<DateTime<Utc>>,
    pub saves: i64,
    pub is_mine: bool,
    pub saved: bool,
    /// The first 140 characters of the body.
    pub excerpt: String,
    pub links: Vec<Link>,
    pub images: Vec<ImageRef>,
    /// 我的收藏 only: when the teacher saved it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_at: Option<DateTime<Utc>>,
    /// Why the card is in the results; only while a search is active.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    pub matched: Option<search::Match>,
}

#[derive(Debug, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub card: Card,
    pub body: String,
    /// On the wall now (the owner's own view can differ: a draft, a withdrawn post).
    pub shared: bool,
    /// The PI took it down.
    pub hidden: bool,
    /// The name the owner chose; only the owner is told.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<ShareName>,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub items: Vec<Card>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    /// 我的收藏 only: saved resources that are not on the wall now (withdrawn or hidden).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<i64>,
}

/// One of the caller's own resources in 我的分享.
#[derive(Debug, Serialize)]
pub struct Mine {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub links: Vec<Link>,
    pub images: Vec<ImageRef>,
    pub name: Option<ShareName>,
    pub shared: bool,
    pub shared_at: Option<DateTime<Utc>>,
    /// The PI took it down.
    pub hidden: bool,
    pub saves: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct MinePage {
    pub items: Vec<Mine>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// Search words (docs/SEARCH.md): the title, the link names and the body.
    pub q: Option<String>,
    /// `newest`, `saved` or `relevance` (default while `q` has words); `remixed` reads as
    /// `newest` (a resource has no copies).
    pub sort: Option<Sort>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    /// Another name for `offset`.
    pub cursor: Option<i64>,
}

const LABELS: &str = "ARRAY(SELECT l.label FROM community_post_links l
                              WHERE l.post_id = cp.id AND l.label <> '')";
const FIELDS: [search::Field<'static>; 3] = [
    search::Field::text("title", "cp.title", search::weight::TITLE),
    search::Field::tags("labels", LABELS, search::weight::LABEL),
    search::Field::text("body", "cp.body", search::weight::BODY),
];

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    title: String,
    body: String,
    owner_code: Option<String>,
    share_name: Option<String>,
    shared_at: Option<DateTime<Utc>>,
    hidden: bool,
    updated_at: DateTime<Utc>,
    saves: i64,
    is_mine: bool,
    saved: bool,
    saved_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    labels: Vec<String>,
    #[sqlx(default)]
    snippet: Option<String>,
    #[sqlx(default)]
    total: i64,
}

/// The columns of [`Row`] (up to `saved`). The viewer is a number, so it goes in as text. The
/// research id is selected only for a post that chose to show it.
fn columns(viewer: i64) -> String {
    format!(
        "cp.id, cp.title, cp.body, {OWNER_CODE} AS owner_code, cp.share_name, cp.shared_at,
         (cp.hidden_at IS NOT NULL) AS hidden, cp.updated_at,
         (SELECT COUNT(*) FROM community_saves s WHERE s.post_id = cp.id) AS saves,
         (cp.teacher_id = {viewer}) AS is_mine,
         EXISTS (SELECT 1 FROM community_saves s
                  WHERE s.post_id = cp.id AND s.teacher_id = {viewer}) AS saved"
    )
}

/// On the wall: shared and not hidden by the PI.
const ON_WALL: &str = "cp.shared_at IS NOT NULL AND cp.hidden_at IS NULL";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Wall,
    Saved,
    Mine,
}

fn check_words(q: &Query) -> AppResult<search::Query> {
    let text = q.q.as_deref().map(str::trim).filter(|t| !t.is_empty());
    max_chars_400("搜尋字", text.unwrap_or_default(), MAX_QUERY_CHARS)?;
    Ok(search::Query::parse(text.unwrap_or_default()))
}

fn excerpt(body: &str) -> String {
    body.chars().take(EXCERPT_CHARS).collect()
}

async fn list(
    db: &PgPool,
    viewer: i64,
    q: &Query,
    mode: Mode,
) -> AppResult<(Vec<Row>, search::Query, i64, i64)> {
    let words = check_words(q)?;
    let (limit, offset) = clamp_paging(q.limit, q.offset.or(q.cursor));
    // The wall sorts by relevance unless asked otherwise; the other lists keep their own order
    // after the score.
    let scored = !words.is_empty()
        && (mode != Mode::Wall || q.sort.is_none_or(|sort| sort == Sort::Relevance));
    let order = match mode {
        Mode::Saved => "ss.created_at DESC, cp.id DESC",
        Mode::Mine => "cp.updated_at DESC, cp.id DESC",
        Mode::Wall => match q.sort.unwrap_or_default() {
            Sort::Newest | Sort::Relevance | Sort::Remixed => "cp.shared_at DESC, cp.id DESC",
            Sort::Saved => "saves DESC, cp.shared_at DESC, cp.id DESC",
        },
    };
    let mut qb = QueryBuilder::<Postgres>::new(format!(
        "SELECT {}, {saved_at} AS saved_at, {LABELS} AS labels, COUNT(*) OVER () AS total, ",
        columns(viewer),
        saved_at = if mode == Mode::Saved {
            "ss.created_at"
        } else {
            "NULL::timestamptz"
        },
    ));
    words.push_snippet(&mut qb, &FIELDS, "body");
    qb.push(" AS snippet FROM community_posts cp JOIN teachers t ON t.id = cp.teacher_id");
    qb.push(match mode {
        Mode::Saved => format!(
            " JOIN community_saves ss ON ss.post_id = cp.id AND ss.teacher_id = {viewer}
              WHERE cp.kind = 'resource' AND {ON_WALL}"
        ),
        Mode::Wall => format!(" WHERE cp.kind = 'resource' AND {ON_WALL}"),
        Mode::Mine => format!(" WHERE cp.kind = 'resource' AND cp.teacher_id = {viewer}"),
    });
    words.push_filter(&mut qb, &FIELDS);
    qb.push(" ORDER BY ");
    if scored {
        words.push_score(&mut qb, &FIELDS);
        qb.push(" DESC, ");
    }
    qb.push(order);
    qb.push(" LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);
    let rows: Vec<Row> = qb.build_query_as().fetch_all(db).await?;
    Ok((rows, words, limit, offset))
}

/// Cards for rows, with their links and pictures.
async fn cards(db: &PgPool, rows: Vec<Row>, words: &search::Query) -> AppResult<Vec<Card>> {
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let mut links = attachments::links_of(db, &ids).await?;
    let mut images = attachments::images_of(db, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let matched = words.explain(
                &[("title", r.title.as_str())],
                &[("labels", r.labels.as_slice())],
                Some(("body", r.snippet.clone())),
            );
            Card {
                id: r.id,
                excerpt: excerpt(&r.body),
                links: links.remove(&r.id).unwrap_or_default(),
                images: images.remove(&r.id).unwrap_or_default(),
                title: r.title,
                owner_name: owner_name(r.owner_code),
                shared_at: r.shared_at,
                saves: r.saves,
                is_mine: r.is_mine,
                saved: r.saved,
                saved_at: r.saved_at,
                matched,
            }
        })
        .collect())
}

/// 探索: the 資源 of every teacher, the caller's own included (marked `is_mine`).
pub async fn explore(state: &AppState, viewer: i64, q: &Query) -> AppResult<Page> {
    require_resources(&state.db).await?;
    let (rows, words, limit, offset) = list(&state.db, viewer, q, Mode::Wall).await?;
    let total = rows.first().map_or(0, |r| r.total);
    let items = cards(&state.db, rows, &words).await?;
    Ok(Page {
        items,
        total,
        limit,
        offset,
        unavailable: None,
    })
}

/// 我的收藏: the saved 資源 that are on the wall, newest save first.
pub async fn saved(state: &AppState, viewer: i64, q: &Query) -> AppResult<Page> {
    require_resources(&state.db).await?;
    let (rows, words, limit, offset) = list(&state.db, viewer, q, Mode::Saved).await?;
    let total = rows.first().map_or(0, |r| r.total);
    let items = cards(&state.db, rows, &words).await?;
    let unavailable: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM community_saves ss
           JOIN community_posts cp ON cp.id = ss.post_id
          WHERE ss.teacher_id = $1 AND cp.kind = 'resource' AND NOT ({ON_WALL})"
    ))
    .bind(viewer)
    .fetch_one(&state.db)
    .await?;
    Ok(Page {
        items,
        total,
        limit,
        offset,
        unavailable: Some(unavailable),
    })
}

/// The caller's own 資源 in any state: drafts, shared, withdrawn, hidden.
pub async fn mine(state: &AppState, viewer: i64, q: &Query) -> AppResult<MinePage> {
    require_resources(&state.db).await?;
    let (rows, _, limit, offset) = list(&state.db, viewer, q, Mode::Mine).await?;
    let total = rows.first().map_or(0, |r| r.total);
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let mut links = attachments::links_of(&state.db, &ids).await?;
    let mut images = attachments::images_of(&state.db, &ids).await?;
    let items = rows
        .into_iter()
        .map(|r| Mine {
            id: r.id,
            links: links.remove(&r.id).unwrap_or_default(),
            images: images.remove(&r.id).unwrap_or_default(),
            name: r.share_name.as_deref().and_then(ShareName::parse),
            shared: r.shared_at.is_some(),
            shared_at: r.shared_at,
            hidden: r.hidden,
            title: r.title,
            body: r.body,
            saves: r.saves,
            updated_at: r.updated_at,
        })
        .collect();
    Ok(MinePage {
        items,
        total,
        limit,
        offset,
    })
}

/// A post the viewer may read: on the wall, or the viewer's own in any state.
async fn detail_of(db: &PgPool, viewer: i64, id: i64) -> AppResult<Detail> {
    let row: Row = sqlx::query_as(&format!(
        "SELECT {}, NULL::timestamptz AS saved_at FROM community_posts cp
           JOIN teachers t ON t.id = cp.teacher_id
          WHERE cp.id = $1 AND cp.kind = 'resource'
            AND (cp.teacher_id = {viewer} OR ({ON_WALL}))",
        columns(viewer)
    ))
    .bind(id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let body = row.body.clone();
    let shared = row.shared_at.is_some();
    let hidden = row.hidden;
    let name = row
        .is_mine
        .then(|| row.share_name.as_deref().and_then(ShareName::parse))
        .flatten();
    let card = cards(db, vec![row], &search::Query::default())
        .await?
        .remove(0);
    Ok(Detail {
        card,
        body,
        shared,
        hidden,
        name,
    })
}

/// One 資源 in full. Logged as `community_resource_view`.
pub async fn detail(state: &AppState, viewer: i64, id: i64) -> AppResult<Detail> {
    require_resources(&state.db).await?;
    let detail = detail_of(&state.db, viewer, id).await?;
    log_usage(
        &state.db,
        viewer,
        "community_resource_view",
        json!({"post_id": id, "own": detail.card.is_mine}),
    )
    .await?;
    Ok(detail)
}

/// Whether the result of an edit has something to show: words, a link or a picture.
fn has_content(body: &str, links: usize, images: i64) -> bool {
    !body.is_empty() || links > 0 || images > 0
}

pub async fn create(state: &AppState, teacher_id: i64, req: CreateRequest) -> AppResult<Detail> {
    require_resources(&state.db).await?;
    let title = attachments::clean_title(&req.title)?;
    let body = attachments::clean_text("內容", &req.body, attachments::MAX_BODY_CHARS)?;
    let links = attachments::check_links(&req.links)?;
    if req.shared {
        if req.name.is_none() {
            return Err(AppError::bad_request(MSG_NEEDS_NAME));
        }
        if !has_content(&body, links.len(), 0) {
            return Err(AppError::bad_request(MSG_NOTHING));
        }
    }
    let name = req.name.filter(|_| req.shared);
    let mut tx = state.db.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO community_posts (teacher_id, kind, title, body, share_name, shared_at)
         VALUES ($1, 'resource', $2, $3, $4, CASE WHEN $5 THEN now() END) RETURNING id",
    )
    .bind(teacher_id)
    .bind(&title)
    .bind(&body)
    .bind(name.map(ShareName::as_str))
    .bind(req.shared)
    .fetch_one(&mut *tx)
    .await?;
    attachments::replace_links(&mut tx, id, &links).await?;
    if let Some(name) = name {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_resource_shared",
            json!({"post_id": id, "name": name, "update": false, "body": !body.is_empty(),
                   "links": links.len(), "images": 0}),
        )
        .await?;
    }
    tx.commit().await?;
    detail_of(&state.db, teacher_id, id).await
}

#[derive(sqlx::FromRow)]
struct Stored {
    title: String,
    body: String,
    share_name: Option<String>,
    shared_at: Option<DateTime<Utc>>,
}

pub async fn update(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    req: UpdateRequest,
) -> AppResult<Detail> {
    require_resources(&state.db).await?;
    let title = req
        .title
        .as_deref()
        .map(attachments::clean_title)
        .transpose()?;
    let body = req
        .body
        .as_deref()
        .map(|b| attachments::clean_text("內容", b, attachments::MAX_BODY_CHARS))
        .transpose()?;
    let links = req
        .links
        .as_deref()
        .map(attachments::check_links)
        .transpose()?;
    let mut tx = state.db.begin().await?;
    let stored: Stored = sqlx::query_as(
        "SELECT title, body, share_name, shared_at FROM community_posts
          WHERE id = $1 AND teacher_id = $2 AND kind = 'resource' FOR UPDATE",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let was_shared = stored.shared_at.is_some();
    let now_shared = req.shared.unwrap_or(was_shared);
    let title = title.unwrap_or(stored.title);
    let body = body.unwrap_or(stored.body);
    let link_count = match &links {
        Some(l) => l.len(),
        None => attachments::links_of(&mut *tx, &[id])
            .await?
            .get(&id)
            .map_or(0, Vec::len),
    };
    // The pictures the dialog kept are published with the save, in this transaction: until now
    // nobody else saw the new ones, and the removed ones were still on the wall.
    let mut forget = attachments::sweep_pending(&mut tx, teacher_id).await?;
    let images = match req.images.as_deref() {
        Some(keep) => {
            let (published, removed) = attachments::keep_images(&mut tx, id, keep).await?;
            forget.extend(removed);
            published
        }
        None => attachments::published_count(&mut tx, id).await?,
    };
    let name = if now_shared {
        let name = req
            .name
            .or(stored.share_name.as_deref().and_then(ShareName::parse))
            .ok_or_else(|| AppError::bad_request(MSG_NEEDS_NAME))?;
        if !has_content(&body, link_count, images) {
            return Err(AppError::bad_request(MSG_NOTHING));
        }
        Some(name)
    } else {
        None
    };
    // `hidden_at` is never touched here: a post the PI took down stays down when it is edited
    // or shared again.
    sqlx::query(
        "UPDATE community_posts
            SET title = $2, body = $3, share_name = $4,
                shared_at = CASE WHEN $5 THEN COALESCE(shared_at, now()) END, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(&title)
    .bind(&body)
    .bind(name.map(ShareName::as_str))
    .bind(now_shared)
    .execute(&mut *tx)
    .await?;
    if let Some(links) = &links {
        attachments::replace_links(&mut tx, id, links).await?;
    }
    if let Some(name) = name {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_resource_shared",
            json!({"post_id": id, "name": name, "update": was_shared, "body": !body.is_empty(),
                   "links": link_count, "images": images}),
        )
        .await?;
    } else if was_shared {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_resource_unshared",
            json!({"post_id": id}),
        )
        .await?;
    }
    tx.commit().await?;
    attachments::forget_objects(state, &forget).await;
    detail_of(&state.db, teacher_id, id).await
}

/// Removes the post with its links, pictures (and their stored files) and saves.
pub async fn delete(state: &AppState, teacher_id: i64, id: i64) -> AppResult<()> {
    require_resources(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let owned: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM community_posts
          WHERE id = $1 AND teacher_id = $2 AND kind = 'resource' FOR UPDATE",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    if owned.is_none() {
        return Err(AppError::not_found(MSG_NOT_FOUND));
    }
    let keys = attachments::keys_of(&mut tx, id).await?;
    let published = attachments::published_count(&mut tx, id).await?;
    sqlx::query("DELETE FROM community_posts WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "community_resource_deleted",
        json!({"post_id": id, "images": published}),
    )
    .await?;
    tx.commit().await?;
    attachments::forget_objects(state, &keys).await;
    Ok(())
}

/// The owner of a 資源 on the wall.
async fn wall_owner(db: &PgPool, id: i64) -> AppResult<i64> {
    sqlx::query_scalar(&format!(
        "SELECT teacher_id FROM community_posts cp
          WHERE id = $1 AND kind = 'resource' AND {ON_WALL}"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

pub async fn save(state: &AppState, teacher_id: i64, id: i64) -> AppResult<()> {
    require_resources(&state.db).await?;
    if wall_owner(&state.db, id).await? == teacher_id {
        return Err(AppError::bad_request("這是你自己的資源，不必收藏。"));
    }
    let mut tx = state.db.begin().await?;
    let inserted = sqlx::query(
        "INSERT INTO community_saves (teacher_id, post_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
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
            "community_resource_save",
            json!({"post_id": id}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Removing a save needs no visible post: a teacher can always clean up their own list.
pub async fn unsave(state: &AppState, teacher_id: i64, id: i64) -> AppResult<()> {
    require_resources(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let removed = sqlx::query(
        "DELETE FROM community_saves
          WHERE teacher_id = $1 AND post_id = $2
            AND post_id IN (SELECT id FROM community_posts WHERE kind = 'resource')",
    )
    .bind(teacher_id)
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if removed > 0 {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_resource_unsave",
            json!({"post_id": id}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The post a picture of the caller's 資源 goes to (404 for anybody else's).
pub async fn post_for_upload(state: &AppState, teacher_id: i64, id: i64) -> AppResult<i64> {
    require_resources(&state.db).await?;
    sqlx::query_scalar(
        "SELECT id FROM community_posts WHERE id = $1 AND teacher_id = $2 AND kind = 'resource'",
    )
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}
