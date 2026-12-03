//! The pages of an uploaded PDF as pictures, `GET /api/materials/:id/pages/:page`.
//!
//! The 初稿檢核 page shows the teacher's original file beside the blocks it was cut into. The
//! browser's own PDF viewer is not used: it needs a response that is not sandboxed (a PDF served
//! `inline` runs in the browser's viewer, and the viewer does not run inside the sandboxing CSP
//! every file of this API is sent with), and phones do not show a PDF inside a page at all.
//! Instead one page at a time is rendered here by `pdftoppm` ([`render::render_pdf_page_within`]:
//! [`WIDTH`] px wide, never longer than [`MAX_SIDE`] on a side, whatever shape the page has) and
//! sent as a JPEG like the 知識庫 previews.
//!
//! Any teacher who can read a PDF can ask for its pages, so the work is bounded: renders take
//! their own [`MAX_CONCURRENT_RENDERS`] slots (`AppState::page_slots`, so a long PDF being paged
//! through never holds up the 知識庫 previews), the original is streamed to a temporary file
//! rather than held in memory, and a page is rendered once per file: it is kept in the file
//! storage under `pages/w1000/<SHA-256 of the original>/p<page>.jpg` and removed with the last
//! material that holds that file ([`forget`], called by the hard delete, like the preview).

use futures_util::{StreamExt, TryStreamExt};
use tokio::io::AsyncWriteExt;

use super::ocr::render::{self, WorkDir};
use super::store::MaterialRow;
use super::thumbnail::{held_elsewhere, is_sha256, normalize_jpeg};
use crate::error::{AppError, AppResult};
use crate::storage::StorageError;
use crate::AppState;

/// Width of a rendered page: readable on a phone, sharp enough on a laptop.
pub const WIDTH: u32 = 1000;
/// The longest side of a rendered page: a page taller than twice its width (or turned on its
/// side) is scaled down to this instead of drawn [`WIDTH`] px wide.
pub const MAX_SIDE: u32 = 2 * WIDTH;
/// Pages shown at most; a draft is a few pages, a book is not what this is for.
pub const MAX_PAGES: i32 = 60;
/// Pages rendered at once across the server: each runs a poppler process.
pub const MAX_CONCURRENT_RENDERS: usize = 2;
pub const MIME: &str = "image/jpeg";
const JPEG_QUALITY: u8 = 82;
/// Kept pages removed at once when the file goes.
const FORGET_AT_ONCE: usize = 8;

pub const MSG_NONE: &str = "這份教材沒有可以顯示的 PDF 頁面。";
pub const MSG_NO_PAGE: &str = "原檔沒有這一頁。";
const MSG_FILE_GONE: &str = "原檔已經不在儲存空間裡了。";
const MSG_FILE_UNAVAILABLE: &str = "原檔暫時讀不到，請稍後再試。";
const MSG_NO_STORAGE: &str = "這個環境目前沒有連上檔案儲存空間，無法顯示原檔。";
const MSG_NO_PDFTOPPM: &str = "這個環境沒有安裝 PDF 轉圖工具（pdftoppm），無法顯示原檔。";
const MSG_UNREADABLE: &str = "這份 PDF 轉不成圖片（可能已加密或損壞）。";
const MSG_FORGET_FAILED: &str =
    "原檔的頁面圖片沒有刪除成功（儲存空間暫時無法使用），所以這份教材還沒有刪除。請稍後再試一次。";

/// An uploaded PDF whose file is stored.
pub fn has_pages(row: &MaterialRow) -> bool {
    row.ext.as_deref() == Some("pdf")
        && row.storage_key.is_some()
        && row.sha256.as_deref().is_some_and(is_sha256)
}

/// Where page `page` of the file with this SHA-256 is kept.
pub fn cache_key(sha256: &str, page: i32) -> String {
    format!("pages/w{WIDTH}/{}/p{page}.jpg", sha256.to_ascii_lowercase())
}

/// The page's validator: the file's SHA-256 (it never changes), the page and the width.
pub fn etag(row: &MaterialRow, page: i32) -> String {
    format!(
        "\"{}-p{page}-w{WIDTH}\"",
        row.sha256
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase()
    )
}

/// Whether `page` (from 1) is one this server will render.
pub fn page_in_range(row: &MaterialRow, page: i32) -> bool {
    (1..=MAX_PAGES).contains(&page) && row.page_count.is_none_or(|count| page <= count)
}

/// The pages that can have been kept for `row`'s file.
fn kept_pages(row: &MaterialRow) -> std::ops::RangeInclusive<i32> {
    1..=row
        .page_count
        .map_or(MAX_PAGES, |count| count.min(MAX_PAGES))
}

