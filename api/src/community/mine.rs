use super::*;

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
    /// 收到的貼紙數 (never who gave them).
    pub stickers: i64,
    /// 收到的貼紙, per kind: the kinds this worksheet has, in the preset order, never who gave them.
    pub sticker_kinds: Vec<StickerCount>,
    pub output: Option<String>,
    pub levels: Vec<Level>,
    pub cover: Option<Sheet>,
    /// The PI took the share down (it is `shared`, but nobody sees it).
    pub hidden: bool,
    pub note: String,
    pub links: Vec<Link>,
    pub images: Vec<ImageRef>,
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
    post_id: Option<i64>,
    title: String,
    updated_at: DateTime<Utc>,
    shared_at: Option<DateTime<Utc>>,
    share_name: Option<String>,
    allow_remix: bool,
    hidden: bool,
    body: String,
    output: Option<String>,
    saves: i64,
    remixes: i64,
    stickers: i64,
    sticker_kinds: sqlx::types::Json<std::collections::HashMap<String, i64>>,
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
    let list = MineList {
        shared_only: q.shared_only.unwrap_or(false),
        by_remixes: q.sort == Some(Sort::Remixed),
    };
    let rows = mine_rows(&state.db, teacher_id, &words, None, list, limit, offset).await?;
    let total = rows.first().map_or(0, |r| r.total);
    let items = mine_items(&state.db, rows, &words).await?;
    Ok(MinePage {
        items,
        total,
        limit,
        offset,
    })
}

/// 被借用 in all: how many times the caller's worksheets on the wall were taken from.
#[derive(Debug, Serialize)]
pub struct MineSummary {
    pub remixes: i64,
    /// 收到貼紙: stickers on the same worksheets (on the wall), never who gave them.
    pub stickers: i64,
}

pub async fn mine_summary(state: &AppState, teacher_id: i64) -> AppResult<MineSummary> {
    require_enabled(&state.db).await?;
    let remixes = sqlx::query_scalar(&format!(
        "SELECT COALESCE(SUM({REMIXES}), 0)::bigint
           FROM worksheets w JOIN community_posts p ON p.worksheet_id = w.id
          WHERE w.teacher_id = $1 AND w.deleted_at IS NULL AND {}",
        post_on_wall("p")
    ))
    .bind(teacher_id)
    .fetch_one(&state.db)
    .await?;
    let stickers = stickers::stickers_received(&state.db, teacher_id).await?;
    Ok(MineSummary { remixes, stickers })
}

/// One of the caller's worksheets as 我的分享 lists it: what 分享 on 我的作品 opens the dialog
/// with. Only hers, not deleted and with content (the ones that can be shared); a 404 otherwise,
/// like `PUT /worksheets/{id}/share`.
pub async fn mine_one(state: &AppState, teacher_id: i64, worksheet_id: i64) -> AppResult<Mine> {
    require_enabled(&state.db).await?;
    let words = search::Query::parse("");
    let rows = mine_rows(
        &state.db,
        teacher_id,
        &words,
        Some(worksheet_id),
        MineList::default(),
        1,
        0,
    )
    .await?;
    mine_items(&state.db, rows, &words)
        .await?
        .pop()
        .ok_or_else(|| AppError::not_found("找不到這份學習單。"))
}

/// How 我的分享 is listed: which worksheets, in which order.
#[derive(Clone, Copy, Default)]
struct MineList {
    /// Only the ones on the wall.
    shared_only: bool,
    /// Most borrowed first (after the search score, if any), instead of last edited first.
    by_remixes: bool,
}

async fn mine_rows(
    db: &PgPool,
    teacher_id: i64,
    words: &search::Query,
    only: Option<i64>,
    list: MineList,
    limit: i64,
    offset: i64,
) -> AppResult<Vec<MineRow>> {
    let kinds = stickers::sticker_kinds_sql("p");
    let mut qb = QueryBuilder::<Postgres>::new(format!(
        "SELECT w.id, p.id AS post_id, w.title, w.updated_at, p.shared_at, p.share_name,
                COALESCE(p.allow_remix, TRUE) AS allow_remix,
                (p.hidden_at IS NOT NULL) AS hidden, COALESCE(p.body, '') AS body,
                w.settings ->> 'output' AS output,
                (SELECT COUNT(*) FROM community_saves s WHERE s.post_id = p.id) AS saves,
                {REMIXES} AS remixes,
                {STICKERS_OF_P} AS stickers,
                {kinds} AS sticker_kinds,
                v.content, {LABELS} AS labels, {OBJECTIVES} AS objectives,
                COUNT(*) OVER () AS total
           FROM worksheets w
           LEFT JOIN community_posts p ON p.worksheet_id = w.id
           JOIN LATERAL (SELECT content FROM worksheet_versions
                          WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE
          WHERE w.teacher_id = "
    ));
    qb.push_bind(teacher_id);
    qb.push(" AND w.deleted_at IS NULL AND w.generated");
    if let Some(id) = only {
        qb.push(" AND w.id = ");
        qb.push_bind(id);
    }
    if list.shared_only {
        qb.push(format!(" AND {}", post_on_wall("p")));
    }
    words.push_filter(&mut qb, &FIELDS);
    qb.push(" ORDER BY ");
    if !words.is_empty() {
        words.push_score(&mut qb, &FIELDS);
        qb.push(" DESC, ");
    }
    if list.by_remixes {
        qb.push("remixes DESC, ");
    }
    qb.push("w.updated_at DESC, w.id DESC LIMIT ");
    qb.push_bind(limit);
    qb.push(" OFFSET ");
    qb.push_bind(offset);
    Ok(qb.build_query_as().fetch_all(db).await?)
}

async fn mine_items(
    db: &PgPool,
    rows: Vec<MineRow>,
    words: &search::Query,
) -> AppResult<Vec<Mine>> {
    let notes_on = crate::settings::community_resources_enabled(db).await?;
    let post_ids: Vec<i64> = rows.iter().filter_map(|r| r.post_id).collect();
    let (mut links, mut images) = if notes_on {
        (
            attachments::links_of(db, &post_ids).await?,
            attachments::images_of(db, &post_ids).await?,
        )
    } else {
        Default::default()
    };
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let post = r.post_id.unwrap_or_default();
        let content = content_of(r.content);
        let matched = explain(words, &r.title, &r.labels, &r.objectives);
        items.push(Mine {
            id: r.id,
            cover: cover(&r.title, &content),
            title: r.title,
            updated_at: r.updated_at,
            shared: r.shared_at.is_some(),
            shared_at: r.shared_at,
            name: r.share_name.as_deref().and_then(ShareName::parse),
            allow_remix: r.allow_remix,
            saves: r.saves,
            remixes: r.remixes,
            stickers: r.stickers,
            sticker_kinds: stickers::sticker_kinds(&r.sticker_kinds.0),
            output: r.output,
            levels: content.levels,
            hidden: r.hidden,
            note: if notes_on { r.body } else { String::new() },
            links: links.remove(&post).unwrap_or_default(),
            images: images.remove(&post).unwrap_or_default(),
            matched,
        });
    }
    Ok(items)
}
