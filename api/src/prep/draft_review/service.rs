//! The draft review's use cases that write: start a review, save a version, decide on an item of
//! a check, convert a version into a worksheet. Each runs in its own transaction, with its checks
//! and error messages; the routes read the request and wrap the answer.

use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;

use super::blocks::Piece;
use super::check::{DraftBlock, MAX_DRAFT_CHARS};
use super::ocr::DraftRead;
use super::store::{self, Converted, Decision, VersionSummary};
use super::upload::draft_chars;
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::materials::ocr::html::OcrPage;
use crate::materials::store as materials;
use crate::materials::PastedMaterial;
use crate::prep::selfcheck::Rating;
use crate::teaching_context::owned_unit;
use crate::worksheet::{self, from_text, Block, Brief, Content, Material, Origin};
use crate::AppState;

// ---------------------------------------------------------------- starting a review

#[derive(Deserialize)]
pub(crate) struct Create {
    unit_id: Option<i64>,
    material_id: Option<i64>,
    material: Option<PastedMaterial>,
    paragraph_ids: Option<Vec<String>>,
    source_material_id: Option<i64>,
    draft: Option<PastedMaterial>,
}

fn check_blocks(blocks: &[DraftBlock]) -> AppResult<()> {
    if blocks.is_empty() || blocks.iter().any(|block| block.text.trim().is_empty()) {
        return Err(AppError::bad_request("請填寫初稿，或移除空白的區塊。"));
    }
    if blocks.len() > worksheet::MAX_BLOCKS {
        return Err(AppError::bad_request(format!(
            "初稿最多 {} 個區塊。請把同一個大題放在同一個區塊（貼上文字時，空一行就會開始新區塊），或分成幾份初稿檢核。",
            worksheet::MAX_BLOCKS
        )));
    }
    let mut total = 0;
    for block in blocks {
        let len = block.text.chars().count();
        if len > crate::validation::MAX_FIELD_CHARS {
            return Err(AppError::bad_request(format!(
                "每個區塊最多 {} 字，請分成幾個區塊。",
                crate::validation::MAX_FIELD_CHARS
            )));
        }
        total += len;
    }
    if total > MAX_DRAFT_CHARS {
        return Err(too_long(total));
    }
    Ok(())
}

fn too_long(chars: usize) -> AppError {
    AppError::bad_request(super::upload::too_long_message(chars))
}

/// A Word draft read again from its stored file, for what only the file knows: heading styles,
/// automatic numbering (「一、」 is often not in the text) and tables. `None` (no storage, the
/// file is gone or its text no longer matches the stored paragraphs) falls back to those.
async fn word_pieces(state: &AppState, row: &materials::MaterialRow) -> Option<Vec<Piece>> {
    let storage = state.storage.clone()?;
    let key = row.storage_key.clone()?;
    let data = match storage.read_all(&key).await {
        Ok(data) => data,
        Err(error) => {
            tracing::warn!(material_id = row.id, %error, "reading a Word draft again failed");
            return None;
        }
    };
    let paragraphs = tokio::task::spawn_blocking(move || crate::materials::docx::paragraphs(&data))
        .await
        .ok()??;
    let same = paragraphs.len() == row.paragraphs.len()
        && paragraphs
            .iter()
            .zip(row.paragraphs.iter())
            .all(|(read, stored)| read.text == stored.text);
    same.then(|| paragraphs.into_iter().map(Piece::from).collect())
}

fn stored_pieces(row: &materials::MaterialRow) -> Vec<Piece> {
    row.paragraphs.0.iter().cloned().map(Piece::from).collect()
}

/// A PDF draft read by OCR, from the layout-labelled blocks kept with it (`ocr_pages`): headings,
/// tables and lists in reading order, which the paragraphs alone no longer show; with those
/// blocks. `None` (not read by OCR, no blocks, or blocks that no longer give the stored
/// paragraphs) falls back to the paragraphs.
async fn ocr_pieces(
    db: &sqlx::PgPool,
    row: &materials::MaterialRow,
) -> sqlx::Result<Option<(Vec<Piece>, Vec<OcrPage>)>> {
    if row.text_source != crate::materials::ocr::SOURCE_OCR {
        return Ok(None);
    }
    let pages = materials::ocr_pages(db, row.id).await?;
    Ok(pages.and_then(|pages| {
        super::blocks::ocr_pieces(&pages.0, &row.paragraphs.0).map(|pieces| (pieces, pages.0))
    }))
}

