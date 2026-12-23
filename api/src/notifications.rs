//! 通知 (docs/API.md「通知」): what the bell lists. Rows are written inside the transaction of
//! the event itself (`notify`), or lazily when the list is read (due reminders). A payload holds
//! only what the page needs to draw a line and link to something the teacher owns; it never
//! names another teacher, so borrowers and sticker givers stay anonymous.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool};

use crate::audit::log_usage;
use crate::error::AppResult;

/// A reminder for a run that ended at least this long ago without 課後補寫.
const REFLECTION_AFTER_DAYS: i32 = 1;
/// Runs that ended longer ago than this are no longer reminded about.
const REFLECTION_WITHIN_DAYS: i32 = 30;
/// A reminder for a unit taught this long ago without a post-teaching revision.
const REVISION_AFTER_DAYS: i32 = 3;
/// Units taught longer ago than this are no longer reminded about.
const REVISION_WITHIN_DAYS: i32 = 30;
pub const MAX_LIMIT: i64 = 100;
const DEFAULT_LIMIT: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Borrowed,
    Sticker,
    /// A worksheet the teacher left while it was being made is done (issue #547).
    WorksheetReady,
    /// An update announcement from an administrator (`crate::announcements`).
    Announcement,
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Kind::Borrowed => "borrowed",
            Kind::Sticker => "sticker",
            Kind::WorksheetReady => "worksheet_ready",
            Kind::Announcement => "announcement",
        }
    }
}

/// Stores one notification for `teacher_id`; with a `dedupe_key` the same key is stored once per
/// teacher. Returns whether a row was written. Call it inside the transaction of the event.
pub async fn notify(
    tx: &mut PgConnection,
    teacher_id: i64,
    kind: Kind,
    payload: Value,
    dedupe_key: Option<&str>,
) -> sqlx::Result<bool> {
    let done = sqlx::query(
        "INSERT INTO notifications (teacher_id, kind, payload, dedupe_key)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (teacher_id, dedupe_key) DO NOTHING",
    )
    .bind(teacher_id)
    .bind(kind.as_str())
    .bind(payload)
    .bind(dedupe_key)
    .execute(tx)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Opening a worksheet marks its 「學習單做好了」 read: the teacher has seen it (issue #547).
pub async fn read_worksheet_ready(
    db: &PgPool,
    teacher_id: i64,
    worksheet_id: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE notifications SET read_at = now()
          WHERE teacher_id = $1 AND kind = 'worksheet_ready' AND read_at IS NULL
            AND (payload->>'worksheet_id')::bigint = $2",
    )
    .bind(teacher_id)
    .bind(worksheet_id)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Item {
    pub id: i64,
    pub kind: String,
    pub payload: Value,
    pub created_at: DateTime<Utc>,
    pub read_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct Listing {
    pub items: Vec<Item>,
    pub unread: i64,
}

/// A reminder whose thing has since been done is not shown any more (and not counted), and a notice
/// about something the teacher has deleted, or an announcement that was withdrawn, is not shown
/// either. A `core_revision_due` is hidden too once a newer one for the same unit exists, so a unit
/// taught again keeps one line.
const VISIBLE: &str = "NOT (n.kind = 'reflection_due' AND EXISTS (
        SELECT 1 FROM lesson_runs r
         WHERE r.id = (n.payload->>'run_id')::bigint AND r.review_completed_at IS NOT NULL))
     AND NOT (n.kind = 'reflection_due' AND EXISTS (
        SELECT 1 FROM lesson_runs r
          JOIN lessons l ON l.id = r.lesson_id
          JOIN units u ON u.id = l.unit_id
         WHERE r.id = (n.payload->>'run_id')::bigint
           AND (l.deleted_at IS NOT NULL OR u.deleted_at IS NOT NULL)))
     AND NOT (n.kind IN ('borrowed', 'sticker', 'worksheet_ready') AND EXISTS (
        SELECT 1 FROM worksheets w
         WHERE w.id = (n.payload->>'worksheet_id')::bigint AND w.deleted_at IS NOT NULL))
     AND NOT (n.kind = 'announcement' AND NOT EXISTS (
        SELECT 1 FROM announcements a
         WHERE a.id = (n.payload->>'announcement_id')::bigint AND a.withdrawn_at IS NULL))
     AND NOT (n.kind = 'core_revision_due' AND EXISTS (
        SELECT 1 FROM units u
         WHERE u.id = (n.payload->>'unit_id')::bigint AND u.deleted_at IS NOT NULL))
     AND NOT (n.kind = 'core_revision_due' AND EXISTS (
        SELECT 1 FROM core_versions cv
         WHERE cv.unit_id = (n.payload->>'unit_id')::bigint AND cv.phase = 'post'
           AND cv.completed_at > (n.payload->>'ended_at')::timestamptz))
     AND NOT (n.kind = 'core_revision_due' AND EXISTS (
        SELECT 1 FROM notifications n2
         WHERE n2.teacher_id = n.teacher_id AND n2.kind = 'core_revision_due'
           AND n2.payload->>'unit_id' = n.payload->>'unit_id' AND n2.id > n.id))";

/// Writes the reminders that have become due since the last read. Each source is one statement
/// keyed by its dedupe key; a new kind of reminder adds one function here.
async fn sync_due(db: &PgPool, teacher_id: i64) -> sqlx::Result<()> {
    crate::record::runs::expire_runs(db).await?;
    sync_reflection_due(db, teacher_id).await?;
    sync_core_revision_due(db, teacher_id).await
}

/// `reflection_due`: a run that ended a day ago and has no 課後補寫, once per run.
async fn sync_reflection_due(db: &PgPool, teacher_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO notifications (teacher_id, kind, payload, dedupe_key)
         SELECT u.teacher_id, 'reflection_due',
                jsonb_build_object('run_id', r.id, 'unit_id', u.id, 'unit_title', u.title,
                                   'lesson_title', l.title),
                'reflection_due:' || r.id
           FROM lesson_runs r
           JOIN lessons l ON l.id = r.lesson_id AND l.deleted_at IS NULL
           JOIN units u ON u.id = l.unit_id AND u.deleted_at IS NULL
          WHERE u.teacher_id = $1
            AND r.ended_at IS NOT NULL AND r.review_completed_at IS NULL
            AND r.ended_at <= now() - make_interval(days => $2)
            AND r.ended_at > now() - make_interval(days => $3)
         ON CONFLICT (teacher_id, dedupe_key) DO NOTHING",
    )
    .bind(teacher_id)
    .bind(REFLECTION_AFTER_DAYS)
    .bind(REFLECTION_WITHIN_DAYS)
    .execute(db)
    .await?;
    Ok(())
}

