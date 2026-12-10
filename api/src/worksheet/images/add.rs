//! 「加一張圖」: a NEW picture slot on a worksheet block (issue #355 part 1).
//!
//! 重畫 / 換成我的圖 / 拿掉 only work on a slot the text model already wrote. Here the teacher
//! adds one to a block that still has room (at most `MAX_SLOTS_PER_BLOCK`): a picture Manna
//! draws ([`NewPicture::Draw`], queued and drawn by `job`), or the teacher's own upload
//! ([`NewPicture::Upload`], checked and stored here the way 換成我的圖 does it).
//!
//! Everything happens in one transaction after `store::lock_latest`: the picture row, a new
//! version whose source is `Pictures { action: "add", .. }`, and a `worksheet_block_history`
//! row whose `picture_undo` says the slot was added — so 「復原上一版」 takes the picture away
//! again. The description and the caption are never logged: only their lengths, the picture's
//! size, dimensions and hash.

use bytes::Bytes;
use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::types::Json;

use super::job;
use super::undo::{self, PictureUndo, SlotChange};
use super::{
    clip, names_a_resource, normalize_blocking, storage_key, ImageSlot, SlotKind, ALT_CHARS,
    CAPTION_CHARS, MAX_SLOTS_PER_BLOCK, MIME, MSG_DISABLED, MSG_NOT_AN_IMAGE, MSG_NO_STORAGE,
    MSG_UNREADABLE, PROMPT_CHARS, PURPOSE_CHARS,
};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::worksheet::ai as ws_ai;
use crate::worksheet::store::{self as store, Worksheet};
use crate::AppState;

/// What the teacher adds.
#[derive(Debug, Clone)]
pub enum NewPicture {
    /// 請 Manna 畫: what to draw (checked), and the caption (checked, may be empty).
    Draw {
        description: String,
        caption: String,
    },
    /// 上傳我的圖: the uploaded file (not checked yet) and the caption (checked, may be empty).
    Upload {
        filename: String,
        data: Bytes,
        caption: String,
    },
}

/// The description of a 請 Manna 畫 (whitespace collapsed): the 400s of the spec.
pub fn checked_description(raw: Option<&str>) -> AppResult<String> {
    let description = crate::text::collapse_ws(raw.unwrap_or_default());
    if description.is_empty() {
        return Err(AppError::bad_request("請寫一句要畫什麼。"));
    }
    max_chars_400("要畫什麼", &description, PROMPT_CHARS)?;
    if names_a_resource(&description) {
        return Err(AppError::bad_request("要畫什麼不能有網址。"));
    }
    Ok(description)
}

/// The caption (whitespace collapsed, may be empty): the 400s of the spec.
pub fn checked_caption(raw: Option<&str>) -> AppResult<String> {
    let caption = crate::text::collapse_ws(raw.unwrap_or_default());
    max_chars_400("圖說", &caption, CAPTION_CHARS)?;
    if names_a_resource(&caption) {
        return Err(AppError::bad_request("圖說不能有網址。"));
    }
    Ok(caption)
}

/// The slot the picture gets (pure): `id` given; the fields as the spec says for each kind.
pub fn new_slot(id: String, picture: &NewPicture) -> ImageSlot {
    match picture {
        NewPicture::Draw {
            description,
            caption,
        } => ImageSlot {
            id,
            kind: SlotKind::Scene,
            purpose_zh: clip(description, PURPOSE_CHARS),
            prompt_en: description.clone(),
            alt_en: clip(description, ALT_CHARS),
            caption: caption.clone(),
        },
        NewPicture::Upload { caption, .. } => ImageSlot {
            id,
            kind: SlotKind::Scene,
            purpose_zh: "老師上傳的圖".to_string(),
            prompt_en: caption.clone(),
            alt_en: clip(caption, ALT_CHARS),
            caption: caption.clone(),
        },
    }
}

