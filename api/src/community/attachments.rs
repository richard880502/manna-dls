//! The free-text parts of a community post (docs/COMMUNITY.md「說明、連結、圖片」): the note,
//! up to five links and up to four pictures, for worksheet posts and 資源 posts alike.
//!
//! Pictures are re-encoded by the server (JPEG, upright, ≤ [`MAX_SIDE`] px, every metadata block
//! dropped: a phone photo carries its GPS position) and stored under `community/`. A post's
//! pictures are readable by its owner always and by the others only while the post is on the
//! wall ([`image_for`]).

use std::collections::HashMap;

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use crate::error::{AppError, AppResult};
use crate::AppState;

pub const MAX_BODY_CHARS: usize = 2000;
pub const MAX_TITLE_CHARS: usize = 80;
pub const MAX_LINKS: usize = 5;
pub const MAX_URL_CHARS: usize = 500;
pub const MAX_LABEL_CHARS: usize = 80;
pub const MAX_IMAGES: i64 = 4;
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
const MSG_NOTHING_LEFT: &str = "分享中的資源至少要留下說明文字、連結或圖片其中一項。";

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

pub async fn replace_links(
    conn: &mut PgConnection,
    post_id: i64,
    links: &[Link],
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM community_post_links WHERE post_id = $1")
        .bind(post_id)
        .execute(&mut *conn)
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
        .execute(&mut *conn)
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

/// The pictures of these posts, in order.
pub async fn images_of<'e, E: sqlx::PgExecutor<'e>>(
    db: E,
    post_ids: &[i64],
) -> sqlx::Result<HashMap<i64, Vec<ImageRef>>> {
    let rows: Vec<(i64, i64, i32, i32)> = sqlx::query_as(
        "SELECT post_id, id, width, height FROM community_post_images
          WHERE post_id = ANY($1) ORDER BY post_id, position, id",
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

/// The stored objects of these posts' pictures (read before the posts are deleted).
pub async fn keys_of(conn: &mut PgConnection, post_id: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT storage_key FROM community_post_images WHERE post_id = $1")
        .bind(post_id)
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

/// Adds one picture to the owner's post. `data` is within [`MAX_IMAGE_BYTES`] already.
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
        Ok(image) => Ok(image),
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
) -> AppResult<ImageRef> {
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
    let (count, next): (i64, i32) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(MAX(position) + 1, 0)
           FROM community_post_images WHERE post_id = $1",
    )
    .bind(post_id)
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_IMAGES {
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
    sqlx::query("UPDATE community_posts SET updated_at = now() WHERE id = $1")
        .bind(post_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(image)
}

/// 移除 a picture (owner only). A shared 資源 must keep something to show: the last picture of
/// one that has no words and no link cannot go.
pub async fn delete_image(state: &AppState, teacher_id: i64, image_id: i64) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    let row: Option<(i64, String, String, bool, bool)> = sqlx::query_as(
        "SELECT p.id, i.storage_key, p.kind, p.shared_at IS NOT NULL,
                (p.body <> '' OR EXISTS (SELECT 1 FROM community_post_links l WHERE l.post_id = p.id))
           FROM community_post_images i
           JOIN community_posts p ON p.id = i.post_id
          WHERE i.id = $1 AND p.teacher_id = $2
          FOR UPDATE OF p",
    )
    .bind(image_id)
    .bind(teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((post_id, key, kind, shared, has_words)) = row else {
        return Err(AppError::not_found(MSG_IMAGE_NOT_FOUND));
    };
    if kind == "resource" && shared && !has_words {
        let others: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM community_post_images WHERE post_id = $1 AND id <> $2",
        )
        .bind(post_id)
        .bind(image_id)
        .fetch_one(&mut *tx)
        .await?;
        if others == 0 {
            return Err(AppError::Conflict(MSG_NOTHING_LEFT.into()));
        }
    }
    sqlx::query("DELETE FROM community_post_images WHERE id = $1")
        .bind(image_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE community_posts SET updated_at = now() WHERE id = $1")
        .bind(post_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    forget_objects(state, &[key]).await;
    Ok(())
}

/// The storage key and SHA-256 of a picture `viewer` may read: the owner's own, or one of a post
/// that is on the wall (not withdrawn, not hidden by the PI, and for a worksheet post the
/// worksheet is not deleted). Anybody else gets a 404, whatever the reason.
pub async fn image_for(
    state: &AppState,
    viewer: i64,
    image_id: i64,
) -> AppResult<(String, String)> {
    sqlx::query_as(
        "SELECT i.storage_key, i.sha256
           FROM community_post_images i
           JOIN community_posts p ON p.id = i.post_id
           LEFT JOIN worksheets w ON w.id = p.worksheet_id
          WHERE i.id = $1
            AND (p.teacher_id = $2
                 OR (p.shared_at IS NOT NULL AND p.hidden_at IS NULL
                     AND (p.kind = 'resource' OR w.deleted_at IS NULL)))",
    )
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
            "https:///nohost",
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
