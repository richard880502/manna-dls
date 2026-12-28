//! 分享學習單時可選教師歷程 (issue #713): besides the worksheet, its author may share parts of how
//! she designed it. What she ticks is kept as it read when she saved
//! (`community_process_versions`); a copy remembers what could be opened beside each of its
//! blocks when it was made (`community_adoptions`).
//!
//! What an adopter can open is decided on every read ([`OPENABLE`]): only while the source is on
//! the wall, and only what the author's newest choice still names. The rows stay either way. The
//! author is never told who opened what.

mod candidates;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder};

use super::{require_enabled, visible};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::worksheet::store;
use crate::AppState;

const MSG_GONE: &str = "有幾筆歷程已經不在了，請重新打開分享視窗再選一次。";
const MSG_NOT_SHARED: &str = "原作者已經不再分享這段說明。";

/// The kinds in the order the dialog shows them.
const KINDS: [&str; 6] = [
    "core",
    "chat",
    "version",
    "bookmark",
    "followup",
    "reflection",
];

/// A text of an item: about one block, or (`block_id` none) about the whole worksheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub block_id: Option<String>,
    pub heading: Option<String>,
    pub text: String,
}

impl Part {
    /// Whether it is shown beside this block of the author's worksheet.
    fn beside(&self, block_id: &str) -> bool {
        self.block_id.as_deref().is_none_or(|id| id == block_id)
    }
}

/// One record as its readers see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub kind: String,
    pub group: String,
    pub label: String,
    /// The author's own words (「說明」); Manna's answers and the versions are not.
    pub own: bool,
    pub parts: Vec<Part>,
}

/// One record the author can tick.
#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    #[serde(rename = "ref")]
    pub reference: String,
    pub shared: bool,
    #[serde(flatten)]
    pub item: Item,
}

/// The columns of a stored item, aliased `i`.
const ITEM_COLUMNS: &str =
    "i.id, i.ref AS reference, i.kind, i.group_label, i.label, i.own, i.parts";

#[derive(sqlx::FromRow)]
struct ItemRow {
    id: i64,
    reference: String,
    kind: String,
    group_label: String,
    label: String,
    own: bool,
    parts: Json<Vec<Part>>,
}

impl ItemRow {
    fn into_item(self) -> Item {
        Item {
            kind: self.kind,
            group: self.group_label,
            label: self.label,
            own: self.own,
            parts: self.parts.0,
        }
    }
}

// ---------------------------------------------------------------- the author's choice

/// The newest version of what she shares and its items; none before she first ticked something.
async fn newest(
    conn: &mut PgConnection,
    worksheet_id: i64,
) -> sqlx::Result<(Option<i64>, Vec<ItemRow>)> {
    let version: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM community_process_versions
          WHERE worksheet_id = $1 ORDER BY version_no DESC LIMIT 1",
    )
    .bind(worksheet_id)
    .fetch_optional(&mut *conn)
    .await?;
    let items = sqlx::query_as(&format!(
        "SELECT {ITEM_COLUMNS} FROM community_process_items i
          WHERE i.process_id = $1 ORDER BY i.position"
    ))
    .bind(version)
    .fetch_all(conn)
    .await?;
    Ok((version, items))
}

/// How many items she shares now.
pub(super) async fn shared_count(conn: &mut PgConnection, worksheet_id: i64) -> sqlx::Result<i64> {
    Ok(newest(conn, worksheet_id).await?.1.len() as i64)
}

/// Every record she can tick, the shared ones marked. One that is shared but whose record is gone
/// is listed with the text that is shared, so she can take it back.
async fn choices(
    conn: &mut PgConnection,
    teacher_id: i64,
    worksheet_id: i64,
) -> AppResult<Vec<Candidate>> {
    let mut all = candidates::of_worksheet(conn, teacher_id, worksheet_id).await?;
    let rank = |kind: &str| KINDS.iter().position(|k| *k == kind);
    for row in newest(conn, worksheet_id).await?.1 {
        if let Some(c) = all.iter_mut().find(|c| c.reference == row.reference) {
            c.shared = true;
            continue;
        }
        let reference = row.reference.clone();
        let item = row.into_item();
        let same = |c: &Candidate| c.item.kind == item.kind && c.item.group == item.group;
        let at = all
            .iter()
            .rposition(same)
            .or_else(|| {
                all.iter()
                    .rposition(|c| rank(&c.item.kind) <= rank(&item.kind))
            })
            .map_or(0, |last| last + 1);
        all.insert(
            at,
            Candidate {
                reference,
                shared: true,
                item,
            },
        );
    }
    Ok(all)
}

