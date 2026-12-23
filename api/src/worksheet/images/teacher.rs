use super::*;
use crate::storage::Storage;
use sqlx::{Postgres, Transaction};

// ---------------------------------------------------------------- teacher actions

/// The latest content and the slot in it, or 404.
async fn slot_of(db: &PgPool, worksheet_id: i64, slot_id: &str) -> AppResult<(String, ImageSlot)> {
    let content = super::store::latest(db, worksheet_id).await?.content;
    find_slot(&content, slot_id)
        .map(|(b, s)| (b.id.clone(), s.clone()))
        .ok_or_else(|| AppError::not_found(MSG_SLOT_NOT_FOUND))
}

/// Takes the slot's current row out (a queued or running one is closed, so its job stops at its
/// next write).
pub(super) async fn retire_current(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    worksheet_id: i64,
    slot_id: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_images
            SET current = FALSE,
                status = CASE WHEN status IN ('queued', 'running') THEN 'skipped' ELSE status END,
                error_kind = CASE WHEN status IN ('queued', 'running') THEN 'replaced'
                                  ELSE error_kind END,
                finished_at = COALESCE(finished_at, now())
          WHERE worksheet_id = $1 AND slot_id = $2 AND current",
    )
    .bind(worksheet_id)
    .bind(slot_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// The teacher's upload, checked as an image and re-encoded: its original size and the JPEG.
pub(super) async fn checked_upload(filename: &str, data: &Bytes) -> AppResult<(usize, Normalized)> {
    let file_type = crate::materials::file_type_for_name(filename)
        .filter(|t| t.kind == crate::materials::Kind::Image)
        .ok_or_else(|| AppError::bad_request(MSG_NOT_AN_IMAGE))?;
    if !crate::materials::content_matches(file_type, data) {
        return Err(AppError::bad_request(MSG_UNREADABLE));
    }
    let original_bytes = data.len();
    let picture = normalize_blocking(data.to_vec())
        .await?
        .map_err(AppError::bad_request)?;
    Ok((original_bytes, picture))
}

/// Writes an uploaded picture as the slot's current row and puts it in storage; returns the
/// row id.
pub(super) async fn store_upload(
    tx: &mut Transaction<'_, Postgres>,
    storage: &dyn Storage,
    ws: &Worksheet,
    block_id: &str,
    slot_id: &str,
    picture: &Normalized,
) -> AppResult<i64> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO worksheet_images
           (worksheet_id, teacher_id, block_id, slot_id, source, status, current)
         VALUES ($1, $2, $3, $4, 'upload', 'queued', FALSE) RETURNING id",
    )
    .bind(ws.id)
    .bind(ws.teacher_id)
    .bind(block_id)
    .bind(slot_id)
    .fetch_one(&mut **tx)
    .await?;
    let key = storage_key(ws.id, id);
    storage
        .put(&key, MIME, picture.bytes.clone().into())
        .await
        .map_err(|e| {
            tracing::error!(worksheet_id = ws.id, error = %e, "storing an uploaded picture failed");
            AppError::Unavailable(MSG_NO_STORAGE.into())
        })?;
    sqlx::query(
        "UPDATE worksheet_images
            SET status = 'done', current = TRUE, storage_key = $2, content_type = $3,
                bytes = $4, width = $5, height = $6, sha256 = $7, finished_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(&key)
    .bind(MIME)
    .bind(picture.bytes.len() as i32)
    .bind(picture.width as i32)
    .bind(picture.height as i32)
    .bind(crate::auth::sha256_hex(&picture.bytes))
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

/// The teacher's note for a 重畫, trimmed; too long or with a web address is a 400.
pub fn checked_hint(hint: Option<&str>) -> AppResult<String> {
    let hint = crate::text::collapse_ws(hint.unwrap_or_default());
    max_chars_400("給這張圖的說明", &hint, HINT_CHARS)?;
    if names_a_resource(&hint) {
        return Err(AppError::bad_request("給這張圖的說明不能有網址。"));
    }
    Ok(hint)
}

/// 「重畫」: a new picture for the slot, with the teacher's note. 503 without pictures or
/// storage, 404 for an unknown slot, 400 for a slot that needs a real photo, 409 while its
/// picture is being made or when the worksheet's 重畫 are used up.
pub async fn regenerate(
    state: &AppState,
    ws: &Worksheet,
    slot_id: &str,
    hint: Option<&str>,
) -> AppResult<SlotState> {
    let hint = checked_hint(hint)?;
    if !state.images.enabled() {
        return Err(AppError::Unavailable(MSG_DISABLED.into()));
    }
    state.storage()?;
    let (block_id, slot) = slot_of(&state.db, ws.id, slot_id).await?;
    if slot.prompt_en.trim().is_empty() && hint.is_empty() {
        // A picture the teacher uploaded without a caption: nothing says what to draw.
        return Err(AppError::bad_request(MSG_NO_DESCRIPTION));
    }
    let max = i64::from(state.images.config().max_regenerations);
    let mut tx = state.db.begin().await?;
    super::store::lock(&mut tx, ws.id).await?;
    let busy: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM worksheet_images
                         WHERE worksheet_id = $1 AND slot_id = $2 AND current
                           AND status IN ('queued', 'running'))",
    )
    .bind(ws.id)
    .bind(slot_id)
    .fetch_one(&mut *tx)
    .await?;
    if busy {
        return Err(AppError::Conflict(MSG_BUSY.into()));
    }
    let used = regenerations_used(&mut *tx, ws.id).await?;
    if used >= max {
        return Err(AppError::Conflict(format!(
            "這份學習單的圖已經重畫 {max} 次，到上限了；可以上傳自己的圖。"
        )));
    }
    retire_current(&mut tx, ws.id, slot_id).await?;
    let (id, run): (i64, DateTime<Utc>) = sqlx::query_as(
        "INSERT INTO worksheet_images
           (worksheet_id, teacher_id, block_id, slot_id, source, status, regeneration, hint,
            started_at)
         VALUES ($1, $2, $3, $4, 'generated', 'queued', TRUE, $5, clock_timestamp())
         RETURNING id, started_at",
    )
    .bind(ws.id)
    .bind(ws.teacher_id)
    .bind(&block_id)
    .bind(slot_id)
    .bind(&hint)
    .fetch_one(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        ws.teacher_id,
        "worksheet_image_regenerated",
        json!({ "worksheet_id": ws.id, "slot_id": slot_id, "hint_chars": hint.chars().count(),
                "regenerations_used": used + 1 }),
    )
    .await?;
    tx.commit().await?;
    // Read the answer before the job starts: a fast job could otherwise finish first.
    let answer = slot_state_after(&state.db, ws.id, slot_id).await?;
    job::spawn(state, id, run);
    Ok(answer)
}

