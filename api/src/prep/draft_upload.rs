//! An uploaded draft before its review (docs/API.md「初稿檢核」): whether OCR reads a PDF for its
//! layout, and what the upload form says when it does not.

use serde::Serialize;

use super::draft_check::MAX_DRAFT_CHARS;
use crate::error::AppResult;
use crate::materials::ocr;
use crate::materials::store::{self, MaterialRow};
use crate::AppState;

/// Why a draft upload is not read by OCR for its layout (`draft_note` in the upload answer), and
/// what the form says.
#[derive(Debug, Serialize)]
pub struct DraftNote {
    /// [`NOTE_TOO_LONG`] (refused when sent) | [`NOTE_TOO_MANY_PAGES`] | [`NOTE_IN_USE`] (cut from
    /// the file's text)
    pub reason: &'static str,
    pub message: String,
}

/// `16000` as 「16,000」.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// What a draft longer than a review takes is told (on the form, and as the 400 of
/// `POST /api/draft-reviews`).
pub(crate) fn too_long_message(chars: usize) -> String {
    format!(
        "初稿約 {} 字，檢核最多 {} 字。請刪掉不需要檢核的部分（例如課文全文或答案），或把學習單分成幾份初稿檢核。",
        grouped(chars),
        grouped(MAX_DRAFT_CHARS)
    )
}

/// The length of a draft as its paragraphs, which is what `POST /api/draft-reviews` checks.
pub(crate) fn draft_chars(row: &MaterialRow) -> usize {
    row.paragraphs
        .0
        .iter()
        .map(|p| p.text.chars().count())
        .sum()
}

pub const NOTE_TOO_LONG: &str = "too_long";
pub const NOTE_TOO_MANY_PAGES: &str = "too_many_pages";
pub const NOTE_IN_USE: &str = "in_use";
pub const MSG_IN_USE: &str = "這份檔案已經在你的教材庫裡，而且有課例、學習單或註記用到它。為了不改動它，這次不用文字辨識讀版面，會直接用檔案裡的文字分區塊。";

/// An upload from the 初稿檢核 form (`read_layout`): a PDF OCR never read gets the run that reads
/// its layout ([`ocr::open_layout_run`], docs/API.md「初稿檢核」), except
///
/// * a draft whose text is already longer than a review takes: OCR would read it for nothing,
///   `POST /api/draft-reviews` refuses it (the note says so now, for Word as well);
/// * a PDF with more pages than OCR reads (`OCR_MAX_PAGES`): OCR would keep the first pages only
///   and the review refuse the draft as cut short, while its text layer has all of it;
/// * the same file already in her library (`reused`) with something built on its paragraphs
///   ([`store::in_use`]): OCR would replace them under it.
///
/// The last two are cut from their text layer, as before OCR read drafts. Returns the row (with
/// its run when one was opened), whether one was, and what the form says instead.
pub(crate) async fn read_layout(
    state: &AppState,
    row: MaterialRow,
    reused: bool,
) -> AppResult<(MaterialRow, bool, Option<DraftNote>)> {
    let chars = draft_chars(&row);
    if chars > MAX_DRAFT_CHARS {
        let note = DraftNote {
            reason: NOTE_TOO_LONG,
            message: too_long_message(chars),
        };
        return Ok((row, false, Some(note)));
    }
    let pdf = row.ext.as_deref() == Some("pdf") && row.storage_key.is_some();
    if !pdf || !state.ocr.enabled() || row.ocr_status != ocr::STATUS_NONE {
        return Ok((row, false, None));
    }
    let max_pages = state.ocr.config().max_pages;
    if let Some(pages) = row.page_count.filter(|n| *n as usize > max_pages) {
        let note = DraftNote {
            reason: NOTE_TOO_MANY_PAGES,
            message: format!(
                "這份 PDF 有 {pages} 頁，文字辨識最多讀 {max_pages} 頁，所以這次不用文字辨識讀版面，會直接用檔案裡的文字分區塊。"
            ),
        };
        return Ok((row, false, Some(note)));
    }
    if reused && store::in_use(&state.db, row.id, row.teacher_id).await? {
        let note = DraftNote {
            reason: NOTE_IN_USE,
            message: MSG_IN_USE.into(),
        };
        return Ok((row, false, Some(note)));
    }
    Ok(match ocr::open_layout_run(state, &row).await? {
        Some(opened) => (opened, true, None),
        None => (row, false, None),
    })
}
