//! 大頭貼: one of the platform's own pictures (a preset id the web app draws) or a picture the
//! teacher uploads. At most one is in use: a preset replaces an upload and an upload clears the
//! preset. An upload is decoded and written again as a square JPEG ([`SIDE`] px), so no EXIF, GPS
//! or other metadata survives, the same as community pictures. Google's picture is never stored.
//!
//! Others see it on her card and next to her 公開名稱 (`community::OWNER_AVATAR`), never on an
//! anonymous post; the PI hiding her card's personal part hides it too.

use bytes::Bytes;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use serde::Serialize;
use serde_json::json;

use crate::audit::log_usage;
use crate::community::attachments::{MAX_IMAGE_BYTES, MSG_IMAGE_TOO_BIG, MSG_IMAGE_TYPE};
use crate::error::{AppError, AppResult};
use crate::AppState;

/// The platform's pictures. Their drawings live in `web/src/components/avatar/presets.tsx`; this
/// list and that one must name the same ids.
pub const PRESETS: [&str; 12] = [
    "leaf", "sun", "moon", "star", "cloud", "wave", "mountain", "book", "pencil", "apple",
    "flower", "bird",
];
/// An uploaded picture is stored as a square of this many pixels.
pub const SIDE: u32 = 256;
const JPEG_QUALITY: u8 = 85;
const MIME: &str = "image/jpeg";
const MSG_UNREADABLE: &str = "這張圖片讀不出來，請換一張 PNG、JPEG 或 WebP。";
const MSG_NO_AVATAR: &str = "沒有上傳的大頭貼。";

/// What a 大頭貼 is, as responses carry it: `{"preset": "leaf"}` or `{"image": "<version>"}` (the
/// version is a prefix of the picture's SHA-256, so a new picture is a new URL for the cache).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Avatar {
    Preset(String),
    Image(String),
}

impl Avatar {
    /// From the `image:{version}` / `preset:{id}` column the community queries select.
    pub fn from_column(raw: Option<&str>) -> Option<Self> {
        let raw = raw?;
        if let Some(version) = raw.strip_prefix("image:") {
            Some(Self::Image(version.to_string()))
        } else {
            raw.strip_prefix("preset:")
                .map(|id| Self::Preset(id.to_string()))
        }
    }

    /// From a teacher's own columns: an upload wins (the two never coexist after a change).
    pub fn of(preset: Option<String>, image: Option<String>) -> Option<Self> {
        image.map(Self::Image).or(preset.map(Self::Preset))
    }
}

#[derive(Debug, Serialize)]
pub struct Changed {
    pub avatar: Option<Avatar>,
}

async fn current(state: &AppState, teacher_id: i64) -> AppResult<Option<Avatar>> {
    let (preset, image): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT t.avatar_preset,
                (SELECT left(a.sha256, 16) FROM teacher_avatars a WHERE a.teacher_id = t.id)
           FROM teachers t WHERE t.id = $1",
    )
    .bind(teacher_id)
    .fetch_one(&state.db)
    .await?;
    Ok(Avatar::of(preset, image))
}

/// `PUT /api/me/avatar { preset }`: a preset (its upload, if any, is removed), or `null` for none
/// at all. Logged as `avatar_changed` (`kind`: `preset` or `none`), never with the picture.
pub async fn set_preset(
    state: &AppState,
    teacher_id: i64,
    preset: Option<&str>,
) -> AppResult<Changed> {
    if let Some(id) = preset {
        if !PRESETS.contains(&id) {
            return Err(AppError::bad_request("沒有這個圖案，請從清單裡選一個。"));
        }
    }
    let mut tx = state.db.begin().await?;
    let removed: Option<String> = sqlx::query_scalar(
        "DELETE FROM teacher_avatars WHERE teacher_id = $1 RETURNING storage_key",
    )
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    sqlx::query("UPDATE teachers SET avatar_preset = $2 WHERE id = $1")
        .bind(teacher_id)
        .bind(preset)
        .execute(&mut *tx)
        .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "avatar_changed",
        json!({"kind": if preset.is_some() { "preset" } else { "none" }, "preset": preset}),
    )
    .await?;
    tx.commit().await?;
    if let Some(key) = removed {
        crate::community::attachments::forget_objects(state, &[key]).await;
    }
    Ok(Changed {
        avatar: current(state, teacher_id).await?,
    })
}

