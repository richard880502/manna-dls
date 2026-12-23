//! 更新公告 (docs/API.md「更新公告」): what an administrator tells teachers from inside the app.
//! Publishing writes one bell notification for every account there is at that moment; that row is
//! also the record of who it was sent to.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};

use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::notifications::Kind;

const TITLE_MAX_CHARS: usize = 60;
const BODY_MAX_CHARS: usize = 2000;
/// How many announcements a teacher is given.
const TEACHER_LIMIT: i64 = 20;
const SEEN_MAX_IDS: usize = 50;

/// What an administrator writes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAnnouncement {
    title: String,
    body: String,
    popup: bool,
    publish: bool,
}

/// A change to an announcement; what is left out stays.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    title: Option<String>,
    body: Option<String>,
    popup: Option<bool>,
}

/// An announcement as administrators see it.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AdminItem {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub popup: bool,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
    /// Accounts it was sent to, and how many of them have seen it.
    pub recipients: i64,
    pub seen: i64,
}

/// An announcement as the teacher it was sent to sees it.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Item {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub popup: bool,
    pub published_at: DateTime<Utc>,
    pub seen: bool,
}

#[derive(Debug, sqlx::FromRow)]
struct Row {
    title: String,
    body: String,
    popup: bool,
    published_at: Option<DateTime<Utc>>,
    withdrawn_at: Option<DateTime<Utc>>,
}

fn dedupe_key(id: i64) -> String {
    format!("announcement:{id}")
}

/// A title is one line.
fn clean_title(title: &str) -> AppResult<String> {
    let title = title.replace("\r\n", " ").replace(['\r', '\n'], " ");
    checked(
        title.trim(),
        TITLE_MAX_CHARS,
        "請填標題。",
        "標題最多 60 個字。",
    )
}

fn clean_body(body: &str) -> AppResult<String> {
    let body = body.replace("\r\n", "\n");
    checked(
        body.trim(),
        BODY_MAX_CHARS,
        "請填內容。",
        "內容最多 2000 個字。",
    )
}

fn checked(text: &str, max: usize, empty: &str, long: &str) -> AppResult<String> {
    match text.chars().count() {
        0 => Err(AppError::bad_request(empty)),
        n if n > max => Err(AppError::bad_request(long)),
        _ => Ok(text.to_string()),
    }
}

/// Every announcement, or the one with `id`, newest first.
async fn admin_items(conn: &mut PgConnection, id: Option<i64>) -> sqlx::Result<Vec<AdminItem>> {
    sqlx::query_as(
        "SELECT a.id, a.title, a.body, a.popup,
                CASE WHEN a.published_at IS NULL THEN 'draft'
                     WHEN a.withdrawn_at IS NOT NULL THEN 'withdrawn'
                     ELSE 'published' END AS status,
                a.created_at, a.updated_at, a.published_at,
                COUNT(n.id) AS recipients, COUNT(v.teacher_id) AS seen
           FROM announcements a
           LEFT JOIN notifications n
             ON n.kind = 'announcement' AND n.dedupe_key = 'announcement:' || a.id
           LEFT JOIN announcement_views v
             ON v.announcement_id = a.id AND v.teacher_id = n.teacher_id
          WHERE $1::bigint IS NULL OR a.id = $1
          GROUP BY a.id
          ORDER BY a.created_at DESC, a.id DESC",
    )
    .bind(id)
    .fetch_all(conn)
    .await
}

async fn admin_item(conn: &mut PgConnection, id: i64) -> AppResult<AdminItem> {
    admin_items(conn, Some(id)).await?.pop().ok_or_else(missing)
}

fn missing() -> AppError {
    AppError::not_found("找不到這則公告。")
}

