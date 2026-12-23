//! Text extraction for uploaded documents: TXT, DOCX and text-based PDF, all in pure Rust.
//! A scanned PDF has no text layer and ends as `no_text`; it, a PDF whose text layer looks
//! broken (`poor_text`, `unbroken_text`) and every image are then read by OCR in the background
//! (`super::ocr`). Audio and video are stored and previewed, never analysed.
//!
//! Positions: every block knows the page it starts on (PDF) and its order; paragraphs are then
//! numbered by `lesson_text::assign_paragraph_ids`, so a position is 「第 n 段（第 p 頁）」.

use super::exam::{self, normalize_line, PageLines};
use super::{FileType, MAX_EXTRACTED_CHARS};
use crate::lesson_text::{assign_paragraph_ids, split_paragraphs, Paragraph};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStatus {
    /// There is text to read and annotate.
    Ready,
    /// A document without a text layer (typically a scanned PDF).
    NoText,
    /// The document could not be read (damaged, encrypted, unsupported).
    Failed,
    /// Images, audio, video and links: nothing to extract.
    NotApplicable,
}

impl TextStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::NoText => "no_text",
            Self::Failed => "failed",
            Self::NotApplicable => "not_applicable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Block {
    pub text: String,
    /// 1-based page (PDF only).
    pub page: Option<i32>,
    /// 題組: the paragraphs of one question group (the 「第 6 至 10 題為題組」 line, the passage and
    /// its questions) share this key, e.g. "6-10" (exam papers only).
    pub group: Option<String>,
    /// Cover text of an exam paper (作答注意事項, 計分方式, 著作權說明): left out unless the teacher
    /// picks it.
    pub front: bool,
}

/// The blocks as numbered paragraphs, with the page, group and front of each; also the new
/// highest number. Unchanged text keeps its id from `previous` (see [`assign_paragraph_ids`]).
pub fn number_blocks(
    blocks: &[Block],
    previous: &[Paragraph],
    previous_seq: i32,
) -> (Vec<Paragraph>, i32) {
    let (mut paragraphs, seq) = assign_paragraph_ids(
        previous,
        previous_seq,
        blocks.iter().map(|b| b.text.clone()).collect(),
    );
    for (p, block) in paragraphs.iter_mut().zip(blocks) {
        p.page = block.page;
        p.group = block.group.clone();
        p.front = block.front;
    }
    (paragraphs, seq)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    pub status: TextStatus,
    pub blocks: Vec<Block>,
    pub page_count: Option<i32>,
    /// The document had more text than [`MAX_EXTRACTED_CHARS`]; the rest was left out.
    pub truncated: bool,
    /// A PDF whose text layer looks broken ([`super::ocr::poor_text`]): read again by OCR.
    pub poor_text: bool,
    /// A PDF whose text layer has lost its line structure ([`super::ocr::unbroken_text`]): read
    /// again by OCR when OCR reads all of its pages ([`super::ocr::wants_auto`]).
    pub unbroken_text: bool,
}

impl Extracted {
    fn empty(status: TextStatus) -> Self {
        Self {
            status,
            blocks: Vec::new(),
            page_count: None,
            truncated: false,
            poor_text: false,
            unbroken_text: false,
        }
    }

    /// NUL characters (what a PDF's unmapped glyphs come out as) are dropped: the database
    /// cannot store them. A block left blank by that is left out.
    pub fn from_blocks(blocks: Vec<Block>, page_count: Option<i32>) -> Self {
        let mut kept = Vec::new();
        let mut chars = 0usize;
        let mut truncated = false;
        for mut block in blocks {
            let had_nul = block.text.contains('\0');
            if had_nul {
                block.text.retain(|c| c != '\0');
            }
            if had_nul && block.text.trim().is_empty() {
                continue;
            }
            let len = block.text.chars().count();
            if chars + len > MAX_EXTRACTED_CHARS {
                truncated = true;
                break;
            }
            chars += len;
            kept.push(block);
        }
        Self {
            status: if kept.is_empty() {
                TextStatus::NoText
            } else {
                TextStatus::Ready
            },
            blocks: kept,
            page_count,
            truncated,
            poor_text: false,
            unbroken_text: false,
        }
    }