/// Adds the slot and its picture (everything in the spec's "What is written"); returns the new
/// slot id. Checks in the spec's order (the body checks are done by the callers through
/// [`checked_description`] and [`checked_caption`]).
pub async fn add_picture(
    state: &AppState,
    ws: &Worksheet,
    block_id: &str,
    picture: NewPicture,
) -> AppResult<String> {
    let drawing = matches!(picture, NewPicture::Draw { .. });
    // An upload is checked and re-encoded before anything is written, like 換成我的圖.
    let upload = match &picture {
        NewPicture::Upload { filename, data, .. } => {
            let file_type = crate::materials::file_type_for_name(filename)
                .filter(|t| t.kind == crate::materials::Kind::Image)
                .ok_or_else(|| AppError::bad_request(MSG_NOT_AN_IMAGE))?;
            if !crate::materials::content_matches(file_type, data) {
                return Err(AppError::bad_request(MSG_UNREADABLE));
            }
            let original_bytes = data.len();
            let normalized = normalize_blocking(data.to_vec())
                .await?
                .map_err(AppError::bad_request)?;
            Some((original_bytes, normalized))
        }
        NewPicture::Draw { .. } => None,
    };
    store::owned(&state.db, ws.id, ws.teacher_id).await?;
    if drawing && !state.images.enabled() {
        return Err(AppError::Unavailable(MSG_DISABLED.into()));
    }
    let storage = state.storage()?;
    if ws_ai::is_running(state, ws.id).await? {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再加圖。".to_string(),
        ));
    }
    crate::worksheet::ai::adapt::ensure_not_adapting(&state.db, ws.id).await?;

    let mut tx = state.db.begin().await?;
    let latest = store::lock_latest(&mut tx, ws.id).await?;
    let mut content = latest.content;
    let pos = content
        .blocks
        .iter()
        .position(|b| b.id == block_id)
        .ok_or_else(|| AppError::not_found("找不到這個區塊。"))?;
    if content.blocks[pos].image_slots.len() >= MAX_SLOTS_PER_BLOCK {
        return Err(AppError::Conflict(format!(
            "這一區已經有 {MAX_SLOTS_PER_BLOCK} 個圖片位置了；可以在原本的圖上按「重畫」或「換成我的圖」。"
        )));
    }
    if drawing {
        let max = i64::from(state.images.config().max_per_worksheet);
        let generated: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT slot_id) FROM worksheet_images
              WHERE worksheet_id = $1 AND source = 'generated' AND NOT regeneration",
        )
        .bind(ws.id)
        .fetch_one(&mut *tx)
        .await?;
        if generated >= max {
            return Err(AppError::Conflict(format!(
                "這份學習單自動產生的圖已經到上限（{max} 張）；可以上傳自己的圖。"
            )));
        }
    }

    let slot_id = super::actions::unique_slot_id(
        &content,
        block_id,
        &format!("a{}", latest.version_no + 1),
        1,
    );
    let before = content.blocks[pos].clone();

    // 1. The picture row.
    let (image_id, started_at) = match &upload {
        Some((_, normalized)) => {
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO worksheet_images
                   (worksheet_id, teacher_id, block_id, slot_id, source, status, current)
                 VALUES ($1, $2, $3, $4, 'upload', 'queued', FALSE) RETURNING id",
            )
            .bind(ws.id)
            .bind(ws.teacher_id)
            .bind(block_id)
            .bind(&slot_id)
            .fetch_one(&mut *tx)
            .await?;
            let key = storage_key(ws.id, id);
            storage
                .put(&key, MIME, normalized.bytes.clone().into())
                .await
                .map_err(|e| {
                    tracing::error!(
                        worksheet_id = ws.id,
                        error = %e,
                        "storing an uploaded picture failed"
                    );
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
            .bind(normalized.bytes.len() as i32)
            .bind(normalized.width as i32)
            .bind(normalized.height as i32)
            .bind(crate::auth::sha256_hex(&normalized.bytes))
            .execute(&mut *tx)
            .await?;
            (id, None)
        }
        None => {
            let row: (i64, DateTime<Utc>) = sqlx::query_as(
                "INSERT INTO worksheet_images
                   (worksheet_id, teacher_id, block_id, slot_id, source, status, started_at)
                 VALUES ($1, $2, $3, $4, 'generated', 'queued', clock_timestamp())
                 RETURNING id, started_at",
            )
            .bind(ws.id)
            .bind(ws.teacher_id)
            .bind(block_id)
            .bind(&slot_id)
            .fetch_one(&mut *tx)
            .await?;
            (row.0, Some(row.1))
        }
    };

    // 2. The new version with the slot at the end of the block.
    let slot = new_slot(slot_id.clone(), &picture);
    let description_chars = slot.prompt_en.chars().count();
    content.blocks[pos].image_slots.push(slot);
    content.normalise().map_err(AppError::bad_request)?;
    let after = content.blocks[pos].clone();
    let source = store::VersionSource::Pictures {
        action: "add",
        block_id: block_id.to_string(),
        block_ids: vec![block_id.to_string()],
        slot_id: slot_id.clone(),
        image_id,
        hint: String::new(),
    };
    let saved = store::insert_version(&mut tx, ws.id, &content, &source).await?;
    let pictures = undo::snapshot(&mut *tx, ws.id).await?;
    store::set_version_pictures(
        &mut *tx,
        ws.id,
        saved.version_no,
        &undo::snapshot_json(&pictures),
    )
    .await?;

    // 3. The history row 「復原上一版」 takes back.
    let picture_undo = PictureUndo {
        slots: vec![SlotChange {
            slot_id: slot_id.clone(),
            added: true,
            before: None,
            after: Some(image_id),
        }],
    };
    sqlx::query(
        "INSERT INTO worksheet_block_history
           (worksheet_id, block_id, block, version_no, after_block, picture_undo)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(ws.id)
    .bind(block_id)
    .bind(Json(&before))
    .bind(saved.version_no)
    .bind(Json(&after))
    .bind(picture_undo.to_json())
    .execute(&mut *tx)
    .await?;

    // 4. Counts and sizes only; never the description or the caption.
    let source_kind = if drawing { "generated" } else { "upload" };
    let mut usage = json!({
        "worksheet_id": ws.id,
        "block_id": block_id,
        "slot_id": slot_id,
        "source": source_kind,
        "version_no": saved.version_no,
    });
    match &upload {
        Some((original_bytes, normalized)) => {
            usage["original_bytes"] = json!(original_bytes);
            usage["stored_bytes"] = json!(normalized.bytes.len());
            usage["width"] = json!(normalized.width);
            usage["height"] = json!(normalized.height);
        }
        None => {
            usage["description_chars"] = json!(description_chars);
        }
    }
    log_usage(
        &mut *tx,
        ws.teacher_id,
        "worksheet_image_added",
        usage,
    )
    .await?;
    tx.commit().await?;
    if let Some(run) = started_at {
        job::spawn(state, image_id, run);
    }
    Ok(slot_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(e: AppError) -> String {
        e.user_message().unwrap_or_default().to_string()
    }

    #[test]
    fn description_is_required() {
        assert_eq!(
            message(checked_description(None).unwrap_err()),
            "請寫一句要畫什麼。"
        );
        assert_eq!(
            message(checked_description(Some("   \n\t ")).unwrap_err()),
            "請寫一句要畫什麼。"
        );
    }

    #[test]
    fn description_is_collapsed() {
        assert_eq!(
            checked_description(Some("  兩位\n\t學生  在教室 討論  ")).unwrap(),
            "兩位 學生 在教室 討論"
        );
    }

    #[test]
    fn description_is_capped() {
        let too_long = "畫".repeat(PROMPT_CHARS + 1);
        assert!(checked_description(Some(&too_long)).is_err());
    }

    #[test]
    fn description_has_no_address() {
        assert_eq!(
            message(checked_description(Some("看 https://example.com")).unwrap_err()),
            "要畫什麼不能有網址。"
        );
    }

    #[test]
    fn caption_may_be_empty() {
        assert_eq!(checked_caption(None).unwrap(), "");
        assert_eq!(checked_caption(Some("  \n ")).unwrap(), "");
        assert_eq!(checked_caption(Some(" 第 1 題 ")).unwrap(), "第 1 題");
    }

    #[test]
    fn caption_is_capped() {
        let too_long = "說".repeat(CAPTION_CHARS + 1);
        let e = checked_caption(Some(&too_long)).unwrap_err();
        assert!(e.user_message().is_some());
    }

    #[test]
    fn caption_has_no_address() {
        assert_eq!(
            message(checked_caption(Some("圖說 www.example.com")).unwrap_err()),
            "圖說不能有網址。"
        );
    }

    #[test]
    fn draw_slot_fields() {
        let picture = NewPicture::Draw {
            description: "兩位學生在教室裡看著一張地圖討論".to_string(),
            caption: "第 1 題".to_string(),
        };
        let slot = new_slot("b3-xa1n1".to_string(), &picture);
        assert_eq!(slot.id, "b3-xa1n1");
        assert_eq!(slot.kind, SlotKind::Scene);
        assert_eq!(
            slot.purpose_zh,
            "兩位學生在教室裡看著一張地圖討論"
        );
        assert_eq!(
            slot.prompt_en,
            "兩位學生在教室裡看著一張地圖討論"
        );
        assert_eq!(
            slot.alt_en,
            "兩位學生在教室裡看著一張地圖討論"
        );
        assert_eq!(slot.caption, "第 1 題");
    }

    #[test]
    fn upload_slot_fields() {
        let picture = NewPicture::Upload {
            filename: "my.png".to_string(),
            data: Bytes::from_static(b"not-really-a-picture"),
            caption: "老師的圖".to_string(),
        };
        let slot = new_slot("b3-xa1n1".to_string(), &picture);
        assert_eq!(slot.id, "b3-xa1n1");
        assert_eq!(slot.kind, SlotKind::Scene);
        assert_eq!(slot.purpose_zh, "老師上傳的圖");
        assert_eq!(slot.prompt_en, "老師的圖");
        assert_eq!(slot.alt_en, "老師的圖");
        assert_eq!(slot.caption, "老師的圖");
    }

    #[test]
    fn upload_slot_without_a_caption() {
        let picture = NewPicture::Upload {
            filename: "my.jpg".to_string(),
            data: Bytes::from_static(b"not-really-a-picture"),
            caption: String::new(),
        };
        let slot = new_slot("b3-xa1n2".to_string(), &picture);
        assert_eq!(slot.purpose_zh, "老師上傳的圖");
        assert_eq!(slot.prompt_en, "");
        assert_eq!(slot.alt_en, "");
        assert_eq!(slot.caption, "");
    }
}