/// The row, locked until the transaction ends so two administrators cannot act on it at once.
async fn lock(tx: &mut PgConnection, id: i64) -> AppResult<Row> {
    sqlx::query_as(
        "SELECT title, body, popup, published_at, withdrawn_at
           FROM announcements WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(tx)
    .await?
    .ok_or_else(missing)
}

pub async fn admin_list(db: &PgPool) -> AppResult<Vec<AdminItem>> {
    let mut conn = db.acquire().await?;
    Ok(admin_items(&mut conn, None).await?)
}

pub async fn create(db: &PgPool, admin_id: i64, new: NewAnnouncement) -> AppResult<AdminItem> {
    let title = clean_title(&new.title)?;
    let body = clean_body(&new.body)?;
    let mut tx = db.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO announcements (title, body, popup, created_by)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(title)
    .bind(body)
    .bind(new.popup)
    .bind(admin_id)
    .fetch_one(&mut *tx)
    .await?;
    if new.publish {
        publish_in(&mut tx, admin_id, id).await?;
    }
    let item = admin_item(&mut tx, id).await?;
    tx.commit().await?;
    Ok(item)
}

/// Publishes a draft, or shows a withdrawn one again. Only a draft is sent: showing one again
/// keeps who it was sent to and tells nobody a second time.
async fn publish_in(tx: &mut PgConnection, admin_id: i64, id: i64) -> AppResult<()> {
    let row = lock(tx, id).await?;
    let again = row.published_at.is_some();
    if again && row.withdrawn_at.is_none() {
        return Err(AppError::Conflict("這則公告已經發布了。".to_string()));
    }
    sqlx::query(
        "UPDATE announcements
            SET published_at = COALESCE(published_at, now()), withdrawn_at = NULL,
                updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let mut sent = 0;
    if !again {
        sent = sqlx::query(
            "INSERT INTO notifications (teacher_id, kind, payload, dedupe_key)
             SELECT t.id, $1, jsonb_build_object('announcement_id', $2::bigint, 'title', $3::text), $4
               FROM teachers t WHERE t.deleted_at IS NULL
             ON CONFLICT (teacher_id, dedupe_key) DO NOTHING",
        )
        .bind(Kind::Announcement.as_str())
        .bind(id)
        .bind(&row.title)
        .bind(dedupe_key(id))
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    log_usage(
        &mut *tx,
        admin_id,
        "announcement_published",
        json!({"announcement_id": id, "popup": row.popup, "again": again, "sent": sent}),
    )
    .await?;
    Ok(())
}

pub async fn publish(db: &PgPool, admin_id: i64, id: i64) -> AppResult<AdminItem> {
    let mut tx = db.begin().await?;
    publish_in(&mut tx, admin_id, id).await?;
    let item = admin_item(&mut tx, id).await?;
    tx.commit().await?;
    Ok(item)
}

/// Changes the text or the way it is shown. The bell's title follows; nobody is told again.
pub async fn update(db: &PgPool, admin_id: i64, id: i64, change: Change) -> AppResult<AdminItem> {
    let title = change.title.as_deref().map(clean_title).transpose()?;
    let body = change.body.as_deref().map(clean_body).transpose()?;
    let mut tx = db.begin().await?;
    let row = lock(&mut tx, id).await?;
    let title_changed = title.as_ref().is_some_and(|t| *t != row.title);
    let body_changed = body.as_ref().is_some_and(|b| *b != row.body);
    let popup = change.popup.unwrap_or(row.popup);
    if title_changed || body_changed || popup != row.popup {
        let title = title.unwrap_or(row.title);
        sqlx::query(
            "UPDATE announcements SET title = $2, body = $3, popup = $4, updated_at = now()
              WHERE id = $1",
        )
        .bind(id)
        .bind(&title)
        .bind(body.unwrap_or(row.body))
        .bind(popup)
        .execute(&mut *tx)
        .await?;
        if title_changed {
            sqlx::query(
                "UPDATE notifications SET payload = payload || jsonb_build_object('title', $2::text)
                  WHERE kind = 'announcement' AND dedupe_key = $1",
            )
            .bind(dedupe_key(id))
            .bind(&title)
            .execute(&mut *tx)
            .await?;
        }
        log_usage(
            &mut *tx,
            admin_id,
            "announcement_updated",
            json!({"announcement_id": id, "popup": popup, "title_changed": title_changed,
                   "body_changed": body_changed}),
        )
        .await?;
    }
    let item = admin_item(&mut tx, id).await?;
    tx.commit().await?;
    Ok(item)
}

pub async fn withdraw(db: &PgPool, admin_id: i64, id: i64) -> AppResult<AdminItem> {
    let mut tx = db.begin().await?;
    let row = lock(&mut tx, id).await?;
    if row.published_at.is_none() {
        return Err(AppError::Conflict("這則公告還沒有發布。".to_string()));
    }
    if row.withdrawn_at.is_some() {
        return Err(AppError::Conflict("這則公告已經收回了。".to_string()));
    }
    sqlx::query("UPDATE announcements SET withdrawn_at = now(), updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    log_usage(
        &mut *tx,
        admin_id,
        "announcement_withdrawn",
        json!({"announcement_id": id}),
    )
    .await?;
    let item = admin_item(&mut tx, id).await?;
    tx.commit().await?;
    Ok(item)
}

/// Only a draft: what teachers were told stays on record.
pub async fn delete(db: &PgPool, admin_id: i64, id: i64) -> AppResult<()> {
    let mut tx = db.begin().await?;
    if lock(&mut tx, id).await?.published_at.is_some() {
        return Err(AppError::Conflict(
            "已經發布的公告不能刪除，請改用「收回」。".to_string(),
        ));
    }
    sqlx::query("DELETE FROM announcements WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    log_usage(
        &mut *tx,
        admin_id,
        "announcement_deleted",
        json!({"announcement_id": id}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The announcements sent to this teacher and still up, newest first.
pub async fn for_teacher(db: &PgPool, teacher_id: i64) -> AppResult<Vec<Item>> {
    Ok(sqlx::query_as(
        "SELECT a.id, a.title, a.body, a.popup, a.published_at,
                EXISTS (SELECT 1 FROM announcement_views v
                         WHERE v.announcement_id = a.id AND v.teacher_id = n.teacher_id) AS seen
           FROM announcements a
           JOIN notifications n
             ON n.teacher_id = $1 AND n.dedupe_key = 'announcement:' || a.id
          WHERE a.published_at IS NOT NULL AND a.withdrawn_at IS NULL
          ORDER BY a.published_at DESC, a.id DESC LIMIT $2",
    )
    .bind(teacher_id)
    .bind(TEACHER_LIMIT)
    .fetch_all(db)
    .await?)
}

/// Records that she has seen these and marks their notifications read. Ids that were not sent to
/// her are ignored.
pub async fn mark_seen(db: &PgPool, teacher_id: i64, ids: &[i64]) -> AppResult<()> {
    if ids.is_empty() || ids.len() > SEEN_MAX_IDS {
        return Err(AppError::bad_request("一次要標記 1 到 50 則公告。"));
    }
    let keys: Vec<String> = ids.iter().copied().map(dedupe_key).collect();
    let mut tx = db.begin().await?;
    sqlx::query(
        "INSERT INTO announcement_views (announcement_id, teacher_id)
         SELECT a.id, n.teacher_id
           FROM announcements a
           JOIN notifications n
             ON n.teacher_id = $1 AND n.dedupe_key = 'announcement:' || a.id
          WHERE a.id = ANY($2)
         ON CONFLICT (announcement_id, teacher_id) DO NOTHING",
    )
    .bind(teacher_id)
    .bind(ids)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE notifications SET read_at = now()
          WHERE teacher_id = $1 AND read_at IS NULL AND dedupe_key = ANY($2)",
    )
    .bind(teacher_id)
    .bind(keys)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
