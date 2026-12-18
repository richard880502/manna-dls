//! 用在學習單 (docs/COMMUNITY.md「資源用在學習單」): a teacher attaches a resource from the wall
//! (or one of her own) to one of her own worksheets, optionally to one block, as a reference for
//! herself. It is a live reference: nothing of the resource is copied into the worksheet, its
//! versions, prints, exports, shares, remixes or compositions, so withdrawing or hiding the
//! resource takes it away from every worksheet at once. Both community switches are required.

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::resources::{self, Card};
use super::{post_on_wall, require_resources};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::worksheet::store;
use crate::AppState;

/// At most this many resources on one worksheet.
pub const MAX_PER_WORKSHEET: i64 = 10;
const MSG_NOT_FOUND: &str = "找不到這則資源，它可能已經取消分享。";
const MSG_NO_BLOCK: &str = "這份學習單的最新版本裡沒有這個區塊。";
const MSG_FULL: &str = "每份學習單最多搭配 10 則資源，請先移除幾則再加。";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddRequest {
    pub post_id: i64,
    /// The block it goes with; absent: the whole worksheet.
    pub block_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Used {
    pub post_id: i64,
    pub block_id: Option<String>,
    pub resource: Card,
}

#[derive(Debug, Serialize)]
pub struct UsedPage {
    pub items: Vec<Used>,
    /// Attached resources nobody can read now (withdrawn or hidden by the PI): counted, not named.
    pub unavailable: i64,
    /// Live links from the shared original. Never write them to the private copy.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub original_links: Vec<super::attachments::Link>,
}

#[derive(Debug, Serialize)]
pub struct Removed {
    pub post_id: i64,
    pub used: bool,
}

#[derive(sqlx::FromRow)]
struct Attached {
    post_id: i64,
    block_id: Option<String>,
}

/// The resources attached to the caller's worksheet, oldest first.
pub async fn list(state: &AppState, teacher_id: i64, worksheet_id: i64) -> AppResult<UsedPage> {
    require_resources(&state.db).await?;
    store::owned(&state.db, worksheet_id, teacher_id).await?;
    let attached: Vec<Attached> = sqlx::query_as(
        "SELECT post_id, block_id FROM worksheet_resources
          WHERE worksheet_id = $1 ORDER BY created_at, post_id",
    )
    .bind(worksheet_id)
    .fetch_all(&state.db)
    .await?;
    let ids: Vec<i64> = attached.iter().map(|a| a.post_id).collect();
    let mut cards = resources::readable_cards(&state.db, teacher_id, &ids).await?;
    let mut items = Vec::new();
    for a in attached {
        if let Some(at) = cards.iter().position(|c| c.id == a.post_id) {
            items.push(Used {
                post_id: a.post_id,
                block_id: a.block_id,
                resource: cards.swap_remove(at),
            });
        }
    }
    let unavailable = ids.len() as i64 - items.len() as i64;
    let original_links = original_links(&state.db, worksheet_id).await?;
    Ok(UsedPage {
        items,
        unavailable,
        original_links,
    })
}

/// Recheck the source and its public resources every time, including for older remixes.
async fn original_links(
    db: &sqlx::PgPool,
    worksheet_id: i64,
) -> AppResult<Vec<super::attachments::Link>> {
    let post: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT p.id FROM worksheets copy
           JOIN worksheets source ON source.id = copy.remixed_from
           JOIN community_posts p ON p.worksheet_id = source.id
          WHERE copy.id = $1 AND source.deleted_at IS NULL AND {}",
        post_on_wall("p")
    ))
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?;
    let Some(post) = post else {
        return Ok(Vec::new());
    };
    let mut links = super::attachments::links_of(db, &[post])
        .await?
        .remove(&post)
        .unwrap_or_default();
    for resource in resources::linked_to_worksheet(db, post).await? {
        for link in resource.links {
            if !links.iter().any(|existing| existing.url == link.url) {
                links.push(link);
            }
        }
    }
    Ok(links)
}

