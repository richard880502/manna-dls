use super::*;

// ---------------------------------------------------------------- preview

#[derive(Debug, Serialize)]
pub struct Preview {
    #[serde(flatten)]
    pub meta: Meta,
    pub level: Level,
    /// The student version: what is printed on the worksheet, nothing else.
    pub sheet: Sheet,
    /// The blocks that version prints, in order: what 挑大題 offers (compose.rs).
    pub blocks: Vec<compose::PrintedBlock>,
    /// The owner's 說明, links and pictures (empty while the resources switch is off).
    pub note: String,
    pub links: Vec<Link>,
    pub images: Vec<ImageRef>,
    /// 資源 linked to this worksheet (on the wall under the same name): titles and public links.
    pub resources: Vec<resources::RelatedResource>,
}

async fn visible_meta(db: &PgPool, viewer: i64, id: i64) -> AppResult<(Meta, Content, i64)> {
    let sql = format!(
        "SELECT {CARD_COLUMNS}, NULL::timestamptz AS saved_at, 1::BIGINT AS total
           {CARD_FROM} WHERE w.id = $2 AND {}",
        visible("w")
    );
    let row: CardRow = sqlx::query_as(&sql)
        .bind(viewer)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let row = row.parts();
    Ok((row.meta, row.content, row.post_id))
}

/// Read-only content of one shared worksheet: its student sheet at `level` (the first version
/// when none is asked for), with the pictures it prints. Logged as `community_view` unless
/// `log_view` is false (the PI: her look at a post, often a reported one, is moderation, not a
/// teacher's use of the wall, and would count as a peer's view in the research timeline).
pub async fn preview(
    state: &AppState,
    viewer: i64,
    id: i64,
    level: Option<&str>,
    log_view: bool,
) -> AppResult<Preview> {
    require_enabled(&state.db).await?;
    let (meta, content, post_id) = visible_meta(&state.db, viewer, id).await?;
    let notes_on = crate::settings::community_resources_enabled(&state.db).await?;
    let (note, links, images) = if notes_on {
        text_of(&mut *state.db.acquire().await?, true, Some(post_id)).await?
    } else {
        Default::default()
    };
    let resources = if notes_on {
        resources::linked_to_worksheet(&state.db, post_id).await?
    } else {
        Vec::new()
    };
    let level = match level.filter(|l| !l.is_empty()) {
        Some(l) => Level::parse(l)
            .ok_or_else(|| AppError::bad_request("level 需為 basic、standard 或 advanced。"))?,
        None => content.levels.first().copied().unwrap_or(Level::Standard),
    };
    if !content.levels.contains(&level) {
        return Err(AppError::bad_request(format!(
            "這份學習單沒有{}。",
            level.label()
        )));
    }
    let mut sheet = project(&meta.title, &content, level, Audience::Student);
    // The passage is printed only where the version prints its own simplified text.
    if let Some(ws) = store::by_id(&state.db, id).await? {
        crate::worksheet::assemble::keep_original_text(&mut sheet, &content, &ws.material);
    }
    let slots: Vec<SlotState> = images::current(&state.db, id).await?;
    images::decorate(&mut sheet, &content, &slots);
    if log_view {
        log_usage(
            &state.db,
            viewer,
            "community_view",
            json!({"worksheet_id": id, "own": meta.is_mine, "level": level}),
        )
        .await?;
    }
    let blocks = compose::printed_blocks(&sheet);
    Ok(Preview {
        meta,
        level,
        sheet,
        blocks,
        note,
        links,
        images,
        resources,
    })
}

/// A picture of a shared worksheet that its sheet prints: the storage key and SHA-256.
pub async fn picture(state: &AppState, id: i64, image_id: i64) -> AppResult<(String, String)> {
    require_enabled(&state.db).await?;
    let shared: Option<i64> = sqlx::query_scalar(&format!(
        "SELECT id FROM worksheets w WHERE w.id = $1 AND {}",
        visible("w")
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    if shared.is_none() {
        return Err(AppError::not_found(MSG_NOT_FOUND));
    }
    // Only the current picture of a slot (what the sheet prints), never an older one.
    let current: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM worksheet_images WHERE id = $1 AND worksheet_id = $2 AND current",
    )
    .bind(image_id)
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    if current.is_none() {
        return Err(AppError::not_found("找不到這張圖。"));
    }
    images::stored(&state.db, id, image_id)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這張圖。"))
}