/// `GET /api/worksheets/{id}/share/process`: 404 for anybody but the owner.
pub async fn list(
    state: &AppState,
    teacher_id: i64,
    worksheet_id: i64,
) -> AppResult<Vec<Candidate>> {
    require_enabled(&state.db).await?;
    store::owned(&state.db, worksheet_id, teacher_id).await?;
    let mut conn = state.db.acquire().await?;
    choices(&mut conn, teacher_id, worksheet_id).await
}

/// Keeps what she ticked, as it reads now, when that is not what she already shares. The caller
/// holds the worksheet's row, so two saves take turns and a copy sees one of them whole.
pub(super) async fn save(
    conn: &mut PgConnection,
    teacher_id: i64,
    worksheet_id: i64,
    refs: &[String],
) -> AppResult<()> {
    let ticked: Vec<Candidate> = if refs.is_empty() {
        Vec::new()
    } else {
        let mut all = choices(conn, teacher_id, worksheet_id).await?;
        if refs.iter().any(|r| !all.iter().any(|c| c.reference == *r)) {
            return Err(AppError::bad_request(MSG_GONE));
        }
        all.retain(|c| refs.contains(&c.reference));
        all
    };
    let before: Vec<(String, Item)> = newest(conn, worksheet_id)
        .await?
        .1
        .into_iter()
        .map(|row| (row.reference.clone(), row.into_item()))
        .collect();
    let kept = |c: &Candidate| {
        before
            .iter()
            .any(|(reference, item)| *reference == c.reference && *item == c.item)
    };
    if ticked.len() == before.len() && ticked.iter().all(kept) {
        return Ok(());
    }
    let version: i64 = sqlx::query_scalar(
        "INSERT INTO community_process_versions (worksheet_id, version_no)
         SELECT $1, COALESCE(MAX(version_no), 0) + 1
           FROM community_process_versions WHERE worksheet_id = $1
         RETURNING id",
    )
    .bind(worksheet_id)
    .fetch_one(&mut *conn)
    .await?;
    if ticked.is_empty() {
        return Ok(());
    }
    let mut insert: QueryBuilder<Postgres> = QueryBuilder::new(
        "INSERT INTO community_process_items (process_id, position, ref, kind, group_label, label,
                                              own, parts) ",
    );
    insert.push_values(ticked.into_iter().zip(0..), |mut row, (c, position)| {
        row.push_bind(version)
            .push_bind(position)
            .push_bind(c.reference)
            .push_bind(c.item.kind)
            .push_bind(c.item.group)
            .push_bind(c.item.label)
            .push_bind(c.item.own)
            .push_bind(Json(c.item.parts));
    });
    insert.build().execute(conn).await?;
    Ok(())
}

// ---------------------------------------------------------------- a copy

