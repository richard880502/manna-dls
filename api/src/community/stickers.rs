//! 貼紙 (docs/COMMUNITY.md「貼紙」): a teacher thanks a colleague with one preset sticker on a
//! shared worksheet. Preset keys only (no free text, nothing to moderate), one per teacher per
//! post, never on one's own work. The author learns the count, which stickers, and never who gave
//! them: no response of the wall carries a giver, and the research events name only the actor's
//! own teacher id like every other event.

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};

use super::{post_on_wall, require_enabled, visible, MSG_NOT_FOUND};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::AppState;

/// The preset set. Labels live in the web layer (`stickers.ts`); the database CHECK in
/// `0082_community_stickers.sql` lists the same keys.
pub const STICKERS: [&str; 5] = [
    "perfect_for_class",
    "thank_you",
    "students_loved_it",
    "so_useful",
    "clever_idea",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StickerRequest {
    pub sticker: String,
}

/// What a give or a take-back answers with: the viewer's own sticker now, and the total.
#[derive(Debug, Serialize)]
pub struct StickerState {
    pub id: i64,
    pub my_sticker: Option<String>,
    pub stickers: i64,
}

/// How many of one preset sticker a worksheet has.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StickerCount {
    pub sticker: String,
    pub count: i64,
}

/// The counts of one worksheet as 我的分享 lists them: the kinds it has, in the order of
/// [`STICKERS`], the kinds with none left out. Never who gave them.
pub fn sticker_kinds(counts: &std::collections::HashMap<String, i64>) -> Vec<StickerCount> {
    STICKERS
        .iter()
        .filter_map(|key| {
            Some(StickerCount {
                sticker: (*key).to_string(),
                count: *counts.get(*key)?,
            })
        })
        .collect()
}

/// A sticker row that was just written. `post_id` and `author_id` are for in-process hooks only
/// (notifications); neither is ever serialized to a client.
#[derive(Debug, Clone)]
pub struct GivenSticker {
    pub post_id: i64,
    pub worksheet_id: i64,
    /// The post's author: who to notify. Never sent to clients.
    pub author_id: i64,
    pub giver_id: i64,
    pub sticker: String,
    /// The giver had no sticker on this post before (false: she changed it).
    pub first_time: bool,
}

/// 收到貼紙 N 張: the stickers on the teacher's worksheets that are on the wall now (shared, not
/// hidden by the PI, not deleted), the same population 被借用 counts in 我的分享. A withdrawn post
/// keeps its stickers in the table; they count again when it is shared again.
pub async fn stickers_received(db: &PgPool, teacher_id: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM community_stickers s
           JOIN community_posts p ON p.id = s.post_id
           JOIN worksheets w ON w.id = p.worksheet_id
          WHERE p.teacher_id = $1 AND w.deleted_at IS NULL AND {}",
        post_on_wall("p")
    ))
    .bind(teacher_id)
    .fetch_one(db)
    .await?)
}

/// The one notification the author has for this giver must name the sticker she has now. No row
/// (an older notice) is fine.
async fn name_sticker_in_tx(
    tx: &mut PgConnection,
    author_id: i64,
    key: &str,
    sticker: &str,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE notifications SET payload = payload || jsonb_build_object('sticker', $3::text)
          WHERE teacher_id = $1 AND dedupe_key = $2",
    )
    .bind(author_id)
    .bind(key)
    .bind(sticker)
    .execute(tx)
    .await?;
    Ok(())
}

/// Gives or changes the giver's sticker on a worksheet on the wall, **inside the caller's
/// transaction**. The author's notification is written here, on the same `tx`, when this is the
/// giver's first sticker on the post: the dedupe key keeps it one even after a take-back, and the
/// one that is there names the sticker she has now, whether she changed it or gave another one
/// after a take-back. Rules
/// are re-checked here with the post row locked on its own wall condition, so a withdrawal or a PI
/// hide that commits meanwhile wins. Giving the same sticker again changes nothing (`None`, not
/// logged).
pub async fn give_in_tx(
    tx: &mut PgConnection,
    giver: i64,
    worksheet_id: i64,
    sticker: &str,
) -> AppResult<Option<GivenSticker>> {
    if !STICKERS.contains(&sticker) {
        return Err(AppError::bad_request("沒有這種貼紙。"));
    }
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
    let Some((post_id, author_id)) = post else {
        return Err(AppError::not_found(MSG_NOT_FOUND));
    };
    if author_id == giver {
        return Err(AppError::bad_request(
            "這是你自己的學習單，貼紙是送給別人的。",
        ));
    }
    // Insert first, then read: `SELECT … FOR UPDATE` on a row that does not exist yet locks
    // nothing, so two concurrent first gives would both see `before = None` and both be logged as
    // the first. The unique index makes the insert atomic; a row that came back is this one's.
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO community_stickers (post_id, teacher_id, sticker) VALUES ($1, $2, $3)
         ON CONFLICT (post_id, teacher_id) DO NOTHING RETURNING id",
    )
    .bind(post_id)
    .bind(giver)
    .bind(sticker)
    .fetch_optional(&mut *tx)
    .await?;
    let before: Option<String> = if inserted.is_some() {
        None
    } else {
        let old: Option<String> = sqlx::query_scalar(
            "SELECT sticker FROM community_stickers WHERE post_id = $1 AND teacher_id = $2
               FOR UPDATE",
        )
        .bind(post_id)
        .bind(giver)
        .fetch_optional(&mut *tx)
        .await?;
        if old.as_deref() == Some(sticker) {
            return Ok(None);
        }
        sqlx::query(
            "UPDATE community_stickers SET sticker = $3 WHERE post_id = $1 AND teacher_id = $2",
        )
        .bind(post_id)
        .bind(giver)
        .bind(sticker)
        .execute(&mut *tx)
        .await?;
        old
    };
    log_usage(
        &mut *tx,
        giver,
        "community_sticker_given",
        json!({
            "worksheet_id": worksheet_id, "post_id": post_id, "sticker": sticker,
            "changed_from": before,
        }),
    )
    .await?;
    // 通知 for the author: a sticker arrived. The payload names the worksheet and the sticker, and
    // the dedupe key names the giver, so a take-back and a second give stay one notification for
    // her; when she changes her sticker the one notification carries the new key.
    let key = format!("sticker:{post_id}:{giver}");
    if before.is_none() {
        let title: String = sqlx::query_scalar("SELECT title FROM worksheets WHERE id = $1")
            .bind(worksheet_id)
            .fetch_one(&mut *tx)
            .await?;
        let written = crate::notifications::notify(
            &mut *tx,
            author_id,
            crate::notifications::Kind::Sticker,
            json!({"worksheet_id": worksheet_id, "title": title, "sticker": sticker}),
            Some(&key),
        )
        .await?;
        if !written {
            // A take-back and a give of another sticker: the dedupe key kept the one notification,
            // so it must be told the sticker she has now.
            name_sticker_in_tx(&mut *tx, author_id, &key, sticker).await?;
        }
    } else {
        // She changed her sticker: no new notification (the dedupe key keeps it one), but the one
        // she has must name the sticker she has now.
        name_sticker_in_tx(&mut *tx, author_id, &key, sticker).await?;
    }
    Ok(Some(GivenSticker {
        post_id,
        worksheet_id,
        author_id,
        giver_id: giver,
        sticker: sticker.to_string(),
        first_time: before.is_none(),
    }))
}

