//! The PI's moderation of the wall: list what is shared and take a post down (or put it back).
//! A hidden post is off the wall for everybody; its owner still sees it, marked `hidden`, and
//! cannot put it back (sharing or editing never touches `hidden_at`). The PI already sees the
//! research ids in the dashboards, so the list names the owner by it; nothing else of the owner
//! is shown.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{clamp_paging, require_enabled};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::AppState;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// `true`: only hidden posts; `false`: only the ones on the wall; absent: both.
    pub hidden: Option<bool>,
    /// `true`: only posts with an unresolved report, the most recently reported first. `false`
    /// or absent: no filter.
    pub reported: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Item {
    pub post_id: i64,
    /// `worksheet` or `resource`.
    pub kind: String,
    /// The worksheet's id (what the preview is opened by); null for a resource.
    pub worksheet_id: Option<i64>,
    /// The resource's title, or the worksheet's.
    pub title: String,
    /// The owner's research id, whatever name the post is shown under.
    pub research_id: String,
    /// `code` or `anonymous`: how the owner chose to be shown.
    pub name: Option<String>,
    pub shared_at: Option<DateTime<Utc>>,
    pub hidden: bool,
    pub hidden_at: Option<DateTime<Utc>>,
    /// Unresolved reports (docs/COMMUNITY.md「回報」), by reason. The PI's eyes only.
    pub reports_open: i64,
    pub report_reasons: ReasonCounts,
    pub last_reported_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Default, Serialize)]
pub struct ReasonCounts {
    pub broken_link: i64,
    pub inappropriate: i64,
    pub copyright: i64,
}

#[derive(sqlx::FromRow)]
struct Row {
    post_id: i64,
    kind: String,
    worksheet_id: Option<i64>,
    title: String,
    research_id: String,
    name: Option<String>,
    shared_at: Option<DateTime<Utc>>,
    hidden: bool,
    hidden_at: Option<DateTime<Utc>>,
    broken_link: i64,
    inappropriate: i64,
    copyright: i64,
    last_reported_at: Option<DateTime<Utc>>,
    total: i64,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub items: Vec<Item>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

/// Shared posts of both kinds, plus the hidden ones the owner has withdrawn since (so the PI
/// can always put them back), newest first. A post of a deleted worksheet is not listed.
pub async fn list(state: &AppState, q: &Query) -> AppResult<Page> {
    require_enabled(&state.db).await?;
    let (limit, offset) = clamp_paging(q.limit, q.offset);
    let only_reported = q.reported == Some(true);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT p.id AS post_id, p.kind, p.worksheet_id, CASE WHEN p.kind = 'worksheet' THEN w.title ELSE p.title END AS title,
                t.research_id, p.share_name AS name, p.shared_at,
                (p.hidden_at IS NOT NULL) AS hidden, p.hidden_at,
                COALESCE(r.broken_link, 0) AS broken_link,
                COALESCE(r.inappropriate, 0) AS inappropriate,
                COALESCE(r.copyright, 0) AS copyright,
                r.last_reported_at, COUNT(*) OVER () AS total
           FROM community_posts p
           JOIN teachers t ON t.id = p.teacher_id
           LEFT JOIN worksheets w ON w.id = p.worksheet_id
           LEFT JOIN LATERAL (
                SELECT COUNT(*) FILTER (WHERE reason = 'broken_link') AS broken_link,
                       COUNT(*) FILTER (WHERE reason = 'inappropriate') AS inappropriate,
                       COUNT(*) FILTER (WHERE reason = 'copyright') AS copyright,
                       MAX(created_at) AS last_reported_at
                  FROM community_reports WHERE post_id = p.id AND status = 'open') r ON TRUE
          WHERE (p.shared_at IS NOT NULL OR p.hidden_at IS NOT NULL)
            AND (p.kind = 'resource' OR w.deleted_at IS NULL)
            AND ($1::BOOLEAN IS NULL OR (p.hidden_at IS NOT NULL) = $1)
            AND (NOT $4 OR r.last_reported_at IS NOT NULL)
          ORDER BY (CASE WHEN $4 THEN r.last_reported_at END) DESC NULLS LAST,
                   COALESCE(p.shared_at, p.hidden_at) DESC, p.id DESC
          LIMIT $2 OFFSET $3",
    )
    .bind(q.hidden)
    .bind(limit)
    .bind(offset)
    .bind(only_reported)
    .fetch_all(&state.db)
    .await?;
    Ok(Page {
        total: rows.first().map_or(0, |r| r.total),
        items: rows
            .into_iter()
            .map(|r| Item {
                post_id: r.post_id,
                kind: r.kind,
                worksheet_id: r.worksheet_id,
                title: r.title,
                research_id: r.research_id,
                name: r.name,
                shared_at: r.shared_at,
                hidden: r.hidden,
                hidden_at: r.hidden_at,
                reports_open: r.broken_link + r.inappropriate + r.copyright,
                report_reasons: ReasonCounts {
                    broken_link: r.broken_link,
                    inappropriate: r.inappropriate,
                    copyright: r.copyright,
                },
                last_reported_at: r.last_reported_at,
            })
            .collect(),
        limit,
        offset,
    })
}