/// 「換成我的圖」: the teacher's picture (already checked as an image upload) becomes the
/// slot's. Stored as JPEG like every picture.
pub async fn replace_with_upload(
    state: &AppState,
    ws: &Worksheet,
    slot_id: &str,
    filename: &str,
    data: Bytes,
) -> AppResult<SlotState> {
    let storage = state.storage()?;
    let (block_id, _) = slot_of(&state.db, ws.id, slot_id).await?;
    let (original_bytes, picture) = checked_upload(filename, &data).await?;
    let mut tx = state.db.begin().await?;
    super::store::lock(&mut tx, ws.id).await?;
    retire_current(&mut tx, ws.id, slot_id).await?;
    store_upload(&mut tx, &*storage, ws, &block_id, slot_id, &picture).await?;
    log_usage(
        &mut *tx,
        ws.teacher_id,
        "worksheet_image_uploaded",
        json!({ "worksheet_id": ws.id, "slot_id": slot_id, "original_bytes": original_bytes,
                "stored_bytes": picture.bytes.len(), "width": picture.width,
                "height": picture.height }),
    )
    .await?;
    tx.commit().await?;
    slot_state_after(&state.db, ws.id, slot_id).await
}

/// 「拿掉」: the slot keeps its place in the block but prints nothing; 重畫 or an upload brings
/// a picture back.
pub async fn remove(state: &AppState, ws: &Worksheet, slot_id: &str) -> AppResult<SlotState> {
    let (block_id, _) = slot_of(&state.db, ws.id, slot_id).await?;
    let mut tx = state.db.begin().await?;
    super::store::lock(&mut tx, ws.id).await?;
    retire_current(&mut tx, ws.id, slot_id).await?;
    sqlx::query(
        "INSERT INTO worksheet_images
           (worksheet_id, teacher_id, block_id, slot_id, source, status, finished_at)
         VALUES ($1, $2, $3, $4, 'none', 'removed', now())",
    )
    .bind(ws.id)
    .bind(ws.teacher_id)
    .bind(&block_id)
    .bind(slot_id)
    .execute(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        ws.teacher_id,
        "worksheet_image_removed",
        json!({ "worksheet_id": ws.id, "slot_id": slot_id }),
    )
    .await?;
    tx.commit().await?;
    slot_state_after(&state.db, ws.id, slot_id).await
}