    /// The paragraphs joined the way a pasted text would look.
    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// Extracts the text of an uploaded file. CPU-bound: call it from `spawn_blocking`. Never
/// panics outward: a parser panic on a malformed file becomes `Failed`.
pub fn extract(file_type: FileType, data: &[u8]) -> Extracted {
    let run = || match file_type.ext {
        "txt" => extract_txt(data),
        "docx" => extract_docx(data),
        "pdf" => extract_pdf(data),
        _ => Extracted::empty(TextStatus::NotApplicable),
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(extracted) => extracted,
        Err(_) => {
            tracing::warn!(ext = file_type.ext, "text extraction panicked");
            Extracted::empty(TextStatus::Failed)
        }
    }
}

// ---------------------------------------------------------------- TXT

/// Decodes a text file: UTF-8 (with or without BOM), UTF-16 with BOM, otherwise Big5 (what
/// older Windows editors in Taiwan save). `None` when it is not text.
pub fn decode_text(data: &[u8]) -> Option<String> {
    let looks_like_text = |s: &str| {
        !s.chars().any(|c| {
            c == '\u{FFFD}' || (c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}'))
        })
    };
    if let Some(rest) = data.strip_prefix(b"\xEF\xBB\xBF") {
        return std::str::from_utf8(rest)
            .ok()
            .filter(|s| looks_like_text(s))
            .map(str::to_string);
    }
    if data.starts_with(b"\xFF\xFE") || data.starts_with(b"\xFE\xFF") {
        let (text, _, had_errors) = encoding_rs::UTF_16LE.decode(data);
        return (!had_errors && looks_like_text(&text)).then(|| text.into_owned());
    }
    if let Ok(s) = std::str::from_utf8(data) {
        return looks_like_text(s).then(|| s.to_string());
    }
    let (text, _, had_errors) = encoding_rs::BIG5.decode(data);
    (!had_errors && looks_like_text(&text)).then(|| text.into_owned())
}

fn extract_txt(data: &[u8]) -> Extracted {
    let Some(text) = decode_text(data) else {
        return Extracted::empty(TextStatus::Failed);
    };
    let blocks = split_paragraphs(&text)
        .into_iter()
        .map(|text| Block {
            text,
            page: None,
            ..Default::default()
        })
        .collect();
    Extracted::from_blocks(blocks, None)
}

// ---------------------------------------------------------------- DOCX

fn extract_docx(data: &[u8]) -> Extracted {
    match super::docx::paragraphs(data) {
        Some(paragraphs) => Extracted::from_blocks(
            paragraphs
                .into_iter()
                .map(|p| Block {
                    text: p.text,
                    page: None,
                    ..Default::default()
                })
                .collect(),
            None,
        ),
        None => Extracted::empty(TextStatus::Failed),
    }
}

// ---------------------------------------------------------------- PDF

fn extract_pdf(data: &[u8]) -> Extracted {
    match pdf_extract::extract_text_from_mem_by_pages(data) {
        Ok(pages) => pdf_blocks(&pages),
        Err(e) => {
            tracing::info!(error = %e, "PDF text extraction failed");
            Extracted::empty(TextStatus::Failed)
        }
    }
}

/// A PDF's text layer as the extractor gives it: the raw text of every page (lines intact, in
/// drawing order) and what an upload makes of it.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfLayer {
    pub pages: Vec<String>,
    pub extracted: Extracted,
}

impl PdfLayer {
    /// Whether its characters can be trusted (whatever their order): there is text, and none of
    /// the rules of [`super::ocr::poor_text`] holds.
    pub fn readable(&self) -> bool {
        self.extracted.status == TextStatus::Ready
            && !super::ocr::poor_text(&self.pages.join("\n"), self.pages.len())
    }
}

