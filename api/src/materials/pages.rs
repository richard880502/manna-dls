//! The pages of an uploaded PDF as pictures, `GET /api/materials/:id/pages/:page`.
//!
//! The 初稿檢核 page shows the teacher's original file beside the blocks it was cut into. The
//! browser's own PDF viewer is not used: it needs a response that is not sandboxed (a PDF served
//! `inline` runs in the browser's viewer, and the viewer does not run inside the sandboxing CSP
//! every file of this API is sent with), and phones do not show a PDF inside a page at all.
//! Instead one page at a time is rendered here by `pdftoppm` ([`render::render_pdf_page_at`]) and
//! sent as a JPEG like the 知識庫 previews. A page is rendered when it is asked for, not kept:
//! the browser keeps it (the file of a material never changes), so nothing needs cleaning up when
//! the material is deleted.

use super::ocr::render::{self, WorkDir};
use super::store::MaterialRow;
use super::thumbnail::normalize_jpeg;
use crate::error::{AppError, AppResult};
use crate::storage::StorageError;
use crate::AppState;

/// Width of a rendered page: readable on a phone, sharp enough on a laptop.
pub const WIDTH: u32 = 1000;
/// Pages shown at most; a draft is a few pages, a book is not what this is for.
pub const MAX_PAGES: i32 = 60;
pub const MIME: &str = "image/jpeg";
const JPEG_QUALITY: u8 = 82;

pub const MSG_NONE: &str = "這份教材沒有可以顯示的 PDF 頁面。";
const MSG_NO_PAGE: &str = "原檔沒有這一頁。";
const MSG_FILE_GONE: &str = "原檔已經不在儲存空間裡了。";
const MSG_NO_STORAGE: &str = "這個環境目前沒有連上檔案儲存空間，無法顯示原檔。";
const MSG_NO_PDFTOPPM: &str = "這個環境沒有安裝 PDF 轉圖工具（pdftoppm），無法顯示原檔。";
const MSG_UNREADABLE: &str = "這份 PDF 轉不成圖片（可能已加密或損壞）。";

/// An uploaded PDF whose file is stored.
pub fn has_pages(row: &MaterialRow) -> bool {
    row.ext.as_deref() == Some("pdf")
        && row.storage_key.is_some()
        && row.sha256.as_deref().is_some_and(|s| !s.is_empty())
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

/// Page `page` of the material's PDF as a JPEG.
pub async fn render_page(state: &AppState, row: &MaterialRow, page: i32) -> AppResult<Vec<u8>> {
    if !has_pages(row) {
        return Err(AppError::not_found(MSG_NONE));
    }
    if !page_in_range(row, page) {
        return Err(AppError::not_found(MSG_NO_PAGE));
    }
    let (Some(storage), Some(key)) = (state.storage.as_deref(), row.storage_key.as_deref()) else {
        return Err(AppError::Unavailable(MSG_NO_STORAGE.into()));
    };
    if !render::have_pdftoppm().await {
        return Err(AppError::Unavailable(MSG_NO_PDFTOPPM.into()));
    }
    // Rendering holds the file in memory and a poppler process: shared with the previews.
    let _slot = state
        .thumb_slots
        .acquire()
        .await
        .map_err(|e| anyhow::anyhow!("render slots closed: {e}"))?;
    let data = storage.read_all(key).await.map_err(|e| match e {
        StorageError::NotFound => AppError::not_found(MSG_FILE_GONE),
        StorageError::Other(e) => {
            tracing::error!(material_id = row.id, error = %e, "reading a material for its pages failed");
            AppError::Unavailable("原檔暫時讀不到，請稍後再試。".into())
        }
    })?;
    let dir = WorkDir::new().map_err(anyhow::Error::from)?;
    let file = dir.path().join("source.pdf");
    tokio::fs::write(&file, &data)
        .await
        .map_err(anyhow::Error::from)?;
    drop(data);
    let png = render::render_pdf_page_at(&file, dir.path(), page, WIDTH)
        .await
        .map_err(|e| {
            tracing::warn!(material_id = row.id, page, error = %e, "rendering a page failed");
            AppError::not_found(MSG_UNREADABLE)
        })?;
    tokio::task::spawn_blocking(move || {
        normalize_jpeg(&png, 2 * WIDTH, JPEG_QUALITY, MSG_UNREADABLE).map(|(bytes, _, _)| bytes)
    })
    .await
    .map_err(|e| anyhow::anyhow!("page task failed: {e}"))?
    .map_err(AppError::not_found)
}
