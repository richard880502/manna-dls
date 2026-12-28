use super::*;

// ---------------------------------------------------------------- remix

/// What a copy (拿來改, 挑大題合成) never takes from a block of someone else's worksheet: the
/// author's 教師備註 (the share dialog promises other teachers never see it), `message`, the note
/// her own generation left her on the block (why a step failed in her account, or that it waits for
/// her material), and `supplied_material`, the private material her block was written from — its
/// title is her material's, not the printed document's. What belongs to the author and not to the
/// printed document: her notes, the block's message, and which material of hers the block was
/// written from. The answer keys (參考答案, 依據, 評分說明) do come along: the dialog says a remix
/// includes the 參考答案.
pub(crate) fn drop_author_notes(block: &mut crate::worksheet::Block) {
    block.teacher_notes.clear();
    block.message = None;
    block.supplied_material = None;
}

/// 拿來改: a private copy of a shared worksheet for the caller. Returns the copy's id.
///
/// The copy is the printed document (material text, settings and the latest version, with its
/// pictures and answer keys) and nothing that belongs to the owner: no lesson, class, 備課對話,
/// template, SOP, library material, 教師的要求 or brief, 「需要配圖」 words, 教師備註, what she deleted from the sheet
/// (字詞表 rows and 鷹架 kept for 恢復), no comments, proposals or history, and the ids that point
/// into the owner's SOP and templates are cleared. It starts private. `remixed_from` is
/// the only link back.
pub async fn remix(state: &AppState, teacher_id: i64, id: i64) -> AppResult<i64> {
    let db = &state.db;
    require_enabled(db).await?;
    let (owner, allow_remix) = shared_owner(db, id).await?;
    if owner == teacher_id {
        return Err(AppError::bad_request(
            "這是你自己的學習單，直接在我的備課裡編修就好。",
        ));
    }
    if !allow_remix {
        return Err(AppError::Forbidden("這份學習單的老師沒有開放改編。".into()));
    }
    let source = store::by_id(db, id)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))?;
    let store::Version {
        mut content,
        version_no,
        ..
    } = store::latest(db, id).await?;
    for objective in &mut content.objectives {
        objective.sop_id = None;
    }
    // About the author's class.
    content.class_design = None;
    // What she typed under 「需要配圖」 stays hers.
    let mut settings = source.settings.clone();
    settings.pictures.clear();
    if let Some(chosen) = &mut content.chosen {
        chosen.settings.pictures.clear();
    }
    for block in &mut content.blocks {
        block.sop_block_id = None;
        block.template_section_id = None;
        // Her discarded drafts, not the printed document.
        block.vocabulary_removed.clear();
        block.scaffolds_removed.clear();
        drop_author_notes(block);
    }
    let mut material = source.material.clone();
    material.source = MaterialSource {
        kind: SOURCE_PASTED.to_string(),
        ..MaterialSource::default()
    };
    let filename = auto_filename(&material, None);
    let brief = crate::worksheet::Brief::default();

    let mut tx = db.begin().await?;
    // Re-check inside the transaction: a withdrawal that came in meanwhile wins.
    let still: Option<bool> = sqlx::query_scalar(&format!(
        "SELECT p.allow_remix FROM worksheets w
           JOIN community_posts p ON p.worksheet_id = w.id
          WHERE w.id = $1 AND {} AND {} FOR SHARE OF w, p",
        visible("w"),
        post_on_wall("p")
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    if still != Some(true) {
        return Err(if still.is_some() {
            AppError::Forbidden("這份學習單的老師沒有開放改編。".into())
        } else {
            AppError::not_found(MSG_NOT_FOUND)
        });
    }
    let copy: i64 = sqlx::query_scalar(
        "INSERT INTO worksheets (teacher_id, title, filename, material, paragraph_seq, settings,
                                 suggested, brief, generated, remixed_from, entry)
         VALUES ($1, $2, $3, $4, $5, $6, $6, $7, TRUE, $8, 'community_remix') RETURNING id",
    )
    .bind(teacher_id)
    .bind(&source.title)
    .bind(&filename)
    .bind(sqlx::types::Json(&material))
    .bind(source.paragraph_seq)
    .bind(sqlx::types::Json(&settings))
    .bind(sqlx::types::Json(&brief))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    // The pictures of the slots: the same stored files (a picture never changes and is never
    // deleted), their own rows without the owner's model call.
    sqlx::query(
        "INSERT INTO worksheet_images (worksheet_id, teacher_id, block_id, slot_id, source, status,
                                       current, storage_key, content_type, bytes, width, height,
                                       sha256, finished_at)
         SELECT $1, $2, block_id, slot_id, source, status, TRUE, storage_key, content_type, bytes,
                width, height, sha256, now()
           FROM worksheet_images
          WHERE worksheet_id = $3 AND current AND status IN ('done', 'removed')",
    )
    .bind(copy)
    .bind(teacher_id)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    store::insert_version(&mut tx, copy, &content, &store::VersionSource::Created).await?;
    let blocks: Vec<(&str, &str)> = content
        .blocks
        .iter()
        .filter(|b| b.enabled)
        .map(|b| (b.id.as_str(), b.id.as_str()))
        .collect();
    process::adopt(&mut tx, teacher_id, copy, id, version_no, &blocks).await?;
    saves::save_in_tx(&mut tx, teacher_id, id).await?;
    notify_borrowed(
        &mut tx,
        owner,
        id,
        &source.title,
        &format!("borrowed:{copy}"),
    )
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "community_remix",
        json!({"worksheet_id": id, "copy_id": copy}),
    )
    .await?;
    tx.commit().await?;
    Ok(copy)
}