/// `core_revision_due`: a unit with a completed pre-unit CoRe whose newest ended run finished a
/// few days ago and has no revision completed since, once per (unit, run).
async fn sync_core_revision_due(db: &PgPool, teacher_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO notifications (teacher_id, kind, payload, dedupe_key)
         SELECT u.teacher_id, 'core_revision_due',
                jsonb_build_object('unit_id', u.id, 'unit_title', u.title,
                                   'run_id', r.id, 'ended_at', to_jsonb(r.ended_at)),
                'core_revision_due:' || u.id || ':' || r.id
           FROM lesson_runs r
           JOIN lessons l ON l.id = r.lesson_id AND l.deleted_at IS NULL
           JOIN units u ON u.id = l.unit_id AND u.deleted_at IS NULL
          WHERE u.teacher_id = $1
            AND r.ended_at IS NOT NULL
            AND r.ended_at <= now() - make_interval(days => $2)
            AND r.ended_at > now() - make_interval(days => $3)
            AND r.ended_at = (SELECT MAX(r2.ended_at) FROM lesson_runs r2
                               JOIN lessons l2 ON l2.id = r2.lesson_id
                              WHERE l2.unit_id = u.id AND l2.deleted_at IS NULL
                                AND r2.ended_at IS NOT NULL)
            AND EXISTS (SELECT 1 FROM core_versions cv
                         WHERE cv.unit_id = u.id AND cv.phase = 'pre'
                           AND cv.completed_at IS NOT NULL)
            AND NOT EXISTS (SELECT 1 FROM core_versions cv
                             WHERE cv.unit_id = u.id AND cv.phase = 'post'
                               AND cv.completed_at > r.ended_at)
         ON CONFLICT (teacher_id, dedupe_key) DO NOTHING",
    )
    .bind(teacher_id)
    .bind(REVISION_AFTER_DAYS)
    .bind(REVISION_WITHIN_DAYS)
    .execute(db)
    .await?;
    Ok(())
}

/// The teacher's own notifications, newest first, and how many are unread.
pub async fn list(db: &PgPool, teacher_id: i64, limit: Option<i64>) -> AppResult<Listing> {
    sync_due(db, teacher_id).await?;
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let items = sqlx::query_as(&format!(
        "SELECT n.id, n.kind, n.payload, n.created_at, n.read_at FROM notifications n
          WHERE n.teacher_id = $1 AND {VISIBLE}
          ORDER BY n.created_at DESC, n.id DESC LIMIT $2"
    ))
    .bind(teacher_id)
    .bind(limit)
    .fetch_all(db)
    .await?;
    let unread = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM notifications n
          WHERE n.teacher_id = $1 AND n.read_at IS NULL AND {VISIBLE}"
    ))
    .bind(teacher_id)
    .fetch_one(db)
    .await?;
    Ok(Listing { items, unread })
}

/// Marks notifications read: the given `ids`, or every unread one with `id <= up_to_id` (what the
/// bell shows), or all when neither is given. Other teachers' ids are ignored, and a notification
/// that is not visible any more is never marked. Returns how many changed and the teacher's unread
/// count afterwards.
pub async fn mark_read(
    db: &PgPool,
    teacher_id: i64,
    ids: Option<&[i64]>,
    up_to_id: Option<i64>,
) -> AppResult<(u64, i64)> {
    let mut tx = db.begin().await?;
    let kinds: Vec<String> = sqlx::query_scalar(&format!(
        "UPDATE notifications n SET read_at = now()
          WHERE n.teacher_id = $1 AND n.read_at IS NULL AND {VISIBLE}
            AND CASE WHEN $2::bigint[] IS NOT NULL THEN n.id = ANY($2)
                     WHEN $3::bigint IS NOT NULL THEN n.id <= $3
                     ELSE TRUE END
          RETURNING n.kind"
    ))
    .bind(teacher_id)
    .bind(ids)
    .bind(up_to_id)
    .fetch_all(&mut *tx)
    .await?;
    if !kinds.is_empty() {
        let mut distinct = kinds.clone();
        distinct.sort();
        distinct.dedup();
        log_usage(
            &mut *tx,
            teacher_id,
            "notification_read",
            json!({"count": kinds.len(), "kinds": distinct}),
        )
        .await?;
    }
    let unread: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM notifications n
          WHERE n.teacher_id = $1 AND n.read_at IS NULL AND {VISIBLE}"
    ))
    .bind(teacher_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((kinds.len() as u64, unread))
}