/// The text layer of a stored PDF, read again (an uploaded draft compares OCR with it). CPU-bound:
/// call it from `spawn_blocking`. `None` when the PDF cannot be read; never panics outward.
pub fn pdf_layer(data: &[u8]) -> Option<PdfLayer> {
    let run = || {
        let pages = pdf_extract::extract_text_from_mem_by_pages(data).ok()?;
        let extracted = pdf_blocks(&pages);
        Some(PdfLayer { pages, extracted })
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .ok()
        .flatten()
}

fn pdf_blocks(pages: &[String]) -> Extracted {
    let page_count = i32::try_from(pages.len()).ok();
    let lines: Vec<PageLines> = pages
        .iter()
        .enumerate()
        .map(|(i, page)| PageLines {
            page: i as i32 + 1,
            lines: page.lines().map(normalize_line).collect(),
        })
        .collect();
    // An exam paper is read across its pages (題組, questions, the cover); anything else page
    // by page.
    let blocks = exam::rebuild(&lines, false).unwrap_or_else(|| {
        lines
            .iter()
            .flat_map(|p| {
                page_blocks(&p.lines.join("\n"))
                    .into_iter()
                    .map(|text| Block {
                        text,
                        page: Some(p.page),
                        ..Default::default()
                    })
            })
            .collect()
    });
    let mut extracted = Extracted::from_blocks(blocks, page_count);
    let ready = extracted.status == TextStatus::Ready;
    extracted.poor_text = ready && super::ocr::poor_text(&pages.join("\n"), pages.len());
    extracted.unbroken_text = ready && super::ocr::unbroken_text(pages);
    extracted
}

/// Paragraphs of one PDF page. A PDF only has lines: blank lines part paragraphs when the
/// extractor produced any; otherwise a line that ends a sentence and stops well short of the
/// right margin closes a paragraph. Words hyphenated across lines are joined. (The rule is
/// shared with pasted text that looks hard-wrapped: `lesson_text::wrap`.)
///
/// A page set with wide line spacing comes out with a blank line after almost every line: those
/// blank lines are spacing, not paragraph breaks, when the lines read as wrapped prose.
pub fn page_blocks(page: &str) -> Vec<String> {
    let text = page.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').map(str::trim).collect();
    let filled: Vec<&str> = lines.iter().copied().filter(|l| !l.is_empty()).collect();
    let first = lines.iter().position(|l| !l.is_empty());
    let last = lines.iter().rposition(|l| !l.is_empty());
    let inner = match (first, last) {
        (Some(a), Some(b)) => &lines[a..=b],
        _ => return Vec::new(),
    };
    let has_blank = inner.iter().any(|l| l.is_empty());
    if has_blank && is_line_spaced(inner) && crate::lesson_text::wrap::looks_hard_wrapped(&filled) {
        return crate::lesson_text::wrap::join_wrapped(&filled, true);
    }
    crate::lesson_text::wrap::join_wrapped(&lines, !has_blank)
}

/// At least four lines, and blank lines after at least 80% of them.
fn is_line_spaced(lines: &[&str]) -> bool {
    let filled = lines.iter().filter(|l| !l.is_empty()).count();
    let gaps = lines
        .windows(2)
        .filter(|w| !w[0].is_empty() && w[1].is_empty())
        .count();
    filled >= 4 && gaps * 10 >= (filled - 1) * 8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::file_type_for_name;

    #[test]
    fn text_files_decode_utf8_utf16_and_big5() {
        assert_eq!(decode_text("Hello 你好".as_bytes()).unwrap(), "Hello 你好");
        assert_eq!(decode_text(b"\xEF\xBB\xBFHi").unwrap(), "Hi");
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("Hi 你".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode_text(&utf16).unwrap(), "Hi 你");
        // 「你好」 in Big5.
        assert_eq!(decode_text(b"\xA7\x41\xA6\x6E").unwrap(), "你好");
        assert!(decode_text(b"\x00\x01\x02binary").is_none());
    }

    #[test]
    fn txt_becomes_paragraphs() {
        let e = extract(
            file_type_for_name("a.txt").unwrap(),
            b"First paragraph\nwrapped.\n\nSecond one.\n",
        );
        assert_eq!(e.status, TextStatus::Ready);
        assert_eq!(
            e.blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(),
            ["First paragraph wrapped.", "Second one."]
        );
        assert_eq!(e.text(), "First paragraph wrapped.\n\nSecond one.");
        let empty = extract(file_type_for_name("a.txt").unwrap(), b"  \n ");
        assert_eq!(empty.status, TextStatus::NoText);
    }

    #[test]
    fn a_hard_wrapped_txt_is_joined_like_a_pasted_text() {
        let txt = "Mrs. Lin put an umbrella stand outside her shop on a rainy\n\
            Monday morning. Nobody took one, and the stand stayed full\n\
            until the evening, when it stopped.\n\
            In the first month, twelve of the thirty umbrellas did go\n\
            missing. However, something unexpected followed, because\n\
            people brought their own umbrellas back.\n\
            By spring the stand was always full again, and Mrs. Lin\n\
            never bought a single new umbrella for it.\n";
        let e = extract(file_type_for_name("a.txt").unwrap(), txt.as_bytes());
        assert_eq!(e.blocks.len(), 3, "{:?}", e.blocks);
        // A list stays a list.
        let list = extract(
            file_type_for_name("a.txt").unwrap(),
            b"Apples\nPears\nPlums\nCherries\nGrapes\nMelons\n",
        );
        assert_eq!(list.blocks.len(), 6);
    }

    #[test]
    fn a_broken_docx_fails() {
        assert_eq!(
            extract(
                file_type_for_name("a.docx").unwrap(),
                b"PK\x03\x04 not a zip"
            )
            .status,
            TextStatus::Failed
        );
    }

    #[test]
    fn pdf_lines_are_joined_into_paragraphs() {
        // With blank lines: they part the paragraphs; hyphenated words are joined.
        let page = "The umbrella stand was an experi-\nment in trust.\n\nIt worked.\n";
        assert_eq!(
            page_blocks(page),
            [
                "The umbrella stand was an experiment in trust.",
                "It worked."
            ]
        );
        // Without: a short line that ends a sentence closes the paragraph.
        let page = "Mrs. Lin put an umbrella stand outside her shop on a rainy\n\
                    Monday morning. Nobody took one.\n\
                    In the first month, twelve of the thirty umbrellas did go\n\
                    missing. However, something unexpected followed.\n";
        assert_eq!(page_blocks(page).len(), 2);
        assert!(page_blocks("  \n\n ").is_empty());
    }

    #[test]
    fn long_documents_are_cut_and_marked() {
        let blocks = (0..40)
            .map(|_| Block {
                text: "x".repeat(10_000),
                page: None,
                ..Default::default()
            })
            .collect();
        let e = Extracted::from_blocks(blocks, None);
        assert!(e.truncated);
        assert_eq!(e.blocks.len(), MAX_EXTRACTED_CHARS / 10_000);
    }

    #[test]
    fn nul_characters_are_dropped_and_emptied_blocks_go() {
        let e = Extracted::from_blocks(
            vec![
                Block {
                    text: "Mrs. Lin\0 put an umbrella stand.\nLine two\tend don\u{92}t.".into(),
                    page: Some(1),
                    ..Default::default()
                },
                Block {
                    text: "\0\0 ".into(),
                    page: Some(1),
                    ..Default::default()
                },
                Block {
                    text: "Second.".into(),
                    page: Some(1),
                    ..Default::default()
                },
            ],
            None,
        );
        assert_eq!(e.status, TextStatus::Ready);
        assert_eq!(e.blocks.len(), 2, "{:?}", e.blocks);
        assert_eq!(
            e.blocks[0].text,
            "Mrs. Lin put an umbrella stand.\nLine two\tend don\u{92}t."
        );
        assert_eq!(e.blocks[1].text, "Second.");
        assert!(!e.text().contains('\0'));
        assert_eq!(
            Extracted::from_blocks(
                vec![Block {
                    text: "\0".into(),
                    ..Default::default()
                }],
                None
            )
            .status,
            TextStatus::NoText
        );
    }

    #[test]
    fn a_broken_pdf_fails_quietly() {
        let e = extract(file_type_for_name("a.pdf").unwrap(), b"%PDF-1.4 garbage");
        assert_eq!(e.status, TextStatus::Failed);
    }
}
