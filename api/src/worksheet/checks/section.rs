//! A block made from a template, and one block revised.

use super::items::{
    blank_check, choice_rule, matching_rule, true_false_check, ChoiceFault, ChoiceRule,
};
use super::supports::{section_item, section_text_checks};
use super::{
    clean, contains_answer, normalize_choice, Eval, ObjectiveCopy, Tally, CHECK_NOT_AN_OBJECTIVE,
};
use crate::syllables;
use crate::worksheet::organizer::Organizer;
use crate::worksheet::table::RawTable;
use crate::worksheet::Bloom;
use crate::worksheet::{FMT_CHOICE, FMT_MATCHING};

// ---------------------------------------------------------------- a block made from a template

/// One block generated from a template section (instructions may be Chinese: the template's
/// instruction language decides, so there is no English-only check here).
pub struct SectionCtx<'a> {
    /// The new material, paragraphs joined.
    pub passage: &'a str,
    pub item_count: usize,
    pub needs_external: bool,
    /// The section's schema asked for a table (表格整理 may be among its formats).
    pub tables_asked: bool,
    /// Headings and row labels of those tables are student-facing English (a revision of a
    /// worksheet), so a Chinese one is refused.
    pub english_tables: bool,
    /// The sheet's learning objectives ([`objective_lines`]): no question may copy one so that it
    /// gives the answer away ([`copied_objective`], [`CHECK_NOT_AN_OBJECTIVE`]).
    pub objectives: &'a [String],
}

