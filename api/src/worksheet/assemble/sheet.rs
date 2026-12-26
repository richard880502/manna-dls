//! The projected sheet: one version for one audience.

use serde::Serialize;

use crate::worksheet::SupportKind;
use crate::worksheet::{Audience, BlockKind, Bloom, Content, Level, Material, ScaffoldType};

// ---------------------------------------------------------------- projection: one version, one audience

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetWord {
    pub word: String,
    pub level: Option<u8>,
    /// Part of speech (`n.`, `v.` …); absent when unknown.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pos: String,
    /// The meaning to print, in the version's language
    /// ([`Content::vocabulary_language_for`]; a word without a Chinese meaning keeps its
    /// English one).
    pub definition: String,
    /// A word of the instructions (the Academic column of Key Vocabulary), SIOP V2.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub task_word: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetSupport {
    #[serde(rename = "type")]
    pub kind_type: ScaffoldType,
    pub kind: String,
    /// The words of a word bank made of plain words (not printed as such: `content` is what
    /// prints; this is what the Key Vocabulary comparison reads).
    #[serde(skip)]
    pub words: Vec<String>,
    /// English heading printed on the sheet (the kind labels themselves are Chinese): the
    /// scaffold's own heading when it has one (a template block prints the sample's, e.g.
    /// "Directions", "Sentence Frame for Sharing"), otherwise the kind's ([`support_heading`]).
    pub heading: String,
    pub content: String,
    /// A chart to write in or a checklist to tick, when the box is one
    /// ([`super::layout_of`], issue #289); absent: plain lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<super::SupportLayout>,
    /// Overlay teacher version only ([`super::overlay`]): the kind of support this box adds
    /// over the base version; absent when the base prints it too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added: Option<super::AddedKind>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetItem {
    /// The question's id in the worksheet (notes on a question are anchored to it).
    pub id: String,
    pub no: usize,
    pub answer_format: Option<String>,
    pub prompt: String,
    /// The choices printed under the question: only for the formats that use them
    /// ([`uses_choices`]), without empty ones.
    pub options: Vec<String>,
    pub lines: u8,
    /// 表格整理 only: the table printed for the answer (absent for every other format).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<SheetTable>,
    /// Absent from the student version: the key itself is not serialised.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    /// Teacher version only: the question's Bloom level (`null` when it has none). Absent from
    /// the student version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom: Option<Option<Bloom>>,
    /// The lowest of the worksheet's versions only ([`hint_shown`], both audiences): the hint
    /// printed under the question (a question without versions of its own; see `support`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The question's own sentence frame (a short paragraph with `___` blanks the student can
    /// say or write as it stands), printed under the question in the versions that print
    /// frames ([`frame_shown`]); absent when it has none. Both audiences.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<String>,
    /// 怎麼開始 of this version (both audiences), one guiding question per line.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub start: Vec<String>,
    /// 怎麼分享: this version's share frame (both audiences).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share: Option<String>,
    /// 差異化學習單 (both audiences): this version's support under the question; absent when the
    /// version gives none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support: Option<SheetItemSupport>,
    /// 差異化學習單, teacher version only: how to score this version's answer (評分說明).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scoring: Option<String>,
    /// 圖像組織: the organizer this version prints (the student's empty or partly pre-filled, the
    /// teacher's with the answers), drawn instead of answer lines; absent for every other
    /// question and for an organizer question without one (which prints an empty box).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organizer: Option<crate::worksheet::organizer::SheetOrganizer>,
    /// Overlay teacher version only ([`super::overlay`]): the supports this question adds over
    /// the same question in the base version; empty otherwise.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<super::AddedMark>,
}

/// The answer table of a 表格整理 question as printed: a heading row (when any heading is
/// filled in) over `rows` empty rows, one cell per column.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetTable {
    /// The headings across the top. A table with row labels has one more column than the
    /// question's: the first holds the labels, under the table's `label_heading` (usually
    /// empty).
    pub columns: Vec<String>,
    pub rows: u8,
    /// What each row asks for, printed in the first column (`rows` of them; empty: free rows).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub row_labels: Vec<String>,
}

