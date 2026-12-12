//! The free-text parts of a community post (docs/COMMUNITY.md「說明、連結、圖片」): the note,
//! up to five links and up to four pictures, for worksheet posts and 資源 posts alike.
//!
//! Pictures are re-encoded by the server (JPEG, upright, ≤ [`MAX_SIDE`] px, every metadata block
//! dropped: a phone photo carries its GPS position) and stored under `community/`. A picture is
//! uploaded unpublished while the owner's dialog is open and only the 分享／儲存 that lists it
//! publishes it ([`keep_images`]), so 取消 leaves the wall as it was. Its owner can always read
//! it; the others only a published one of a post on the wall ([`image_for`]).

use std::collections::HashMap;

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Postgres, Transaction};

use super::post_on_wall;
use crate::error::{AppError, AppResult};
use crate::AppState;

pub const MAX_BODY_CHARS: usize = 2000;
pub const MAX_TITLE_CHARS: usize = 80;
pub const MAX_LINKS: usize = 5;
pub const MAX_URL_CHARS: usize = 500;
pub const MAX_LABEL_CHARS: usize = 80;
pub const MAX_IMAGES: i64 = 4;
/// Unpublished uploads one post may hold: a dialog has at most [`MAX_IMAGES`]; the rest is room
/// for uploads a closed dialog could not discard, until they are swept.
const MAX_PENDING: i64 = 2 * MAX_IMAGES;
/// Unpublished uploads older than this belong to a dialog that was closed without saving.
const PENDING_TTL: &str = "1 day";
/// Largest upload (before re-encoding).
pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
/// Longest side of a stored picture.
const MAX_SIDE: u32 = 1568;
const JPEG_QUALITY: u8 = 85;
const MIME: &str = "image/jpeg";

pub const MSG_IMAGE_TYPE: &str = "只能附 PNG、JPEG 或 WebP 圖片。";
pub const MSG_IMAGE_TOO_BIG: &str = "圖片最大 5 MB，這張超過了。";
const MSG_IMAGE_UNREADABLE: &str = "這張圖讀不出來（可能已損壞），請換一張。";
const MSG_IMAGE_COUNT: &str = "每則分享最多附 4 張圖片。";
pub const MSG_IMAGE_NOT_FOUND: &str = "找不到這張圖。";
const MSG_IMAGE_GONE: &str = "有一張圖片已經不在了，請把它移除後再加一次。";
const MSG_IMAGE_PUBLISHED: &str = "已分享的圖片請在編輯視窗移除，按「分享」或「儲存」後才會拿掉。";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Video,
    Article,
    #[default]
    Other,
}

impl LinkKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Article => "article",
            Self::Other => "other",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "video" => Self::Video,
            "article" => Self::Article,
            _ => Self::Other,
        }
    }
}

/// A link as a request sends it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkInput {
    pub url: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub kind: LinkKind,
}

/// A link as the API shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub url: String,
    pub label: String,
    pub kind: LinkKind,
}

/// A picture as the API shows it; it is read at `GET /api/community/post-images/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct ImageRef {
    pub id: i64,
    pub width: i32,
    pub height: i32,
}

/// A note or body: `\r\n` becomes `\n`, trimmed, at most `max` characters.
pub fn clean_text(what: &str, raw: &str, max: usize) -> AppResult<String> {
    let text = raw.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim().to_string();
    if text.chars().count() > max {
        return Err(AppError::bad_request(format!(
            "{what}最多 {max} 個字，目前 {} 個字。",
            text.chars().count()
        )));
    }
    Ok(text)
}

/// A resource title: 1–80 characters.
pub fn clean_title(raw: &str) -> AppResult<String> {
    let title = raw.trim().to_string();
    let n = title.chars().count();
    if n == 0 || n > MAX_TITLE_CHARS {
        return Err(AppError::bad_request(format!(
            "標題需為 1 到 {MAX_TITLE_CHARS} 個字。"
        )));
    }
    Ok(title)
}

