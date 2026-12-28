//! DOCX and PDF of one version (level) for one audience, made on the server from the same
//! projection the editor shows ([`super::assemble::project`]) and streamed back; nothing is
//! stored. Choices are explained in docs/ENGINEERING_REPLY_WORKSHEET.md:
//!
//! * DOCX is WordprocessingML written directly into a zip (`zip` crate): plain paragraphs,
//!   tables and paragraph borders, all native Word objects the teacher can edit. Fonts are named,
//!   not embedded (Times New Roman for English, 新細明體 for Chinese, as on school PCs).
//! * PDF is drawn with `krilla` (pure Rust, no system libraries), with a small line-breaking
//!   layout of our own. Libertinus Serif (OFL) is compiled into the binary and subset into every
//!   PDF; Chinese characters (teacher notes) need a CJK font file, taken from
//!   `WORKSHEET_CJK_FONT` or a few well-known system paths (the Docker image installs
//!   文泉驛微米黑). Without one, a sheet that contains Chinese is refused with a clear message
//!   instead of printing empty boxes.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

mod organizer;

use super::assemble::{
    printed_answer, printed_option, AddedKind, AddedPart, OverlaySummary, Sheet, SheetBlock,
    SheetImage, SheetItem, SheetItemSupport, SheetSupport, SheetTable, SheetWord, SupportLayout,
};
use super::organizer::SheetOrganizer;
use super::tiered::student_version_name;
use super::SupportKind;
use super::{Audience, BlockKind, FMT_ORGANIZER, FMT_TABLE};
use crate::objectives::printed_objective;
use crate::text::is_cjk;

use super::{bloom, TABLE_ROWS};
mod common;
mod docx;
mod pdf;
#[cfg(test)]
mod tests;
mod text;
pub(crate) use common::heading;
pub use common::GLOSSARY;
use common::*;
pub use docx::{combined_docx, docx, docx_with_images, Line, Part};
use docx::{para, run, ParaStyle, RunStyle, DOCX_WIDTH, MUTED_INK, TEACHER_INK};
pub use pdf::{pdf, pdf_supports_cjk, pdf_with_images};
use pdf::{Layout, Op, Style, Weight, CONTENT_W, GOLD, INK, MARGIN, PAGE_ROOM, RULE};
pub(crate) use text::block_text;

pub const DOCX_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
pub const PDF_TYPE: &str = "application/pdf";

/// A stored picture for an export: JPEG bytes and its size in pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportImage {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// The pictures a sheet prints, by `image_id` (`images::bank_for`). A picture of the sheet that
/// is not here prints as an empty box.
pub type ImageBank = HashMap<i64, ExportImage>;

/// Printed under a generated picture in the teacher version (doc §6.4). English, so a teacher
/// PDF needs no CJK font for it.
pub const AI_LABEL: &str = "AI-generated picture";

/// What a picture without one prints in its box: the purpose in the teacher version, nothing in
/// the student version.
pub fn placeholder_text(img: &SheetImage) -> String {
    match &img.purpose {
        Some(p) if !p.trim().is_empty() => format!("請放一張圖：{}", p.trim()),
        Some(_) => "請放一張圖".to_string(),
        None => String::new(),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("no CJK font")]
    NoCjkFont,
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

#[cfg(test)]
use pdf::{cjk_font_data, layout_sheet, Fonts};