/// Hides or restores one post. Logged (`community_post_hidden`) when the state changes.
pub async fn set_hidden(state: &AppState, pi_id: i64, post_id: i64, hidden: bool) -> AppResult<()> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let row: Option<(String, bool)> = sqlx::query_as(
        "SELECT kind, hidden_at IS NOT NULL FROM community_posts WHERE id = $1 FOR UPDATE",
    )
    .bind(post_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((kind, was_hidden)) = row else {
        return Err(AppError::not_found("找不到這則分享。"));
    };
    if was_hidden != hidden {
        sqlx::query(
            "UPDATE community_posts
                SET hidden_at = CASE WHEN $2 THEN now() END,
                    hidden_by = CASE WHEN $2 THEN $3 END
              WHERE id = $1",
        )
        .bind(post_id)
        .bind(hidden)
        .bind(pi_id)
        .execute(&mut *tx)
        .await?;
        log_usage(
            &mut *tx,
            pi_id,
            "community_post_hidden",
            json!({"post_id": post_id, "kind": kind, "hidden": hidden}),
        )
        .await?;
        // Hiding settles the open reports; restoring does not reopen them.
        if hidden {
            resolve_open(&mut tx, pi_id, post_id, &kind, "hidden").await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Marks the post's open reports `hidden` or `dismissed` and logs it (once, with the count)
/// when there were any. Returns how many were open.
async fn resolve_open(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pi_id: i64,
    post_id: i64,
    kind: &str,
    action: &str,
) -> AppResult<i64> {
    let n = sqlx::query(
        "UPDATE community_reports SET status = $2, resolved_at = now(), resolved_by = $3
          WHERE post_id = $1 AND status = 'open'",
    )
    .bind(post_id)
    .bind(action)
    .bind(pi_id)
    .execute(&mut **tx)
    .await?
    .rows_affected() as i64;
    if n > 0 {
        log_usage(
            &mut **tx,
            pi_id,
            "community_report_resolved",
            json!({"post_id": post_id, "kind": kind, "action": action, "reports": n}),
        )
        .await?;
    }
    Ok(n)
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ReportItem {
    pub id: i64,
    pub reason: String,
    /// The reporter's optional words; shown to the PI only.
    pub note: String,
    /// The reporter's research id.
    pub research_id: String,
    /// `open`, `hidden` or `dismissed`.
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct Reports {
    pub items: Vec<ReportItem>,
}

/// Every report of one post, open ones first, then newest first.
pub async fn reports_of(state: &AppState, post_id: i64) -> AppResult<Reports> {
    require_enabled(&state.db).await?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM community_posts WHERE id = $1)")
            .bind(post_id)
            .fetch_one(&state.db)
            .await?;
    if !exists {
        return Err(AppError::not_found("找不到這則分享。"));
    }
    let items = sqlx::query_as(
        "SELECT r.id, r.reason, r.note, t.research_id, r.status, r.created_at
           FROM community_reports r JOIN teachers t ON t.id = r.reporter_id
          WHERE r.post_id = $1
          ORDER BY (r.status = 'open') DESC, r.created_at DESC, r.id DESC",
    )
    .bind(post_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Reports { items })
}

/// 「不處理」: closes the post's open reports as dismissed. Returns how many were open (0 is
/// fine and logs nothing).
pub async fn dismiss_reports(state: &AppState, pi_id: i64, post_id: i64) -> AppResult<i64> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let kind: Option<String> =
        sqlx::query_scalar("SELECT kind FROM community_posts WHERE id = $1 FOR UPDATE")
            .bind(post_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(kind) = kind else {
        return Err(AppError::not_found("找不到這則分享。"));
    };
    let n = resolve_open(&mut tx, pi_id, post_id, &kind, "dismissed").await?;
    tx.commit().await?;
    Ok(n)
}