/// Checks a request's whole link list (a request's list replaces the stored one).
pub fn check_links(inputs: &[LinkInput]) -> AppResult<Vec<Link>> {
    if inputs.len() > MAX_LINKS {
        return Err(AppError::bad_request(format!("連結最多 {MAX_LINKS} 個。")));
    }
    inputs
        .iter()
        .map(|input| {
            let url = input.url.trim();
            if url.is_empty() || url.chars().count() > MAX_URL_CHARS {
                return Err(AppError::bad_request(format!(
                    "連結的網址需為 1 到 {MAX_URL_CHARS} 個字元。"
                )));
            }
            // Only plain web links, never `javascript:` or an address with a password in it.
            let parsed = reqwest::Url::parse(url)
                .ok()
                .filter(|u| matches!(u.scheme(), "http" | "https"))
                .filter(|u| u.host_str().is_some_and(|h| !h.is_empty()))
                .filter(|u| u.username().is_empty() && u.password().is_none());
            if parsed.is_none() {
                return Err(AppError::bad_request(
                    "連結的網址要以 http:// 或 https:// 開頭，而且不能含帳號密碼。",
                ));
            }
            let label = input.label.trim();
            if label.chars().count() > MAX_LABEL_CHARS {
                return Err(AppError::bad_request(format!(
                    "連結的名稱最多 {MAX_LABEL_CHARS} 個字。"
                )));
            }
            Ok(Link {
                url: url.to_string(),
                label: label.to_string(),
                kind: input.kind,
            })
        })
        .collect()
}