/// Which uploads are accepted, checked before the body is read (as for community pictures).
pub fn accept_upload(filename: &str) -> AppResult<(u64, String)> {
    match crate::materials::file_type_for_name(filename).map(|t| t.ext) {
        Some("png" | "jpg" | "webp") => Ok((MAX_IMAGE_BYTES, MSG_IMAGE_TOO_BIG.to_string())),
        _ => Err(AppError::bad_request(MSG_IMAGE_TYPE)),
    }
}

/// The middle square of the picture, [`SIDE`] px, as JPEG. Decoding and encoding again is what
/// drops every metadata block; the orientation is applied first so a phone photo stands up.
pub fn square_jpeg(data: &[u8]) -> Result<Vec<u8>, String> {
    let (upright, _, _) =
        crate::materials::thumbnail::normalize_jpeg(data, 2048, 92, MSG_UNREADABLE)?;
    let image = image::load_from_memory(&upright).map_err(|_| MSG_UNREADABLE.to_string())?;
    let side = image.width().min(image.height());
    if side == 0 {
        return Err(MSG_UNREADABLE.to_string());
    }
    let x = (image.width() - side) / 2;
    let y = (image.height() - side) / 2;
    let square = image
        .crop_imm(x, y, side, side)
        .resize_exact(SIDE, SIDE, FilterType::Triangle);
    let mut out = std::io::Cursor::new(Vec::new());
    square
        .to_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY))
        .map_err(|_| MSG_UNREADABLE.to_string())?;
    Ok(out.into_inner())
}

/// `POST /api/me/avatar` (multipart `file`): her own picture, replacing any upload and clearing
/// the preset. Logged as `avatar_changed` (`kind: "image"`, the size only).
pub async fn upload(
    state: &AppState,
    teacher_id: i64,
    filename: &str,
    data: Bytes,
) -> AppResult<Changed> {
    let storage = state.storage()?;
    let file_type = crate::materials::file_type_for_name(filename)
        .filter(|t| matches!(t.ext, "png" | "jpg" | "webp"))
        .ok_or_else(|| AppError::bad_request(MSG_IMAGE_TYPE))?;
    if data.len() as u64 > MAX_IMAGE_BYTES {
        return Err(AppError::bad_request(MSG_IMAGE_TOO_BIG));
    }
    if !crate::materials::content_matches(file_type, &data) {
        return Err(AppError::bad_request(MSG_UNREADABLE));
    }
    let bytes = tokio::task::spawn_blocking(move || square_jpeg(&data))
        .await
        .map_err(|e| AppError::Internal(anyhow::anyhow!("avatar task failed: {e}")))?
        .map_err(AppError::bad_request)?;
    let token = crate::auth::new_token();
    let key = format!("avatars/t{teacher_id}/{}.jpg", &token[..24]);
    storage
        .put(&key, MIME, Bytes::from(bytes.clone()))
        .await
        .map_err(|e| {
            tracing::error!(teacher_id, error = %e, "storing an avatar failed");
            crate::storage::write_failed()
        })?;
    let saved = save_upload(state, teacher_id, &key, &bytes).await;
    match saved {
        Ok(old) => {
            if let Some(old) = old {
                crate::community::attachments::forget_objects(state, &[old]).await;
            }
            Ok(Changed {
                avatar: current(state, teacher_id).await?,
            })
        }
        Err(e) => {
            crate::community::attachments::forget_objects(state, &[key]).await;
            Err(e)
        }
    }
}

