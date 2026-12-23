//! What the pictures of a PDF show, in words, so that the semantic index finds a material by its
//! pictures (docs/SEARCH.md「圖片內容」).
//!
//! Every page of a PDF the index covers is sent once, as an image, to the picture model
//! ([`Ask::Pictures`]); the answers are kept in `materials.pictures` and become passages of the
//! index at its next run. In the background, one page at a time and the newest material first,
//! so that teachers' own requests are not held up. Neither page nor answer is logged.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::ocr::{
    client::{Ask, OcrError, PageImage, NO_PICTURES},
    job, pages_to_read,
    render::{self, WorkDir},
};
use crate::{error::AppResult, material_embeddings, AppState};

/// Interval between runs.
const EVERY: Duration = Duration::from_secs(600);
/// A run stops after this many pages failing one after the other: the provider is down.
const MAX_CONSECUTIVE_FAILURES: usize = 3;
/// Width of the page image.
const WIDTH_PX: u32 = 1000;

/// A page with pictures (`materials.pictures`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePictures {
    pub page: i32,
    pub text: String,
}

/// Starts the background loop, unless OCR, embeddings or the file storage are off.
pub fn spawn_schedule(state: AppState) {
    if !state.ocr.enabled() || !state.embedder.enabled() || state.storage.is_none() {
        return;
    }
    tokio::spawn(async move {
        loop {
            if let Err(e) = describe_new(&state).await {
                tracing::warn!(error = %e, "describing pictures failed");
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

/// Describes waiting materials, newest first, stopping at consecutive provider failures.
pub async fn describe_new(state: &AppState) -> AppResult<()> {
    // Without it no page renders, and every material would be saved as having no pictures.
    if !render::have_pdftoppm().await {
        return Ok(());
    }
    let ids: Vec<i64> = sqlx::query_scalar::<_, i64>(&format!(
        "SELECT m.id FROM materials AS m WHERE {} ORDER BY m.id DESC",
        waiting()
    ))
    .fetch_all(&state.db)
    .await?;

    let mut failures = 0;
    for id in ids {
        describe(state, id, &mut failures).await?;
        if failures == MAX_CONSECUTIVE_FAILURES {
            break;
        }
    }
    Ok(())
}

/// Describes one material. Nothing is saved when the provider failed (tried again at the next
/// run); a page that cannot be rendered or that the provider refuses counts as one without
/// pictures.
async fn describe(state: &AppState, id: i64, failures: &mut usize) -> AppResult<()> {
    // Read again: it may have been deleted since the run started.
    let row: Option<(i64, Option<String>, String, Option<i32>)> = sqlx::query_as(&format!(
        "SELECT m.teacher_id, m.filename, m.storage_key, m.page_count
         FROM materials AS m WHERE m.id = $1 AND {}",
        waiting()
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let Some((teacher_id, filename, storage_key, page_count)) = row else {
        return Ok(());
    };

    let Some(storage) = state.storage.as_deref() else {
        return Ok(());
    };
    let data = match storage.read_all(&storage_key).await {
        Ok(data) => data,
        Err(e) => {
            tracing::warn!(material_id = id, error = %e, "reading the file for pictures failed");
            return Ok(());
        }
    };

    let dir = WorkDir::new().map_err(anyhow::Error::from)?;
    let file = dir.path().join("source.pdf");
    tokio::fs::write(&file, &data)
        .await
        .map_err(anyhow::Error::from)?;
    drop(data);

    let pages = match page_count.filter(|n| *n > 0) {
        Some(n) => n,
        None => render::pdf_page_count(&file).await.unwrap_or(0),
    };
    let (pages, _) = pages_to_read(pages as usize, state.ocr.config().max_pages);

    let mut pictures = Vec::new();
    let (mut read, mut failed) = (false, false);
    for page in 1..=pages as i32 {
        let Ok(bytes) = render::render_pdf_page_within(
            &file,
            dir.path(),
            page,
            WIDTH_PX,
            render::MAX_IMAGE_SIDE,
        )
        .await
        else {
            continue;
        };

        match job::ask_page(
            state,
            Ask::Pictures,
            id,
            teacher_id,
            filename.as_deref().unwrap_or_default(),
            page,
            &PageImage {
                bytes,
                mime: "image/png",
            },
        )
        .await?
        {
            Ok(text) => {
                *failures = 0;
                read = true;
                let text = text.trim();
                if !text.is_empty() && text != NO_PICTURES {
                    pictures.push(PagePictures {
                        page,
                        text: text.to_owned(),
                    });
                }
            }
            Err(OcrError::Http {
                status: 400 | 413 | 415 | 422,
            }) => {
                read = true;
            }
            Err(_) => {
                *failures += 1;
                failed = true;
                if *failures == MAX_CONSECUTIVE_FAILURES {
                    return Ok(());
                }
            }
        }
    }

    if failed && !read {
        return Ok(());
    }
    sqlx::query("UPDATE materials SET pictures = $2 WHERE id = $1")
        .bind(id)
        .bind(sqlx::types::Json(&pictures))
        .execute(&state.db)
        .await?;
    Ok(())
}

/// The materials whose pages were not looked at yet (`m` is `materials`).
fn waiting() -> String {
    format!(
        "m.ext = 'pdf' AND m.storage_key IS NOT NULL AND m.pictures IS NULL AND {}",
        material_embeddings::eligible()
    )
}