/// A PDF draft: cut by what OCR read and checked against the PDF's text layer, read again from
/// the stored file (`prep::draft_review::ocr`). Not read by OCR (OCR off, or its run failed): its
/// paragraphs, as before.
async fn pdf_read(state: &AppState, row: &materials::MaterialRow) -> AppResult<DraftRead> {
    let Some((pieces, pages)) = ocr_pieces(&state.db, row).await? else {
        let read_by = if row.text_source == crate::materials::ocr::SOURCE_OCR {
            super::ocr::READ_BY_OCR
        } else {
            super::ocr::READ_BY_TEXT
        };
        return Ok(DraftRead {
            pieces: stored_pieces(row),
            read_by,
            coverage: None,
            note: None,
        });
    };
    let data = match (state.storage.clone(), row.storage_key.clone()) {
        (Some(storage), Some(key)) => match storage.read_all(&key).await {
            Ok(data) => Some(data),
            Err(error) => {
                tracing::warn!(material_id = row.id, %error, "reading a PDF draft again failed");
                None
            }
        },
        _ => None,
    };
    let checked = tokio::task::spawn_blocking(move || {
        let layer = data.and_then(|data| crate::materials::extract::pdf_layer(&data));
        super::ocr::check(pieces, &pages, layer.as_ref())
    })
    .await
    .map_err(|e| AppError::Internal(anyhow::anyhow!("draft check task failed: {e}")))?;
    Ok(checked)
}

fn pasted_blocks(text: &str) -> Vec<DraftBlock> {
    text.replace("\r\n", "\n")
        .lines()
        .collect::<Vec<_>>()
        .split(|line| line.trim().is_empty())
        .filter(|lines| !lines.is_empty())
        .map(|lines| DraftBlock {
            text: lines.join("\n").trim().to_string(),
            page: None,
            from: None,
        })
        .collect()
}

/// Starts a review from a passage and a draft (an uploaded Word or PDF file, or pasted text): its
/// first version. Its id.
pub(crate) async fn create(state: &AppState, teacher_id: i64, req: Create) -> AppResult<i64> {
    let db = &state.db;
    let class_profile = match req.unit_id {
        Some(unit_id) => owned_unit(db, unit_id, teacher_id).await?.class_profile,
        None => String::new(),
    };
    let (passage, passage_seq) = match (req.material_id, req.material) {
        (Some(id), None) => {
            let row = materials::readable(db, id, teacher_id).await?;
            crate::materials::ocr::check_idle(&row)?;
            let row = row.into();
            if let Some(ids) = req.paragraph_ids.as_deref().filter(|ids| !ids.is_empty()) {
                Material::from_library_selection(
                    worksheet::material::SOURCE_LIBRARY,
                    None,
                    &row,
                    ids,
                )
                .ok_or_else(|| AppError::bad_request("找不到選取的課文段落，請重新選取。"))?
            } else {
                Material::from_library(worksheet::material::SOURCE_LIBRARY, None, &row)
            }
        }
        (None, Some(pasted)) => {
            pasted.check(crate::materials::MAX_TITLE_CHARS)?;
            let title = pasted.title.as_deref().unwrap_or_default();
            Material::pasted(None, 0, title, &pasted.text, "")
        }
        _ => return Err(AppError::bad_request("請附上一份本課的課文。")),
    };
    if passage.paragraphs.is_empty() {
        return Err(AppError::bad_request("這份課文沒有可讀取的文字。"));
    }
    // How an uploaded draft was read: `read_by`, the coverage and the note
    // (`prep::draft_review::ocr`).
    let (title, blocks, how) = match (req.source_material_id, req.draft) {
        (Some(id), None) => {
            let row = materials::owned(db, id, teacher_id).await?;
            if !matches!(row.ext.as_deref(), Some("docx" | "pdf")) {
                return Err(AppError::bad_request("初稿請用 Word（.docx）或 PDF。"));
            }
            crate::materials::ocr::check_idle(&row)?;
            if row.text_status != "ready" || row.text_truncated {
                return Err(AppError::bad_request(
                    "無法讀取完整初稿，請改用較短的檔案或貼上文字。",
                ));
            }
            // Its length first: a PDF is read again and compared with OCR only for a draft that
            // can be checked. (Cut from its text layer instead, it is measured again below.)
            let chars = draft_chars(&row);
            if chars > MAX_DRAFT_CHARS {
                return Err(too_long(chars));
            }
            let read = match row.ext.as_deref() {
                Some("docx") => DraftRead {
                    pieces: match word_pieces(state, &row).await {
                        Some(pieces) => pieces,
                        None => stored_pieces(&row),
                    },
                    read_by: super::ocr::READ_BY_TEXT,
                    coverage: None,
                    note: None,
                },
                _ => pdf_read(state, &row).await?,
            };
            let chars = read.pieces.iter().map(|p| p.text.chars().count()).sum();
            if chars > MAX_DRAFT_CHARS {
                return Err(too_long(chars));
            }
            let blocks = super::blocks::blocks(read.pieces);
            let how = Some((read.read_by, read.coverage, read.note));
            (row.title, blocks, how)
        }
        (None, Some(pasted)) => {
            let title = match pasted.title.as_deref().map(str::trim) {
                Some(t) if !t.is_empty() => t.to_string(),
                _ => "學習單初稿".to_string(),
            };
            (title, pasted_blocks(&pasted.text), None)
        }
        _ => return Err(AppError::bad_request("請上傳檔案或貼上初稿。")),
    };
    let read_note = how.and_then(|(_, _, note)| note);
    materials::check_meta(&title, "")?;
    check_blocks(&blocks)?;
    let mut tx = db.begin().await?;
    let id = store::insert_review(
        &mut *tx,
        teacher_id,
        req.unit_id,
        req.source_material_id,
        &title,
        &passage,
        passage_seq,
        class_profile.trim(),
        read_note,
    )
    .await?;
    store::insert_version(&mut *tx, id, 1, &blocks).await?;
    // Numbers and codes only: never the draft's text.
    log_usage(&mut *tx, teacher_id, "draft_review_created", json!({
        "review_id": id, "version_no": 1, "unit_id": req.unit_id,
        "source_material_id": req.source_material_id, "passage_material_id": passage.source.material_id,
        "read_by": how.map(|(read_by, ..)| read_by), "coverage": how.and_then(|(_, coverage, _)| coverage),
    })).await?;
    tx.commit().await?;
    Ok(id)
}