/// The new row in one transaction with the cleared preset; the old picture's key to forget.
async fn save_upload(
    state: &AppState,
    teacher_id: i64,
    key: &str,
    bytes: &[u8],
) -> AppResult<Option<String>> {
    let mut tx = state.db.begin().await?;
    let old: Option<String> = sqlx::query_scalar(
        "SELECT storage_key FROM teacher_avatars WHERE teacher_id = $1 FOR UPDATE",
    )
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO teacher_avatars (teacher_id, storage_key, content_type, bytes, sha256)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (teacher_id) DO UPDATE
            SET storage_key = EXCLUDED.storage_key, bytes = EXCLUDED.bytes,
                sha256 = EXCLUDED.sha256, created_at = now()",
    )
    .bind(teacher_id)
    .bind(key)
    .bind(MIME)
    .bind(bytes.len() as i32)
    .bind(crate::auth::sha256_hex(bytes))
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE teachers SET avatar_preset = NULL WHERE id = $1")
        .bind(teacher_id)
        .execute(&mut *tx)
        .await?;
    // An uploaded picture is something the PI may need to look at and hide: her card and its
    // personal-part row exist from now on, so the PI's list of cards shows it.
    crate::community::cards::ensure(&mut tx, teacher_id).await?;
    sqlx::query("INSERT INTO community_profiles (teacher_id) VALUES ($1) ON CONFLICT DO NOTHING")
        .bind(teacher_id)
        .execute(&mut *tx)
        .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "avatar_changed",
        json!({"kind": "image", "bytes": bytes.len()}),
    )
    .await?;
    tx.commit().await?;
    Ok(old)
}

/// `GET /api/me/avatar`: her own uploaded picture (whatever the PI did to her card).
pub async fn own_image(state: &AppState, teacher_id: i64) -> AppResult<(String, String)> {
    sqlx::query_as("SELECT storage_key, sha256 FROM teacher_avatars WHERE teacher_id = $1")
        .bind(teacher_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_NO_AVATAR))
}

/// `GET /api/community/teachers/{key}/avatar`: the uploaded picture of a card, while its owner has
/// a 公開名稱 (so the card exists for others) and the PI has not hidden its personal part. The PI
/// (`moderator`) sees it even when hidden; anybody else gets a 404 whatever the reason.
pub async fn card_image(
    state: &AppState,
    card_key: &str,
    moderator: bool,
) -> AppResult<(String, String)> {
    sqlx::query_as(
        "SELECT a.storage_key, a.sha256
           FROM community_cards c
           JOIN teachers t ON t.id = c.teacher_id
           JOIN teacher_avatars a ON a.teacher_id = c.teacher_id
          WHERE c.key = $1 AND COALESCE(btrim(t.public_name), '') <> ''
            AND ($2 OR NOT EXISTS (SELECT 1 FROM community_profiles p
                                    WHERE p.teacher_id = c.teacher_id AND p.hidden_at IS NOT NULL))",
    )
    .bind(card_key)
    .bind(moderator)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NO_AVATAR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_column_form_reads_back() {
        assert_eq!(Avatar::from_column(None), None);
        assert_eq!(
            Avatar::from_column(Some("image:abc")),
            Some(Avatar::Image("abc".into()))
        );
        assert_eq!(
            Avatar::from_column(Some("preset:leaf")),
            Some(Avatar::Preset("leaf".into()))
        );
        assert_eq!(Avatar::from_column(Some("other")), None);
        assert_eq!(
            Avatar::of(Some("leaf".into()), Some("v".into())),
            Some(Avatar::Image("v".into()))
        );
        assert_eq!(
            serde_json::to_value(Avatar::Preset("sun".into())).unwrap(),
            json!({"preset": "sun"})
        );
    }

    #[test]
    fn an_upload_becomes_a_small_square_jpeg() {
        let wide = image::RgbImage::from_pixel(400, 200, image::Rgb([10, 120, 200]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(wide)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let out = square_jpeg(png.get_ref()).unwrap();
        let back = image::load_from_memory(&out).unwrap();
        assert_eq!((back.width(), back.height()), (SIDE, SIDE));
        assert!(square_jpeg(b"not a picture").is_err());
    }

    #[test]
    fn presets_are_simple_ids() {
        for id in PRESETS {
            assert!(
                id.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{id}"
            );
        }
    }
}