/// Attaches a resource (again: moves it to another block). A resource that is not on the wall and
/// not the caller's own is a 404, like everywhere else.
pub async fn add(
    state: &AppState,
    teacher_id: i64,
    worksheet_id: i64,
    req: AddRequest,
) -> AppResult<Used> {
    require_resources(&state.db).await?;
    store::owned(&state.db, worksheet_id, teacher_id).await?;
    let mut tx = state.db.begin().await?;
    // Writers of this worksheet take turns; the count below cannot be raced past the limit.
    store::lock(&mut tx, worksheet_id).await?;
    // The post row itself is locked and checked on the wall, so a withdrawal that commits while
    // this waits wins.
    let readable: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT cp.id FROM community_posts cp
          WHERE cp.id = $1 AND cp.kind = 'resource'
            AND (cp.teacher_id = $2 OR ({}))
          FOR SHARE OF cp",
        post_on_wall("cp")
    ))
    .bind(req.post_id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    if readable.is_none() {
        return Err(AppError::not_found(MSG_NOT_FOUND));
    }
    let mut block_kind = None;
    if let Some(block_id) = &req.block_id {
        let content = store::latest(&mut *tx, worksheet_id).await?.content;
        let block = content
            .blocks
            .iter()
            .find(|b| &b.id == block_id)
            .ok_or_else(|| AppError::bad_request(MSG_NO_BLOCK))?;
        block_kind = Some(block.kind);
    }
    let before: Option<Option<String>> = sqlx::query_scalar(
        "SELECT block_id FROM worksheet_resources WHERE worksheet_id = $1 AND post_id = $2",
    )
    .bind(worksheet_id)
    .bind(req.post_id)
    .fetch_optional(&mut *tx)
    .await?;
    if before.is_none() {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM worksheet_resources WHERE worksheet_id = $1")
                .bind(worksheet_id)
                .fetch_one(&mut *tx)
                .await?;
        if count >= MAX_PER_WORKSHEET {
            return Err(AppError::Conflict(MSG_FULL.into()));
        }
    }
    sqlx::query(
        "INSERT INTO worksheet_resources (worksheet_id, post_id, block_id, teacher_id)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (worksheet_id, post_id) DO UPDATE SET block_id = EXCLUDED.block_id",
    )
    .bind(worksheet_id)
    .bind(req.post_id)
    .bind(&req.block_id)
    .bind(teacher_id)
    .execute(&mut *tx)
    .await?;
    if before.as_ref() != Some(&req.block_id) {
        let (own, saved): (bool, bool) = sqlx::query_as(
            "SELECT cp.teacher_id = $2,
                    EXISTS (SELECT 1 FROM community_saves s
                             WHERE s.post_id = cp.id AND s.teacher_id = $2)
               FROM community_posts cp WHERE cp.id = $1",
        )
        .bind(req.post_id)
        .bind(teacher_id)
        .fetch_one(&mut *tx)
        .await?;
        log_usage(
            &mut *tx,
            teacher_id,
            "community_resource_used",
            json!({"post_id": req.post_id, "worksheet_id": worksheet_id, "own": own,
                   "saved": saved, "block": req.block_id.is_some(), "block_kind": block_kind}),
        )
        .await?;
    }
    tx.commit().await?;
    let resource = resources::readable_cards(&state.db, teacher_id, &[req.post_id])
        .await?
        .pop()
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    Ok(Used {
        post_id: req.post_id,
        block_id: req.block_id,
        resource,
    })
}

/// Detaches a resource. It needs no readable post: a teacher can always clean up her own list.
pub async fn remove(
    state: &AppState,
    teacher_id: i64,
    worksheet_id: i64,
    post_id: i64,
) -> AppResult<Removed> {
    require_resources(&state.db).await?;
    store::owned(&state.db, worksheet_id, teacher_id).await?;
    let mut tx = state.db.begin().await?;
    let removed =
        sqlx::query("DELETE FROM worksheet_resources WHERE worksheet_id = $1 AND post_id = $2")
            .bind(worksheet_id)
            .bind(post_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if removed > 0 {
        log_usage(
            &mut *tx,
            teacher_id,
            "community_resource_unused",
            json!({"post_id": post_id, "worksheet_id": worksheet_id}),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Removed {
        post_id,
        used: false,
    })
}