impl SheetTable {
    /// The table as printed: headings and labels trimmed, a first column for the labels when
    /// any row has one.
    pub fn of(t: &crate::worksheet::ItemTable) -> Self {
        let mut columns: Vec<String> = t.columns.iter().map(|c| c.trim().to_string()).collect();
        let mut row_labels: Vec<String> = t
            .row_labels
            .iter()
            .take(usize::from(t.rows))
            .map(|l| l.trim().to_string())
            .collect();
        if row_labels.iter().all(String::is_empty) {
            row_labels.clear();
        } else {
            row_labels.resize(usize::from(t.rows), String::new());
            columns.insert(0, t.label_heading.trim().to_string());
        }
        Self {
            columns,
            rows: t.rows,
            row_labels,
        }
    }

    /// Whether the first row prints headings (a table without any prints only empty rows).
    pub fn has_headings(&self) -> bool {
        self.columns.iter().any(|c| !c.is_empty())
    }
}

/// One version's support under a question of a 差異化學習單.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetItemSupport {
    pub kind: SupportKind,
    /// English heading printed above it: 「Sentence frame」, 「Word bank」…
    pub heading: &'static str,
    /// The lines (a cloze or frame has 「___」 blanks).
    pub lines: Vec<String>,
    /// The word bank, in alphabetical order (a cloze's words in blank order would give the
    /// answer away). Never with a sentence starter (T3: a bank is more support than a starter);
    /// a bank the version keeps from another form stays in the worksheet, unprinted.
    pub word_bank: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetBlock {
    pub id: String,
    pub kind: BlockKind,
    /// "A", "B" …; empty for the exit ticket.
    pub label: String,
    pub title: String,
    pub instructions: String,
    pub steps: Vec<String>,
    /// 「Follow the steps below.」 printed right above the numbered steps ([`STEPS_LEAD`]);
    /// empty when the block prints no steps.
    pub steps_lead: String,
    pub vocabulary: Vec<SheetWord>,
    pub supports: Vec<SheetSupport>,
    pub items: Vec<SheetItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teacher_notes: Option<String>,
    /// Teacher version only: 「Bloom：記憶 2、理解 1」 for the questions of this version, when any
    /// of them has a Bloom level.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bloom_summary: Option<String>,
    /// The block's pictures, printed after its instructions (filled in by
    /// `images::decorate`; absent when there are none).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<SheetImage>,
    /// The block's original paragraphs, printed when this version also prints a simplified text
    /// (T8: the rewrite is an aid, it never replaces the original). Empty otherwise.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub original_text: Vec<String>,
    /// The block's Glossary in this version (詞彙級別檢查「提供字義」), printed at the end of the
    /// block; absent when there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub glosses: Vec<SheetGloss>,
}

/// One printed Glossary entry: 「abandon (v.) 拋棄 — to leave and never come back」.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetGloss {
    pub word: String,
    pub pos: String,
    pub meaning_zh: String,
    pub definition_en: String,
    /// Overlay teacher version only: the base version does not print this entry.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub added: bool,
}

impl SheetGloss {
    /// The entry after its word: 「(v.) 拋棄 — to leave …」.
    pub fn text(&self) -> String {
        let mut out = String::new();
        if !self.pos.is_empty() {
            out.push_str(&format!("({}) ", self.pos));
        }
        out.push_str(&self.meaning_zh);
        if !self.definition_en.is_empty() {
            out.push_str(&format!(" — {}", self.definition_en));
        }
        out
    }
}

/// One picture of a printed block: the picture, or an empty box for the teacher to fill.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetImage {
    pub slot_id: String,
    /// queued | running | done | failed | skipped (removed slots are not printed)
    pub status: String,
    /// With `done`: `GET /api/worksheets/:id/images/:image_id`.
    pub image_id: Option<i64>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub alt: String,
    /// Printed under the picture ("" for none).
    pub caption: String,
    /// Made by the picture model (the teacher version labels it).
    pub ai_generated: bool,
    /// Teacher version only: what the picture is for (printed in an empty box).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// Teacher version only: why there is no picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The scaffold kind of a simplified text (「調整文本」, printed as 「Simplified text」).
pub const KIND_SIMPLIFIED: &str = "調整文本";

