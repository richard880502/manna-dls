//! What the pictures of a material show, in words, so that the semantic index finds it by its
//! pictures (docs/SEARCH.md「圖片內容」).
//!
//! What a material the index covers has to look at is sent once, one image at a time, to the
//! picture model: every page of a PDF ([`Ask::Pictures`]), every picture of a Word file and an
//! image file itself ([`Ask::Picture`]). The answers are kept in `materials.pictures` and become
//! passages of the index at its next run. In the background, the newest material first, so that
//! teachers' own requests are not held up. Neither image nor answer is logged.

use std::borrow::Cow;
use std::path::PathBuf;
use std::time::Duration;

use image::ImageFormat;
use serde::{Deserialize, Serialize};

use super::docx;
use super::ocr::{
    client::{Ask, PageImage, NO_PICTURES},
    job, pages_to_read, render,
};
use crate::{error::AppResult, material_embeddings, AppState};

/// Interval between runs.
const EVERY: Duration = Duration::from_secs(600);
/// A run stops after this many pages failing one after the other: the provider is down.
const MAX_CONSECUTIVE_FAILURES: usize = 3;
/// A material with a page that keeps failing is saved without that page at this try.
const TRIES_FOR_EVERY_PAGE: i32 = 3;
/// A material of which no page could be read is left alone after this many tries (about a day),
/// until the next start.
const MAX_TRIES: i32 = 144;
/// Width of the page image.
const WIDTH_PX: u32 = 1000;
/// A picture of a Word file whose shorter side is under this is an icon, a line or a bullet.
const MIN_SIDE_PX: u32 = 100;

/// A page with pictures (`materials.pictures`). For a Word file `page` is the number of the
/// picture; an image file is number 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePictures {
    pub page: i32,
    pub text: String,
}

/// The passage of the index for what the pictures show, saying where in the material they are.
pub fn labelled(ext: Option<&str>, pictures: &PagePictures) -> String {
    let PagePictures { page, text } = pictures;
    match ext {
        Some("pdf") => format!("第 {page} 頁的圖：{text}"),
        Some("docx") => format!("第 {page} 張圖：{text}"),
        _ => format!("圖片內容：{text}"),
    }
}

/// What is looked at in one material, numbered from 1.
enum Views {
    /// The pages of a PDF, rendered one at a time.
    Pdf {
        dir: render::WorkDir,
        file: PathBuf,
        pages: usize,
    },
    /// The pictures of a Word file, or the image file.
    Images(Vec<PageImage>),
}

/// The first `max` pictures of a Word file that the model can look at: PNG, JPEG, WebP or GIF
/// that decode and are not tiny. CPU-bound.
fn word_pictures(data: &[u8], max: usize) -> Vec<PageImage> {
    docx::pictures(data)
        .iter()
        .filter_map(|bytes| {
            let ext = match image::guess_format(bytes).ok()? {
                ImageFormat::Png => "png",
                ImageFormat::Jpeg => "jpg",
                ImageFormat::WebP => "webp",
                ImageFormat::Gif => "gif",
                _ => return None,
            };
            let (image, _) = render::decode(bytes).ok()?;
            if image.width().min(image.height()) < MIN_SIDE_PX {
                return None;
            }
            render::prepare_image(bytes, ext).ok()
        })
        .take(max)
        .collect()
}