/// Where a copy came from, for 「改編自 …」: only while the original is still shared (and the
/// switch is on). Afterwards the copy says nothing about it.
#[derive(Debug, Serialize)]
pub struct RemixSource {
    pub id: i64,
    pub title: String,
    pub owner_name: String,
    /// The card the name links to; none for 「一位老師」.
    pub owner_key: Option<String>,
    /// The version of the original the copy was made from; none for a copy made before that was
    /// kept, and for the caller's own worksheet.
    pub version_no: Option<i32>,
}

/// [`RemixSource`] as [`source_columns`] reads it.
#[derive(sqlx::FromRow)]
pub(super) struct SourceRow {
    id: i64,
    title: String,
    code: Option<String>,
    key: Option<String>,
    version_no: Option<i32>,
}

impl From<SourceRow> for RemixSource {
    fn from(row: SourceRow) -> Self {
        Self {
            id: row.id,
            title: row.title,
            owner_key: owner_key(row.code.as_deref(), row.key),
            owner_name: owner_name(row.code),
            version_no: row.version_no,
        }
    }
}

/// The columns of a [`SourceRow`]: the source is `w`, its post `cp`, its owner `t`; `copy` is the
/// copy's id as SQL.
pub(super) fn source_columns(copy: &str) -> String {
    format!(
        "w.id, w.title, {OWNER_CODE} AS code, {OWNER_KEY} AS key,
         (SELECT a.source_version_no FROM community_adoptions a
           WHERE a.copy_id = {copy} AND a.source_id = w.id LIMIT 1) AS version_no"
    )
}

/// 通知 for the author: someone borrowed the worksheet. The payload names the worksheet only;
/// `dedupe_key` is what keeps one notice per borrowing (a remix, or one source of a composition).
pub(super) async fn notify_borrowed(
    tx: &mut sqlx::PgConnection,
    owner: i64,
    worksheet_id: i64,
    title: &str,
    dedupe_key: &str,
) -> sqlx::Result<()> {
    crate::notifications::notify(
        tx,
        owner,
        crate::notifications::Kind::Borrowed,
        json!({"worksheet_id": worksheet_id, "title": title}),
        Some(dedupe_key),
    )
    .await?;
    Ok(())
}

pub async fn remix_source(db: &PgPool, worksheet_id: i64) -> AppResult<Option<RemixSource>> {
    if !crate::settings::community_enabled(db).await? {
        return Ok(None);
    }
    let row: Option<SourceRow> = sqlx::query_as(&format!(
        "SELECT {}
           FROM worksheets c
           JOIN worksheets w ON w.id = c.remixed_from
           JOIN community_posts cp ON cp.worksheet_id = w.id
           JOIN teachers t ON t.id = w.teacher_id
          WHERE c.id = $1 AND {}",
        source_columns("c.id"),
        visible("w")
    ))
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(RemixSource::from))
}