/// Page `page` of the material's PDF as a JPEG: the kept one, or rendered now (and kept).
pub async fn render_page(state: &AppState, row: &MaterialRow, page: i32) -> AppResult<Vec<u8>> {
    if !has_pages(row) {
        return Err(AppError::not_found(MSG_NONE));
    }
    if !page_in_range(row, page) {
        return Err(AppError::not_found(MSG_NO_PAGE));
    }
    let (Some(storage), Some(original), Some(sha)) = (
        state.storage.as_deref(),
        row.storage_key.as_deref(),
        row.sha256.as_deref(),
    ) else {
        return Err(AppError::Unavailable(MSG_NO_STORAGE.into()));
    };
    let key = cache_key(sha, page);
    match storage.read_all(&key).await {
        Ok(bytes) => return Ok(bytes),
        Err(StorageError::NotFound) => {}
        Err(e) => {
            tracing::warn!(material_id = row.id, page, error = %e, "reading a kept page failed");
        }
    }
    if !render::have_pdftoppm().await {
        return Err(AppError::Unavailable(MSG_NO_PDFTOPPM.into()));
    }
    let _slot = state
        .page_slots
        .acquire()
        .await
        .map_err(|e| anyhow::anyhow!("page slots closed: {e}"))?;
    // Another request may have rendered it while this one waited for a slot.
    if let Ok(bytes) = storage.read_all(&key).await {
        return Ok(bytes);
    }
    let dir = WorkDir::new().map_err(anyhow::Error::from)?;
    let file = dir.path().join("source.pdf");
    let mut stream = storage.get(original, None).await.map_err(|e| match e {
        StorageError::NotFound => AppError::not_found(MSG_FILE_GONE),
        StorageError::Other(e) => {
            tracing::error!(material_id = row.id, error = %e, "reading a material for its pages failed");
            AppError::Unavailable(MSG_FILE_UNAVAILABLE.into())
        }
    })?;
    let mut out = tokio::fs::File::create(&file)
        .await
        .map_err(anyhow::Error::from)?;
    while let Some(chunk) = stream.try_next().await.map_err(|e| {
        tracing::error!(material_id = row.id, error = %e, "streaming a material for its pages failed");
        AppError::Unavailable(MSG_FILE_UNAVAILABLE.into())
    })? {
        out.write_all(&chunk).await.map_err(anyhow::Error::from)?;
    }
    out.flush().await.map_err(anyhow::Error::from)?;
    drop(out);
    let png = render::render_pdf_page_within(&file, dir.path(), page, WIDTH, MAX_SIDE)
        .await
        .map_err(|e| {
            tracing::warn!(material_id = row.id, page, error = %e, "rendering a page failed");
            AppError::not_found(MSG_UNREADABLE)
        })?;
    let bytes = tokio::task::spawn_blocking(move || {
        normalize_jpeg(&png, MAX_SIDE, JPEG_QUALITY, MSG_UNREADABLE).map(|(bytes, _, _)| bytes)
    })
    .await
    .map_err(|e| anyhow::anyhow!("page task failed: {e}"))?
    .map_err(AppError::not_found)?;
    if let Err(e) = storage.put(&key, MIME, bytes.clone().into()).await {
        // Sent anyway; the next request renders it again.
        tracing::warn!(material_id = row.id, page, error = %e, "keeping a page failed");
    }
    Ok(bytes)
}

/// Removes the kept pages of `row`'s file, unless another material holds the same file. The
/// hard delete calls it (after the preview's [`super::thumbnail::forget`]) before removing the
/// original; when it fails nothing is deleted. Every page that can have been kept is removed:
/// the store has no listing, and removing one that is not there is not an error.
pub async fn forget(state: &AppState, row: &MaterialRow) -> AppResult<()> {
    let (Some(sha), true) = (row.sha256.as_deref(), has_pages(row)) else {
        return Ok(());
    };
    let Some(storage) = state.storage.as_deref() else {
        return Ok(());
    };
    if held_elsewhere(state, row).await? {
        return Ok(());
    }
    let results: Vec<Result<(), StorageError>> = futures_util::stream::iter(kept_pages(row))
        .map(|page| {
            let key = cache_key(sha, page);
            async move { storage.delete(&key).await }
        })
        .buffer_unordered(FORGET_AT_ONCE)
        .collect()
        .await;
    match results.into_iter().find_map(Result::err) {
        None => Ok(()),
        Some(e) => {
            tracing::error!(material_id = row.id, error = %e, "deleting the kept pages failed");
            Err(AppError::Unavailable(MSG_FORGET_FAILED.into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_kept_by_the_files_hash() {
        let sha = "AB".repeat(32);
        assert_eq!(
            cache_key(&sha, 12),
            format!("pages/w1000/{}/p12.jpg", "ab".repeat(32))
        );
        assert!(crate::storage::valid_key(&cache_key(&sha, MAX_PAGES)));
    }
}