/// Replaces a post's links: a delete and then the inserts, so it only ever runs inside the
/// caller's transaction.
pub async fn replace_links(
    tx: &mut Transaction<'_, Postgres>,
    post_id: i64,
    links: &[Link],
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM community_post_links WHERE post_id = $1")
        .bind(post_id)
        .execute(&mut **tx)
        .await?;
    for (position, link) in links.iter().enumerate() {
        sqlx::query(
            "INSERT INTO community_post_links (post_id, position, url, label, kind)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(post_id)
        .bind(position as i32)
        .bind(&link.url)
        .bind(&link.label)
        .bind(link.kind.as_str())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// The links of these posts, in order.
pub async fn links_of<'e, E: sqlx::PgExecutor<'e>>(
    db: E,
    post_ids: &[i64],
) -> sqlx::Result<HashMap<i64, Vec<Link>>> {
    let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT post_id, url, label, kind FROM community_post_links
          WHERE post_id = ANY($1) ORDER BY post_id, position, id",
    )
    .bind(post_ids)
    .fetch_all(db)
    .await?;
    let mut out: HashMap<i64, Vec<Link>> = HashMap::new();
    for (post, url, label, kind) in rows {
        out.entry(post).or_default().push(Link {
            url,
            label,
            kind: LinkKind::parse(&kind),
        });
    }
    Ok(out)
}

/// The published pictures of these posts, in order. Every list, the owner's included, shows only
/// these: an upload of a dialog that was never saved is nobody's to see, and a dialog opened
/// again must not offer to publish it.
pub async fn images_of<'e, E: sqlx::PgExecutor<'e>>(
    db: E,
    post_ids: &[i64],
) -> sqlx::Result<HashMap<i64, Vec<ImageRef>>> {
    let rows: Vec<(i64, i64, i32, i32)> = sqlx::query_as(
        "SELECT post_id, id, width, height FROM community_post_images
          WHERE post_id = ANY($1) AND published ORDER BY post_id, position, id",
    )
    .bind(post_ids)
    .fetch_all(db)
    .await?;
    let mut out: HashMap<i64, Vec<ImageRef>> = HashMap::new();
    for (post, id, width, height) in rows {
        out.entry(post)
            .or_default()
            .push(ImageRef { id, width, height });
    }
    Ok(out)
}

/// Deletes stored objects, best effort: a failure is logged and never undoes what was done.
pub async fn forget_objects(state: &AppState, keys: &[String]) {
    let Some(storage) = state.storage.as_deref() else {
        return;
    };
    for key in keys {
        if let Err(e) = storage.delete(key).await {
            tracing::warn!(key, error = %e, "removing a community picture failed");
        }
    }
}

/// The stored objects of a post's pictures, published or not (read before the post is deleted).
pub async fn keys_of(conn: &mut PgConnection, post_id: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT storage_key FROM community_post_images WHERE post_id = $1")
        .bind(post_id)
        .fetch_all(&mut *conn)
        .await
}

/// How many published pictures a post has.
pub async fn published_count(conn: &mut PgConnection, post_id: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM community_post_images WHERE post_id = $1 AND published",
    )
    .bind(post_id)
    .fetch_one(&mut *conn)
    .await
}

/// The owner's 分享／儲存 of a post's pictures: `ids` (in order) become its published pictures and
/// every other picture of the post, published or not, is deleted, in the caller's transaction.
/// Returns the number published and the stored objects to remove once the transaction commits.
pub async fn keep_images(
    conn: &mut PgConnection,
    post_id: i64,
    ids: &[i64],
) -> AppResult<(i64, Vec<String>)> {
    if ids.len() as i64 > MAX_IMAGES {
        return Err(AppError::bad_request(MSG_IMAGE_COUNT));
    }
    let mut distinct = ids.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() != ids.len() {
        return Err(AppError::bad_request("同一張圖片不能放兩次。"));
    }
    // The post row serialises this with an upload to the same post (`insert_image`).
    sqlx::query("SELECT id FROM community_posts WHERE id = $1 FOR UPDATE")
        .bind(post_id)
        .execute(&mut *conn)
        .await?;
    // Every id must be a picture of this post: another post's (or a swept one) is refused.
    let found: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM community_post_images WHERE post_id = $1 AND id = ANY($2)",
    )
    .bind(post_id)
    .bind(ids)
    .fetch_one(&mut *conn)
    .await?;
    if found != ids.len() as i64 {
        return Err(AppError::bad_request(MSG_IMAGE_GONE));
    }
    sqlx::query(
        "UPDATE community_post_images i SET published = TRUE, position = k.ord - 1
           FROM UNNEST($2::BIGINT[]) WITH ORDINALITY AS k(id, ord)
          WHERE i.id = k.id AND i.post_id = $1",
    )
    .bind(post_id)
    .bind(ids)
    .execute(&mut *conn)
    .await?;
    let removed: Vec<String> = sqlx::query_scalar(
        "DELETE FROM community_post_images WHERE post_id = $1 AND id <> ALL($2)
         RETURNING storage_key",
    )
    .bind(post_id)
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    Ok((ids.len() as i64, removed))
}

/// Deletes the owner's unpublished uploads older than [`PENDING_TTL`] (a dialog closed without
/// saving whose 取消 could not discard them) and returns their stored objects, to be removed once
/// the transaction commits. Cheap enough to run on every upload and save: no job needed.
pub async fn sweep_pending(conn: &mut PgConnection, teacher_id: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(&format!(
        "DELETE FROM community_post_images i USING community_posts p
          WHERE p.id = i.post_id AND p.teacher_id = $1 AND NOT i.published
            AND i.created_at < now() - INTERVAL '{PENDING_TTL}'
         RETURNING i.storage_key"
    ))
    .bind(teacher_id)
    .fetch_all(&mut *conn)
    .await
}

/// What an uploaded file may be, checked before the body is read: the size limit and the
/// message for a file that is too big.
pub fn accept_upload(filename: &str) -> AppResult<(u64, String)> {
    match crate::materials::file_type_for_name(filename).map(|t| t.ext) {
        Some("png" | "jpg" | "webp") => Ok((MAX_IMAGE_BYTES, MSG_IMAGE_TOO_BIG.to_string())),
        _ => Err(AppError::bad_request(MSG_IMAGE_TYPE)),
    }
}