/// `PUT /api/community/worksheets/{id}/sticker`.
pub async fn give(
    state: &AppState,
    giver: i64,
    worksheet_id: i64,
    req: StickerRequest,
) -> AppResult<StickerState> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    give_in_tx(&mut tx, giver, worksheet_id, &req.sticker).await?;
    tx.commit().await?;
    state_of(&state.db, giver, worksheet_id).await
}

/// `DELETE /api/community/worksheets/{id}/sticker`: taking it back needs no visible worksheet
/// (like un-saving); nothing to take back is not an error.
pub async fn take_back(state: &AppState, giver: i64, worksheet_id: i64) -> AppResult<StickerState> {
    require_enabled(&state.db).await?;
    let mut tx = state.db.begin().await?;
    let removed: Option<(i64, String)> = sqlx::query_as(
        "DELETE FROM community_stickers
          WHERE teacher_id = $1
            AND post_id = (SELECT id FROM community_posts WHERE worksheet_id = $2)
         RETURNING post_id, sticker",
    )
    .bind(giver)
    .bind(worksheet_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((post_id, sticker)) = removed {
        log_usage(
            &mut *tx,
            giver,
            "community_sticker_removed",
            json!({"worksheet_id": worksheet_id, "post_id": post_id, "sticker": sticker}),
        )
        .await?;
    }
    tx.commit().await?;
    state_of(&state.db, giver, worksheet_id).await
}

async fn state_of(db: &PgPool, viewer: i64, worksheet_id: i64) -> AppResult<StickerState> {
    // The count follows the wall: a post that is no longer shared, hidden or deleted counts 0,
    // like the cards and 我的分享. The viewer's own sticker is still hers.
    let (mine, total): (Option<String>, i64) = sqlx::query_as(&format!(
        "SELECT (SELECT sticker FROM community_stickers
                  WHERE post_id = cp.id AND teacher_id = $1),
                (SELECT COUNT(*) FROM community_stickers st
                  WHERE st.post_id = cp.id AND {} AND {})
           FROM community_posts cp JOIN worksheets w ON w.id = cp.worksheet_id
          WHERE cp.worksheet_id = $2",
        post_on_wall("cp"),
        visible("w")
    ))
    .bind(viewer)
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?
    .unwrap_or((None, 0));
    Ok(StickerState {
        id: worksheet_id,
        my_sticker: mine,
        stickers: total,
    })
}

/// SQL: how many stickers the post aliased `$p` has.
macro_rules! stickers_sql {
    ($p:literal) => {
        concat!(
            "(SELECT COUNT(*) FROM community_stickers st WHERE st.post_id = ",
            $p,
            ".id)"
        )
    };
}
pub(crate) use stickers_sql;

/// SQL: how many of each preset sticker the post aliased `$p` has, as a JSON object keyed by the
/// sticker key. The same rows [`stickers_sql!`] counts (every sticker of the post, on the wall or
/// not), so the kinds always add up to that number.
pub(crate) fn sticker_kinds_sql(p: &str) -> String {
    format!(
        "(SELECT COALESCE(jsonb_object_agg(k.sticker, k.n), '{{}}'::jsonb)
           FROM (SELECT s.sticker, COUNT(*) AS n FROM community_stickers s
                  WHERE s.post_id = {p}.id GROUP BY s.sticker) k)"
    )
}

/// SQL: the sticker the viewer (`$1`) gave the post aliased `$p`.
macro_rules! my_sticker_sql {
    ($p:literal) => {
        concat!(
            "(SELECT st.sticker FROM community_stickers st WHERE st.post_id = ",
            $p,
            ".id AND st.teacher_id = $1)"
        )
    };
}
pub(crate) use my_sticker_sql;