#[cfg(test)]
impl<'a> SectionCtx<'a> {
    /// A section that asks for nothing outside the passage, no table and has no objectives.
    pub(crate) fn plain(passage: &'a str, item_count: usize) -> Self {
        Self {
            passage,
            item_count,
            needs_external: false,
            tables_asked: false,
            english_tables: false,
            objectives: &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanSectionItem {
    pub answer_format: String,
    pub prompt: String,
    pub options: Vec<String>,
    pub answer: String,
    /// The answer's verbatim support in the material, when there is one (teacher version).
    pub evidence: Option<String>,
    /// The Bloom level the model gave the item (template blocks, prompt version 2); `None`
    /// when it gave none or a value outside the six.
    pub bloom: Option<Bloom>,
    /// 圖像組織: the cleaned organizer (`None` for other formats and when none was written).
    pub organizer: Option<Organizer>,
    /// 表格整理: the cleaned table (`None` for other formats and when the schema had none).
    pub table: Option<RawTable>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanSection {
    pub title: String,
    pub instructions: String,
    pub scaffold: String,
    pub items: Vec<CleanSectionItem>,
}

/// The checks `section_core` reports against, shared with the template section.
pub(super) const SECTION_CHECKS: [&str; 9] = [
    "labels_from_spec_sets",
    "items_wellformed",
    "organizer_wellformed",
    "answer_not_in_prompt",
    CHECK_NOT_AN_OBJECTIVE,
    "item_count_within_template",
    "has_items",
    "no_invented_material",
    "syllables_match_dictionary",
];

/// Text that names a resource from outside the material: a web address or a video site.
pub(super) fn names_a_resource(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "http://", "https://", "www.", "youtube", "youtu.be", "ted.com", ".com/", ".org/",
    ]
    .iter()
    .any(|k| t.contains(k))
}

pub(super) fn described(corrections: &[syllables::Correction]) -> String {
    corrections
        .iter()
        .map(|c| format!("{} → {}", c.written, c.dictionary))
        .collect::<Vec<_>>()
        .join("、")
}

/// Puts the dictionary's syllable division in an item's answer (the model gets these wrong:
/// "dra-ma-tic" for dra-mat-ic). A choice item's answer has to stay one of its options, so it
/// moves to the option the dictionary agrees with; when no option does, the item is dropped.
/// Returns whether the item is kept.
pub(super) fn syllable_answer_from_dictionary(
    item: &mut CleanSectionItem,
    iname: &str,
    t: &mut Tally,
) -> bool {
    if item.answer_format == FMT_CHOICE {
        if matches!(syllables::check(item.answer.trim()), Some(Err(_))) {
            let right = item
                .options
                .iter()
                .find(|o| matches!(syllables::check(o.trim()), Some(Ok(()))))
                .cloned();
            match right {
                Some(option) => {
                    t.fixed(
                        "syllables_match_dictionary",
                        format!("{iname} 的答案 {} 與字典不同，改選 {option}", item.answer),
                        "依字典改正",
                    );
                    item.answer = option;
                }
                None => {
                    t.fail(
                        "syllables_match_dictionary",
                        format!("{iname} 的選項裡沒有字典的音節劃分（{}）。", item.answer),
                        "拿掉這一題",
                    );
                    return false;
                }
            }
        }
        return true;
    }
    let (fixed, corrections) = syllables::correct(&item.answer);
    if !corrections.is_empty() {
        t.fixed(
            "syllables_match_dictionary",
            format!("{iname} 的音節劃分與字典不同：{}", described(&corrections)),
            "依字典改正",
        );
        item.answer = fixed;
    }
    true
}

/// The checks every generated item shares: a prompt, a well-formed choice item (a bare letter
/// answer "B" names the option in that position; at least 2 distinct options; the answer is one
/// of them), a matching item with options, and no answer in the stem. Records what failed;
/// returns whether the item is kept.
pub(super) fn item_checks(item: &mut CleanSectionItem, iname: &str, t: &mut Tally) -> bool {
    if item.prompt.is_empty() {
        t.fail(
            "items_wellformed",
            format!("{iname} 的題目是空的。"),
            "拿掉這一題",
        );
        return false;
    }
    let answer = item.answer.clone();
    blank_check(
        &mut item.answer_format,
        &mut item.prompt,
        &answer,
        iname,
        "prompt",
        t,
    );
    true_false_check(
        &mut item.answer_format,
        &mut item.prompt,
        &mut item.options,
        Some(&mut item.answer),
        (iname, "prompt"),
        t,
    );
    if item.answer_format == FMT_CHOICE {
        normalize_choice(&mut item.options, &mut item.answer);
        let wrong = match choice_rule(&item.options, Some(&item.answer), ChoiceRule::AtLeast(2)) {
            Ok(()) => None,
            Err(ChoiceFault::Options) => Some("要有至少 2 個不重複的選項"),
            Err(ChoiceFault::Answer) => Some("的 answer 必須與其中一個選項完全相同"),
        };
        if let Some(wrong) = wrong {
            t.fail(
                "items_wellformed",
                format!("{iname}（選擇題）{wrong}。"),
                "拿掉這一題",
            );
            return false;
        }
    }
    if item.answer_format == FMT_MATCHING && !matching_rule(&item.options, 2) {
        t.fail(
            "items_wellformed",
            format!("{iname}（配對題）的 options 至少要 2 個。"),
            "拿掉這一題",
        );
        return false;
    }
    if contains_answer(&item.prompt, &item.answer) {
        t.fail(
            "answer_not_in_prompt",
            format!("{iname} 的題幹直接寫出了答案。"),
            "拿掉這一題",
        );
        return false;
    }
    true
}

/// Checks one generated template block: fixed answer-format labels, well-formed closed items
/// (a choice item's answer is one of its options), no answer in the stem, at most the
/// section's item count, at least one item, and, for a block that needs the teacher's own
/// material, no named or invented resource. An answer quoted from the material gets that quote
/// as its evidence (material grounding for the teacher version).
pub fn evaluate_section(
    raw: &crate::worksheet::schemas::RawSectionOut,
    ctx: &SectionCtx<'_>,
) -> Eval<CleanSection> {
    let mut t = Tally::new(SECTION_CHECKS);
    let (out, _) = section_core(raw, ctx, &mut t);
    finish_section(out, ctx, t, |out| out)
}

/// The title, instructions, scaffold text and items of a generated block, cleaned and checked
/// (see [`evaluate_section`]); also whether the block is about syllables.
pub(super) fn section_core(
    raw: &crate::worksheet::schemas::RawSectionOut,
    ctx: &SectionCtx<'_>,
    t: &mut Tally,
) -> (CleanSection, bool) {
    let mut out = CleanSection {
        title: clean(&raw.title),
        instructions: clean(&raw.instructions),
        scaffold: clean(&raw.scaffold),
        items: Vec::new(),
    };
    let syllable_section = syllables::mentions_syllables(&out.title)
        || syllables::mentions_syllables(&out.instructions);
    section_text_checks(
        [
            ("title", &mut out.title),
            ("instructions", &mut out.instructions),
            ("scaffold", &mut out.scaffold),
        ],
        syllable_section,
        ctx,
        t,
    );
    let copy = ObjectiveCopy::new(ctx.objectives, ctx.passage);
    for (ii, it) in raw.items.iter().enumerate() {
        let iname = format!("第 {} 題", ii + 1);
        if let Some(item) = section_item(it, &iname, syllable_section, (ctx, &copy), t) {
            out.items.push(item);
        }
    }
    (out, syllable_section)
}

/// At most the section's item count (the first ones), at least one item.
pub(super) fn finish_section<T>(
    mut out: CleanSection,
    ctx: &SectionCtx<'_>,
    mut t: Tally,
    wrap: impl FnOnce(CleanSection) -> T,
) -> Eval<T> {
    if out.items.len() > ctx.item_count {
        t.fixed(
            "item_count_within_template",
            format!(
                "交出 {} 題，版型這一區是 {} 題。",
                out.items.len(),
                ctx.item_count
            ),
            "只留前面幾題",
        );
        out.items.truncate(ctx.item_count);
    }
    if out.items.is_empty() {
        t.fail(
            "has_items",
            "沒有交出可以用的題目；這一區至少要有 1 題。".to_string(),
            "",
        );
        return t.finish(None);
    }
    t.finish(Some(wrap(out)))
}

// ---------------------------------------------------------------- one block revised (逐區修改)

const REVISION_CHECKS: [&str; 7] = [
    "labels_from_spec_sets",
    "items_wellformed",
    "organizer_wellformed",
    "answer_not_in_prompt",
    CHECK_NOT_AN_OBJECTIVE,
    "no_invented_material",
    "syllables_match_dictionary",
];

/// What `worksheet_block_revise` wrote for one block, before it is merged with the block.
pub struct RevisionDraft<'a> {
    /// The new title and instructions; `None` when the model left them unchanged.
    pub title: Option<&'a str>,
    pub instructions: Option<&'a str>,
    /// The block's title and instructions as they will read (to tell a section about syllables).
    pub effective_title: &'a str,
    pub effective_instructions: &'a str,
    /// The items the model modified or added, with the name the model knows them by ("Q2",
    /// "新增的第 1 題"). Items it kept are the teacher's and are never checked here.
    pub items: Vec<(String, &'a crate::worksheet::schemas::RawOutItem)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CleanRevision {
    pub title: Option<String>,
    pub instructions: Option<String>,
    /// One entry per item of the draft, in order: the cleaned item, or `None` when it failed.
    pub items: Vec<Option<CleanSectionItem>>,
}

/// Checks a block revision the way [`evaluate_section`] checks a template block, item by item,
/// keeping the position of every item so the caller can tell which change failed (and keep the
/// original there). There is no item-count or has-items check: the kept items are the block's.
pub fn evaluate_revision(draft: &RevisionDraft<'_>, ctx: &SectionCtx<'_>) -> Eval<CleanRevision> {
    let mut t = Tally::new(REVISION_CHECKS);
    let mut title = draft.title.map(clean);
    let mut instructions = draft.instructions.map(clean);
    let syllable_section =
        syllables::mentions_syllables(title.as_deref().unwrap_or(draft.effective_title))
            || syllables::mentions_syllables(
                instructions
                    .as_deref()
                    .unwrap_or(draft.effective_instructions),
            );
    let mut scratch = (String::new(), String::new());
    section_text_checks(
        [
            ("title", title.as_mut().unwrap_or(&mut scratch.0)),
            (
                "instructions",
                instructions.as_mut().unwrap_or(&mut scratch.1),
            ),
        ],
        syllable_section,
        ctx,
        &mut t,
    );
    let copy = ObjectiveCopy::new(ctx.objectives, ctx.passage);
    let items = draft
        .items
        .iter()
        .map(|(name, it)| section_item(it, name, syllable_section, (ctx, &copy), &mut t))
        .collect();
    t.finish(Some(CleanRevision {
        title,
        instructions,
        items,
    }))
}
