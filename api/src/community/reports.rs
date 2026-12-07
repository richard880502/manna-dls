//! 回報 (docs/COMMUNITY.md「回報」): a teacher tells the PI that a post on the wall has a broken
//! link, is inappropriate or breaks copyright. Nothing is hidden automatically (one teacher, or a
//! few, must not be able to take a colleague's work down); the PI decides in `moderation`.
//!
//! Privacy: the author and the other teachers learn nothing, not even that a report exists, so
//! no response of the wall carries a report field and a repeated report is answered the same
//! way whatever became of the first. The optional note is stored for the PI only and never
//! leaves this table except through the PI's list; research events carry `has_note`, never the
//! words.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{post_on_wall, require_enabled, require_resources, visible, MSG_NOT_FOUND};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::AppState;

/// Reports one teacher may file in 24 hours; more is a 409 (the API has no 429).
pub const DAILY_LIMIT: i64 = 10;
pub const MAX_NOTE_CHARS: usize = 300;

const MSG_RESOURCE_NOT_FOUND: &str = "找不到這則資源，它可能已經取消分享。";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    BrokenLink,
    Inappropriate,
    Copyright,
}

impl Reason {
    fn as_str(self) -> &'static str {
        match self {
            Self::BrokenLink => "broken_link",
            Self::Inappropriate => "inappropriate",
            Self::Copyright => "copyright",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportRequest {
    pub reason: Reason,
    /// Optional words for the PI, at most [`MAX_NOTE_CHARS`] characters.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Reported {
    pub reported: bool,
    /// The teacher had reported this post before; nothing was stored or logged this time.
    pub already: bool,
}

/// Reports a worksheet on the wall (main switch).
pub async fn report_worksheet(
    state: &AppState,
    reporter: i64,
    worksheet_id: i64,
    req: ReportRequest,
) -> AppResult<Reported> {
    require_enabled(&state.db).await?;
    let note = clean_note(req.note)?;
    let mut tx = state.db.begin().await?;
    // The post row is locked on its own wall condition: a withdrawal or a PI hide that commits
    // while this waits wins (see `post_on_wall`).
    let post: Option<(i64, i64)> = sqlx::query_as(&format!(
        "SELECT cp.id, cp.teacher_id
           FROM community_posts cp JOIN worksheets w ON w.id = cp.worksheet_id
          WHERE w.id = $1 AND {} AND {}
            FOR SHARE OF cp",
        visible("w"),
        post_on_wall("cp")
    ))
    .bind(worksheet_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (post_id, owner) = post.ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    file(tx, reporter, post_id, owner, "worksheet", req.reason, note).await
}

/// Reports a 資源 on the wall (both switches).
pub async fn report_resource(
    state: &AppState,
    reporter: i64,
    post_id: i64,
    req: ReportRequest,
) -> AppResult<Reported> {
    require_resources(&state.db).await?;
    let note = clean_note(req.note)?;
    let mut tx = state.db.begin().await?;
    let owner: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT cp.teacher_id FROM community_posts cp
          WHERE cp.id = $1 AND cp.kind = 'resource' AND {}
            FOR SHARE OF cp",
        post_on_wall("cp")
    ))
    .bind(post_id)
    .fetch_optional(&mut *tx)
    .await?;
    let owner = owner.ok_or_else(|| AppError::not_found(MSG_RESOURCE_NOT_FOUND))?;
    file(tx, reporter, post_id, owner, "resource", req.reason, note).await
}

pub(super) fn clean_note(note: Option<String>) -> AppResult<String> {
    let note = note.unwrap_or_default().trim().to_string();
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(AppError::bad_request(format!(
            "補充說明最多 {MAX_NOTE_CHARS} 個字。"
        )));
    }
    Ok(note)
}

/// The shared part: own post, repeat, daily limit, row and event in one transaction.
async fn file(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    reporter: i64,
    post_id: i64,
    owner: i64,
    kind: &str,
    reason: Reason,
    note: String,
) -> AppResult<Reported> {
    if owner == reporter {
        return Err(AppError::bad_request("這是你自己的分享，不能回報。"));
    }
    take_turn(&mut tx, reporter).await?;
    let before: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM community_reports WHERE post_id = $1 AND reporter_id = $2)",
    )
    .bind(post_id)
    .bind(reporter)
    .fetch_one(&mut *tx)
    .await?;
    if before {
        return Ok(Reported {
            reported: true,
            already: true,
        });
    }
    check_daily_limit(&mut tx, reporter).await?;
    sqlx::query(
        "INSERT INTO community_reports (post_id, reporter_id, reason, note) VALUES ($1, $2, $3, $4)",
    )
    .bind(post_id)
    .bind(reporter)
    .bind(reason.as_str())
    .bind(&note)
    .execute(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        reporter,
        "community_report",
        json!({
            "post_id": post_id, "kind": kind, "reason": reason.as_str(),
            "has_note": !note.is_empty(),
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(Reported {
        reported: true,
        already: false,
    })
}

/// Serialises one teacher's reports (of posts and of cards) so the daily count cannot be raced past.
pub(super) async fn take_turn(conn: &mut sqlx::PgConnection, reporter: i64) -> sqlx::Result<()> {
    sqlx::query("SELECT id FROM teachers WHERE id = $1 FOR NO KEY UPDATE")
        .bind(reporter)
        .execute(conn)
        .await?;
    Ok(())
}

/// 409 once the teacher has filed [`DAILY_LIMIT`] reports in 24 hours, posts and cards together.
pub(super) async fn check_daily_limit(
    conn: &mut sqlx::PgConnection,
    reporter: i64,
) -> AppResult<()> {
    let today: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM community_reports
                  WHERE reporter_id = $1 AND created_at > now() - interval '24 hours')
              + (SELECT COUNT(*) FROM community_card_reports
                  WHERE reporter_id = $1 AND created_at > now() - interval '24 hours')",
    )
    .bind(reporter)
    .fetch_one(conn)
    .await?;
    if today >= DAILY_LIMIT {
        return Err(AppError::Conflict(format!(
            "今天已經回報了 {DAILY_LIMIT} 則，請明天再回報。"
        )));
    }
    Ok(())
}