/// Starts the background loop, unless OCR, embeddings or the file storage are off.
pub fn spawn_schedule(state: AppState) {
    if !state.ocr.enabled() || !state.embedder.enabled() || state.storage.is_none() {
        return;
    }
    tokio::spawn(async move {
        // What was given up while the provider was down for long gets another chance.
        let reset = "UPDATE materials SET pictures_tries = 0
                      WHERE pictures IS NULL AND pictures_tries > 0";
        if let Err(e) = sqlx::query(reset).execute(&state.db).await {
            tracing::warn!(error = %e, "resetting the tries for pictures failed");
        }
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
    // Without it no page renders, and every PDF would be saved as having no pictures.
    let pdfs = render::have_pdftoppm().await;
    let mut failures = 0;
    let mut tried: Vec<i64> = Vec::new();
    // One at a time, so that a material uploaded during a long run is next. Those that failed
    // before come last: they cannot keep the others from their turn.
    while failures < MAX_CONSECUTIVE_FAILURES {
        let next: Option<i64> = sqlx::query_scalar(&format!(
            "SELECT m.id FROM materials m WHERE {} AND m.id <> ALL($1) AND ($2 OR m.ext <> 'pdf')
              ORDER BY m.pictures_tries, m.id DESC LIMIT 1",
            waiting()
        ))
        .bind(&tried)
        .bind(pdfs)
        .fetch_optional(&state.db)
        .await?;
        let Some(id) = next else { break };
        tried.push(id);
        describe(state, id, &mut failures).await?;
    }
    Ok(())
}

/// Describes one material. When a page or picture failed (not rendered, or no answer from the
/// provider) nothing is saved and a later run tries again; from try [`TRIES_FOR_EVERY_PAGE`] on,
/// the others are saved without it, unless the provider is down.
async fn describe(state: &AppState, id: i64, failures: &mut usize) -> AppResult<()> {
    type Row = (i64, Option<String>, String, String, Option<i32>, i32);
    let row: Option<Row> = sqlx::query_as(&format!(
        "UPDATE materials m SET pictures_tries = m.pictures_tries + 1 WHERE m.id = $1 AND {}
         RETURNING m.teacher_id, m.filename, m.ext, m.storage_key, m.page_count, m.pictures_tries",
        waiting()
    ))
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let Some((teacher_id, filename, ext, storage_key, page_count, tries)) = row else {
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

    let max = state.ocr.config().max_pages;
    let (ask, views) = if ext == "pdf" {
        let (dir, file) = render::pdf_on_disk(data).await?;
        let pages = match page_count.filter(|n| *n > 0) {
            Some(n) => n,
            None => render::pdf_page_count(&file).await.unwrap_or(0),
        };
        let (pages, _) = pages_to_read(pages as usize, max);
        (Ask::Pictures, Views::Pdf { dir, file, pages })
    } else {
        let images = tokio::task::spawn_blocking(move || match ext.as_str() {
            "docx" => word_pictures(&data, max),
            ext => render::prepare_image(&data, ext).into_iter().collect(),
        })
        .await
        .map_err(|e| anyhow::anyhow!("image task failed: {e}"))?;
        (Ask::Picture, Views::Images(images))
    };
    let count = match &views {
        Views::Pdf { pages, .. } => *pages,
        Views::Images(images) => images.len(),
    };
    // A file with nothing to look at is saved as such, so that it is not tried again.
    let nothing = matches!(&views, Views::Images(images) if images.is_empty());

    let mut pictures = Vec::new();
    let (mut read, mut failed) = (false, false);
    for page in 1..=count as i32 {
        let image = match &views {
            Views::Images(images) => Cow::Borrowed(&images[page as usize - 1]),
            Views::Pdf { dir, file, .. } => match render::render_pdf_page_within(
                file,
                dir.path(),
                page,
                WIDTH_PX,
                render::MAX_IMAGE_SIDE,
            )
            .await
            {
                Ok(bytes) => Cow::Owned(PageImage {
                    bytes,
                    mime: "image/png",
                }),
                Err(e) => {
                    tracing::warn!(material_id = id, page, error = %e, "rendering a page for its pictures failed");
                    failed = true;
                    continue;
                }
            },
        };
        // Deleted, turned into a sample or its account closed since the last page: send no more.
        let still_waiting: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM materials m WHERE m.id = $1 AND {})",
            waiting()
        ))
        .bind(id)
        .fetch_one(&state.db)
        .await?;
        if !still_waiting {
            return Ok(());
        }

        match job::ask_page(
            state,
            ask,
            id,
            teacher_id,
            filename.as_deref().unwrap_or_default(),
            page,
            &image,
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
            Err(_) => {
                failed = true;
                *failures += 1;
                if *failures == MAX_CONSECUTIVE_FAILURES {
                    return Ok(());
                }
            }
        }
    }

    if (!read && !nothing) || (failed && tries < TRIES_FOR_EVERY_PAGE) {
        return Ok(());
    }
    sqlx::query("UPDATE materials SET pictures = $2 WHERE id = $1")
        .bind(id)
        .bind(sqlx::types::Json(&pictures))
        .execute(&state.db)
        .await?;
    Ok(())
}

/// The materials whose pictures were not looked at yet (`m` is `materials`).
fn waiting() -> String {
    format!(
        "m.ext IN ('pdf', 'docx', 'png', 'jpg', 'webp', 'gif')
         AND m.storage_key IS NOT NULL AND m.pictures IS NULL
         AND m.pictures_tries <= {MAX_TRIES} AND {}",
        material_embeddings::covered()
    )
}