/// Adds one picture to the owner's post, unpublished: nobody else sees it until the owner's
/// 分享／儲存 lists it ([`keep_images`]). `data` is within [`MAX_IMAGE_BYTES`] already.
pub async fn add_image(
    state: &AppState,
    teacher_id: i64,
    post_id: i64,
    filename: &str,
    data: Bytes,
) -> AppResult<ImageRef> {
    let storage = state.storage()?;
    let file_type = crate::materials::file_type_for_name(filename)
        .filter(|t| matches!(t.ext, "png" | "jpg" | "webp"))
        .ok_or_else(|| AppError::bad_request(MSG_IMAGE_TYPE))?;
    if data.len() as u64 > MAX_IMAGE_BYTES {
        return Err(AppError::bad_request(MSG_IMAGE_TOO_BIG));
    }
    if !crate::materials::content_matches(file_type, &data) {
        return Err(AppError::bad_request(MSG_IMAGE_UNREADABLE));
    }
    // Decoding and writing JPEG again is what drops EXIF, GPS and every other metadata block.
    let (bytes, width, height) = tokio::task::spawn_blocking(move || {
        crate::materials::thumbnail::normalize_jpeg(
            &data,
            MAX_SIDE,
            JPEG_QUALITY,
            MSG_IMAGE_UNREADABLE,
        )
    })
    .await
    .map_err(|e| AppError::Internal(anyhow::anyhow!("image task failed: {e}")))?
    .map_err(AppError::bad_request)?;
    let token = crate::auth::new_token();
    let key = format!("community/p{post_id}/{}.jpg", &token[..24]);
    storage
        .put(&key, MIME, Bytes::from(bytes.clone()))
        .await
        .map_err(|e| {
            tracing::error!(post_id, error = %e, "storing a community picture failed");
            crate::storage::write_failed()
        })?;
    let inserted = insert_image(
        state,
        teacher_id,
        post_id,
        &key,
        &bytes,
        width as i32,
        height as i32,
    )
    .await;
    match inserted {
        Ok((image, swept)) => {
            forget_objects(state, &swept).await;
            Ok(image)
        }
        Err(e) => {
            forget_objects(state, &[key]).await;
            Err(e)
        }
    }
}

async fn insert_image(
    state: &AppState,
    teacher_id: i64,
    post_id: i64,
    key: &str,
    bytes: &[u8],
    width: i32,
    height: i32,
) -> AppResult<(ImageRef, Vec<String>)> {
    let mut tx = state.db.begin().await?;
    // The post row serialises two uploads, so the limit cannot be passed by a race.
    let owned: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM community_posts WHERE id = $1 AND teacher_id = $2 FOR UPDATE",
    )
    .bind(post_id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    if owned.is_none() {
        return Err(AppError::not_found("找不到這則分享。"));
    }
    let swept = sweep_pending(&mut tx, teacher_id).await?;
    // The four-picture limit is the published set's, checked when it is saved; an upload is only
    // held to the room of one dialog (plus slack for uploads a closed dialog left behind).
    let (pending, next): (i64, i32) = sqlx::query_as(
        "SELECT COUNT(*) FILTER (WHERE NOT published), COALESCE(MAX(position) + 1, 0)
           FROM community_post_images WHERE post_id = $1",
    )
    .bind(post_id)
    .fetch_one(&mut *tx)
    .await?;
    if pending >= MAX_PENDING {
        return Err(AppError::Conflict(MSG_IMAGE_COUNT.into()));
    }
    let image: ImageRef = sqlx::query_as(
        "INSERT INTO community_post_images
           (post_id, position, storage_key, content_type, bytes, width, height, sha256)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id, width, height",
    )
    .bind(post_id)
    .bind(next)
    .bind(key)
    .bind(MIME)
    .bind(bytes.len() as i32)
    .bind(width)
    .bind(height)
    .bind(crate::auth::sha256_hex(bytes))
    .fetch_one(&mut *tx)
    .await?;
    // `updated_at` stays: nothing anybody sees has changed until the owner saves.
    tx.commit().await?;
    Ok((image, swept))
}