/// T8: a version that prints a simplified text keeps the original paragraphs beside it. Fills
/// `original_text` of every such block with the paragraphs it covers (all of them when it names
/// none). Applied by everything that prints a sheet and has the material (the sheet, the
/// exports, the kit); the projection itself does not carry the material.
pub fn keep_original_text(sheet: &mut Sheet, content: &Content, material: &Material) {
    for sb in &mut sheet.blocks {
        if !sb.supports.iter().any(|s| s.kind == KIND_SIMPLIFIED) {
            continue;
        }
        let ids: Vec<&str> = content
            .block(&sb.id)
            .map(|b| b.paragraph_ids.iter().map(String::as_str).collect())
            .unwrap_or_default();
        sb.original_text = material
            .paragraphs
            .iter()
            .filter(|p| ids.is_empty() || ids.contains(&p.id.as_str()))
            .map(|p| p.text.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
    }
}

/// 「列印時附上課文」 (issue #544): puts the material's paragraphs (trimmed, empty ones left out)
/// at the end of `sheet`, under the material's title (「Reading」 when it has none). Nothing when
/// the material has no text.
pub fn attach_text(sheet: &mut Sheet, material: &Material) {
    let paragraphs: Vec<String> = material
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.trim().to_string())
        .filter(|text| !text.is_empty())
        .collect();
    if paragraphs.is_empty() {
        return;
    }
    let title = material.title.trim();
    let title = if title.is_empty() { "Reading" } else { title };
    sheet.end_text = Some(SheetText {
        title: title.to_string(),
        paragraphs,
    });
}

/// The reading text printed at the end of an export when the teacher asks for it (「列印時附上課文」,
/// issue #544): the material's title and its paragraphs, numbered on paper.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SheetText {
    pub title: String,
    pub paragraphs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Sheet {
    pub title: String,
    pub level: Level,
    pub audience: Audience,
    /// The neutral code this version carries on paper, 「A」「B」「C」 (T9: students never see the
    /// level's name); `null` when the worksheet has only one version.
    pub version_code: Option<String>,
    /// Teacher version of a 差異化學習單 only: why the versions differ (分層說明).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiering_note: Option<String>,
    /// Teacher version only: one sentence on why the work is arranged this way for the class
    /// (設計理由).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub design_reason: Option<String>,
    pub objectives: Vec<String>,
    pub blocks: Vec<SheetBlock>,
    /// 句型學習單 (自己找規則): the rule, printed after everything else on a page of its own;
    /// absent on every other sheet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_page: Option<SheetBlock>,
    /// 字詞表放在學習單最後: the word tables of the blocks, as one table printed after the last
    /// block (a word listed in two blocks once). Empty when the tables stay in their blocks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub end_words: Vec<SheetWord>,
    /// The overlay teacher version's summary card ([`super::overlay`]); absent on every other
    /// sheet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay: Option<super::OverlaySummary>,
    /// 「列印時附上課文」: the reading text after everything else; only on an export that asks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_text: Option<SheetText>,
}

impl Sheet {
    /// Every block the sheet prints, the last page's included.
    pub fn all_blocks(&self) -> impl Iterator<Item = &SheetBlock> {
        self.blocks.iter().chain(&self.last_page)
    }

    pub fn all_blocks_mut(&mut self) -> impl Iterator<Item = &mut SheetBlock> {
        self.blocks.iter_mut().chain(&mut self.last_page)
    }
}

/// Whether `level` prints the questions' own sentence frames: the versions that print the
/// block's frames (基礎版 and 一般版, [`scaffold_levels`]: support is greatest in 基礎版 and least
/// in 進階版), and 進階版 when it is the only kind of version there is (a frame is never lost).
pub fn frame_shown(level: Level, selected: &[Level]) -> bool {
    level != Level::Advanced || !selected.iter().any(|l| *l != Level::Advanced)
}

/// Whether `level` prints the questions' hints: the lowest of the worksheet's versions, where
/// support is greatest (基礎版 when there is one). A 閱讀理解題 of one version (一般版) prints its
/// hints there instead of writing hints that no version prints. No versions set (older
/// worksheets): 一般版.
pub fn hint_shown(level: Level, selected: &[Level]) -> bool {
    level == selected.iter().copied().min().unwrap_or(Level::Standard)
}

/// One version's support, as printed; `None` when it gives none.
pub(super) fn item_support(tier: &crate::worksheet::ItemTier) -> Option<SheetItemSupport> {
    if tier.support_kind == SupportKind::None {
        return None;
    }
    let lines: Vec<String> = tier
        .support
        .iter()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let mut word_bank: Vec<String> = if tier.support_kind == SupportKind::SentenceStarter {
        Vec::new()
    } else {
        tier.word_bank
            .iter()
            .map(|w| w.trim().to_string())
            .filter(|w| !w.is_empty())
            .collect()
    };
    word_bank.sort_by_key(|w| w.to_lowercase());
    (!lines.is_empty() || !word_bank.is_empty()).then(|| SheetItemSupport {
        kind: tier.support_kind,
        heading: tier.support_kind.heading(),
        lines,
        word_bank,
    })
}