// ---------------------------------------------------------------- versions

#[derive(Debug, Deserialize)]
pub(crate) struct VersionRequest {
    pub(crate) version_no: i32,
}

#[derive(Deserialize)]
pub(crate) struct Save {
    version_no: i32,
    blocks: Vec<EditedBlock>,
}

#[derive(Deserialize)]
struct EditedBlock {
    text: String,
    /// Position in the previous version; preserves the source PDF page after a block is moved.
    from: Option<usize>,
}

/// Saves the edited blocks of the latest version: a new version, unless nothing changed.
pub(crate) async fn save(
    db: &PgPool,
    teacher_id: i64,
    id: i64,
    req: Save,
) -> AppResult<VersionSummary> {
    let mut tx = db.begin().await?;
    store::owned(&mut *tx, id, teacher_id, true).await?;
    store::assert_latest(&mut *tx, id, req.version_no).await?;
    let previous = store::version_blocks(&mut *tx, id, req.version_no).await?;
    let blocks: Vec<_> = req
        .blocks
        .into_iter()
        .map(|b| DraftBlock {
            text: b.text.replace("\r\n", "\n").trim().to_string(),
            page: b.from.and_then(|i| previous.get(i)).and_then(|b| b.page),
            from: b.from.filter(|i| *i < previous.len()),
        })
        .collect();
    check_blocks(&blocks)?;
    let unchanged = blocks.len() == previous.len()
        && blocks.iter().zip(&previous).all(|(a, b)| a.same_content(b));
    let version_no = if unchanged {
        req.version_no
    } else {
        let no = req.version_no + 1;
        store::insert_version(&mut *tx, id, no, &blocks).await?;
        log_usage(
            &mut *tx,
            teacher_id,
            "draft_review_version_saved",
            json!({
                "review_id": id, "version_no": no, "previous_version_no": req.version_no,
            }),
        )
        .await?;
        no
    };
    let version = store::version_summary(&mut *tx, id, version_no).await?;
    tx.commit().await?;
    Ok(version)
}

// ---------------------------------------------------------------- decisions

#[derive(Deserialize)]
pub(crate) struct DecisionRequest {
    choice: String,
    #[serde(default)]
    reason: String,
}