/// Remembers where each block of a new copy came from and what could be opened beside it.
/// `blocks`: (the block in the copy, the block in the source). `source_version_no` is the version
/// the copy was made from. The caller has locked the source ([`save`]).
pub(super) async fn adopt(
    conn: &mut PgConnection,
    teacher_id: i64,
    copy_id: i64,
    source_id: i64,
    source_version_no: i32,
    blocks: &[(&str, &str)],
) -> sqlx::Result<()> {
    let (process, items) = newest(conn, source_id).await?;
    for (block, source_block) in blocks {
        let beside: Vec<&ItemRow> = items
            .iter()
            .filter(|i| i.parts.iter().any(|p| p.beside(source_block)))
            .collect();
        sqlx::query(
            "INSERT INTO community_adoptions (teacher_id, copy_id, block_id, source_id,
                                              source_version_no, source_block_id, process_id,
                                              item_ids, explained)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(teacher_id)
        .bind(copy_id)
        .bind(block)
        .bind(source_id)
        .bind(source_version_no)
        .bind(source_block)
        .bind(process)
        .bind(beside.iter().map(|i| i.id).collect::<Vec<i64>>())
        .bind(beside.iter().any(|i| i.own))
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// What can be opened in the copy `$1` now: the items `i` each block (`a`) had when it was
/// adopted, less those the author no longer shares. Its caller checks the community switch.
fn openable() -> String {
    format!(
        "community_adoptions a
           JOIN worksheets w ON w.id = a.source_id
           JOIN community_process_items i ON i.id = ANY(a.item_ids)
          WHERE a.copy_id = $1 AND {}
            AND i.ref IN (SELECT n.ref FROM community_process_items n
                           WHERE n.process_id = (SELECT v.id FROM community_process_versions v
                                                  WHERE v.worksheet_id = a.source_id
                                                  ORDER BY v.version_no DESC LIMIT 1))",
        visible("w")
    )
}

/// A block of a copy with something to open.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Explained {
    pub block_id: String,
    /// At least one of the items is the author's own words.
    pub own: bool,
}

/// The blocks of `worksheet_id` with something to open now, of those still in it (`present`).
pub async fn explanations(
    db: &PgPool,
    worksheet_id: i64,
    present: &[String],
) -> AppResult<Vec<Explained>> {
    if !crate::settings::community_enabled(db).await? {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(&format!(
        "SELECT a.block_id, bool_or(i.own) AS own FROM {}
            AND a.block_id = ANY($2)
          GROUP BY a.id, a.block_id ORDER BY a.id",
        openable()
    ))
    .bind(worksheet_id)
    .bind(present)
    .fetch_all(db)
    .await?)
}

/// 「打開原作者的說明」 of one block.
#[derive(Debug, Serialize)]
pub struct Explanation {
    #[serde(skip)]
    adoption_id: i64,
    pub own: bool,
    pub items: Vec<Item>,
}

/// What the author shares about one block of the caller's copy. The parts name the block as the
/// copy does. Reading it is not opening it ([`opened`]). 404 when nothing is shared (any more).
pub async fn explanation(
    state: &AppState,
    teacher_id: i64,
    worksheet_id: i64,
    block_id: &str,
) -> AppResult<Explanation> {
    #[derive(sqlx::FromRow)]
    struct Row {
        adoption_id: i64,
        source_block_id: String,
        #[sqlx(flatten)]
        item: ItemRow,
    }
    let db = &state.db;
    store::owned(db, worksheet_id, teacher_id).await?;
    let rows: Vec<Row> = if crate::settings::community_enabled(db).await? {
        sqlx::query_as(&format!(
            "SELECT a.id AS adoption_id, a.source_block_id, {ITEM_COLUMNS} FROM {}
                AND a.block_id = $2 ORDER BY i.position",
            openable()
        ))
        .bind(worksheet_id)
        .bind(block_id)
        .fetch_all(db)
        .await?
    } else {
        Vec::new()
    };
    let Some(adoption_id) = rows.first().map(|r| r.adoption_id) else {
        return Err(AppError::not_found(MSG_NOT_SHARED));
    };
    let items: Vec<Item> = rows
        .into_iter()
        .map(|row| {
            let mut item = row.item.into_item();
            item.parts.retain(|p| p.beside(&row.source_block_id));
            for id in item.parts.iter_mut().filter_map(|p| p.block_id.as_mut()) {
                *id = block_id.to_string();
            }
            item
        })
        .collect();
    Ok(Explanation {
        adoption_id,
        own: items.iter().any(|i| i.own),
        items,
    })
}

/// The caller sees the author's words about this block: the first time is kept, and every later
/// call answers it. 404 when there is no explanation of hers to open.
pub async fn opened(
    state: &AppState,
    teacher_id: i64,
    worksheet_id: i64,
    block_id: &str,
) -> AppResult<DateTime<Utc>> {
    let Explanation {
        adoption_id, own, ..
    } = explanation(state, teacher_id, worksheet_id, block_id).await?;
    if !own {
        return Err(AppError::not_found(MSG_NOT_SHARED));
    }
    let mut tx = state.db.begin().await?;
    let first: Option<DateTime<Utc>> = sqlx::query_scalar(
        "UPDATE community_adoptions SET first_opened_at = now()
          WHERE id = $1 AND first_opened_at IS NULL RETURNING first_opened_at",
    )
    .bind(adoption_id)
    .fetch_optional(&mut *tx)
    .await?;
    let at = match first {
        Some(at) => {
            log_usage(
                &mut *tx,
                teacher_id,
                "community_explanation_opened",
                json!({"worksheet_id": worksheet_id, "block_id": block_id,
                       "adoption_id": adoption_id}),
            )
            .await?;
            at
        }
        None => {
            sqlx::query_scalar("SELECT first_opened_at FROM community_adoptions WHERE id = $1")
                .bind(adoption_id)
                .fetch_one(&mut *tx)
                .await?
        }
    };
    tx.commit().await?;
    Ok(at)
}