/// Discards an unpublished upload (owner only): a picture removed from an open dialog, or every
/// new one when the dialog is cancelled. A published picture is only removed by the 分享／儲存
/// that leaves it out ([`keep_images`]), so that 取消 brings it back: 409.
pub async fn delete_image(state: &AppState, teacher_id: i64, image_id: i64) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    let row: Option<(String, bool)> = sqlx::query_as(
        "SELECT i.storage_key, i.published
           FROM community_post_images i
           JOIN community_posts p ON p.id = i.post_id
          WHERE i.id = $1 AND p.teacher_id = $2
          FOR UPDATE OF i",
    )
    .bind(image_id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((key, published)) = row else {
        return Err(AppError::not_found(MSG_IMAGE_NOT_FOUND));
    };
    if published {
        return Err(AppError::Conflict(MSG_IMAGE_PUBLISHED.into()));
    }
    sqlx::query("DELETE FROM community_post_images WHERE id = $1")
        .bind(image_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    forget_objects(state, &[key]).await;
    Ok(())
}

/// The storage key and SHA-256 of a picture `viewer` may read: the owner's own (published or not,
/// for the dialog's thumbnails), or a published one of a post that is on the wall (not withdrawn,
/// not hidden by the PI, and for a worksheet post the worksheet is not deleted). Anybody else gets
/// a 404, whatever the reason.
pub async fn image_for(
    state: &AppState,
    viewer: i64,
    image_id: i64,
) -> AppResult<(String, String)> {
    let on_wall = post_on_wall("p");
    sqlx::query_as(&format!(
        "SELECT i.storage_key, i.sha256
           FROM community_post_images i
           JOIN community_posts p ON p.id = i.post_id
           LEFT JOIN worksheets w ON w.id = p.worksheet_id
          WHERE i.id = $1
            AND (p.teacher_id = $2
                 OR (i.published AND {on_wall}
                     AND (p.kind = 'resource' OR w.deleted_at IS NULL)))"
    ))
    .bind(image_id)
    .bind(viewer)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_IMAGE_NOT_FOUND))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(url: &str) -> LinkInput {
        LinkInput {
            url: url.into(),
            label: String::new(),
            kind: LinkKind::Other,
        }
    }

    #[test]
    fn only_plain_web_links_pass() {
        assert!(check_links(&[input("https://example.org/a?b=1")]).is_ok());
        assert!(check_links(&[input(" http://example.org ")]).is_ok());
        for bad in [
            "",
            "example.org",
            "javascript:alert(1)",
            "ftp://example.org/x",
            "https://user:pw@example.org/",
            "https://user@example.org/",
            "https://",
            "data:text/html,hi",
        ] {
            assert!(check_links(&[input(bad)]).is_err(), "{bad}");
        }
        let long = format!("https://example.org/{}", "a".repeat(MAX_URL_CHARS));
        assert!(check_links(&[input(&long)]).is_err());
        assert!(check_links(&vec![input("https://example.org"); MAX_LINKS + 1]).is_err());
    }

    #[test]
    fn text_is_normalised_and_limited() {
        assert_eq!(clean_text("說明", " a\r\nb\rc \n", 10).unwrap(), "a\nb\nc");
        assert!(clean_text("說明", &"字".repeat(MAX_BODY_CHARS), MAX_BODY_CHARS).is_ok());
        assert!(clean_text("說明", &"字".repeat(MAX_BODY_CHARS + 1), MAX_BODY_CHARS).is_err());
        assert!(clean_title("  ").is_err());
        assert!(clean_title(&"字".repeat(81)).is_err());
        assert_eq!(clean_title(" 影片 ").unwrap(), "影片");
    }
}