/// Records what the teacher does about an item of a done check (unless it is what she already
/// chose).
pub(crate) async fn decide(
    db: &PgPool,
    teacher_id: i64,
    id: i64,
    check_id: i64,
    item_id: String,
    req: DecisionRequest,
) -> AppResult<Decision> {
    let reason = req.reason.trim();
    match req.choice.as_str() {
        "keep"
            if !reason.is_empty()
                && reason.chars().count() <= 240
                && !reason.contains(['\r', '\n']) => {}
        "keep" => {
            return Err(AppError::bad_request(
                "保留原設計時，請寫一句理由（最多 240 字）。",
            ))
        }
        "revise" | "not_applicable" if reason.is_empty() => {}
        _ => return Err(AppError::bad_request("請選擇有效的處理方式。")),
    }
    let mut tx = db.begin().await?;
    store::owned(&mut *tx, id, teacher_id, true).await?;
    let items = store::done_items(&mut *tx, id, check_id)
        .await?
        .ok_or_else(|| AppError::not_found("找不到已完成的檢核。"))?;
    if !items
        .iter()
        .any(|item| item.id == item_id && item.rating != Rating::Met)
    {
        return Err(AppError::bad_request(
            "只有部分符合或未見的項目可以記錄處理方式。",
        ));
    }
    let previous = store::latest_decision(&mut *tx, check_id, &item_id).await?;
    if previous
        .as_ref()
        .is_none_or(|it| it.choice != req.choice || it.reason != reason)
    {
        store::insert_decision(&mut *tx, check_id, &item_id, &req.choice, reason).await?;
        log_usage(
            &mut *tx,
            teacher_id,
            "draft_review_item_decided",
            json!({
                "review_id": id, "check_id": check_id, "item_id": item_id, "choice": req.choice,
            }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Decision {
        item_id,
        choice: req.choice,
        reason: reason.to_string(),
    })
}

// ---------------------------------------------------------------- converting

/// Converts the latest version into a worksheet, one task per block (once per version: a
/// version already converted gives its worksheet again).
pub(crate) async fn convert(
    db: &PgPool,
    teacher_id: i64,
    id: i64,
    req: VersionRequest,
) -> AppResult<Converted> {
    let mut tx = db.begin().await?;
    let review = store::owned(&mut *tx, id, teacher_id, true).await?;
    if let Some(converted) = store::find_conversion(&mut *tx, id, Some(req.version_no)).await? {
        return Ok(converted);
    }
    store::assert_latest(&mut *tx, id, req.version_no).await?;
    let blocks = store::version_blocks(&mut *tx, id, req.version_no).await?;
    let mut material = review.passage.0;
    if let Some(material_id) = material.source.material_id {
        material.source.material_id =
            materials::lock_readable_id(&mut *tx, material_id, teacher_id).await?;
    }
    let settings = worksheet::suggest_direct(&material);
    let filename = worksheet::auto_filename(&material, None);
    let tasks = blocks
        .into_iter()
        .enumerate()
        .map(|(index, block)| Block {
            id: format!("b{}", index + 1),
            instructions: block.text,
            origin: Origin::Teacher,
            ..Block::default()
        })
        .collect();
    let content = Content {
        levels: settings.levels.clone(),
        // 「差異化學習單」 works on questions.
        blocks: from_text::split(tasks, &settings.levels),
        ..Content::default()
    };
    let worksheet_id = worksheet::store::insert_in(
        &mut tx,
        worksheet::store::NewWorksheet {
            teacher_id,
            entry: worksheet::store::Entry::DraftReview,
            title: &review.title,
            filename: &filename,
            material: &material,
            paragraph_seq: review.passage_seq,
            settings: &settings,
            brief: &Brief::default(),
            content: &content,
            lesson_id: None,
            class_id: None,
            source_sop_version_id: None,
            template: None,
            prep_session_id: None,
            request: "",
        },
    )
    .await?;
    worksheet::store::set_generated(&mut *tx, worksheet_id).await?;
    if let Some(material_id) = material.source.material_id {
        materials::link(
            &mut *tx,
            material_id,
            materials::LinkTarget::Worksheet(worksheet_id),
        )
        .await?;
    }
    store::insert_conversion(&mut *tx, id, req.version_no, worksheet_id).await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "draft_review_converted",
        json!({
            "review_id": id, "version_no": req.version_no, "worksheet_id": worksheet_id,
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(Converted {
        worksheet_id,
        version_no: req.version_no,
    })
}
