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
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Item {
    pub post_id: i64,
    /// `worksheet` or `resource`.
    pub kind: String,
    /// The resource's title, or the worksheet's.
    pub title: String,
    /// The owner's research id, whatever name the post is shown under.
    pub research_id: String,
    /// `code` or `anonymous`: how the owner chose to be shown.
    pub name: Option<String>,
    pub shared_at: Option<DateTime<Utc>>,
    pub hidden: bool,
    pub hidden_at: Option<DateTime<Utc>>,
    #[serde(skip)]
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
    let items: Vec<Item> = sqlx::query_as(
        "SELECT p.id AS post_id, p.kind, CASE WHEN p.kind = 'worksheet' THEN w.title ELSE p.title END AS title,
                t.research_id, p.share_name AS name, p.shared_at,
                (p.hidden_at IS NOT NULL) AS hidden, p.hidden_at, COUNT(*) OVER () AS total
           FROM community_posts p
           JOIN teachers t ON t.id = p.teacher_id
           LEFT JOIN worksheets w ON w.id = p.worksheet_id
          WHERE (p.shared_at IS NOT NULL OR p.hidden_at IS NOT NULL)
            AND (p.kind = 'resource' OR w.deleted_at IS NULL)
            AND ($1::BOOLEAN IS NULL OR (p.hidden_at IS NOT NULL) = $1)
          ORDER BY COALESCE(p.shared_at, p.hidden_at) DESC, p.id DESC
          LIMIT $2 OFFSET $3",
    )
    .bind(q.hidden)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await?;
    Ok(Page {
        total: items.first().map_or(0, |i| i.total),
        items,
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
    }
    tx.commit().await?;
    Ok(())
}
