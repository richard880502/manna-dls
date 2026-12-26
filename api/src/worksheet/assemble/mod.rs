//! Assembly in code (docs/LLM_VALIDATION.md section 10: the worksheet is put together by the
//! program, not by the model). The checked outputs of the steps become blocks; the order
//! (warm-up first, activity blocks in paragraph order, exit ticket last), the item numbers, the
//! differences between the versions and the student / teacher split are all decided here, so
//! they cannot go wrong the way a model-written sheet can: an answer has no place to appear in
//! a student sheet.

mod blocks;
mod labels;
mod overlay;
pub mod pattern_sheet;
mod project;
mod real_examples;
mod repeats;
mod review;
mod rules;
mod sheet;
mod support_layout;
mod terms;
#[cfg(test)]
mod tests;
mod text_units;
mod vocab_exams;
pub mod vocab_extras;
pub mod vocab_phrases;
pub mod vocab_sheet;

pub use blocks::{activity_block, exit_block, lift_frames, placeholder, target_of, warmup_block};
pub(crate) use labels::letter;
pub use labels::{
    choice_of, option_label, printed_answer, printed_option, support_heading, without_heading,
    without_option_label, SUPPORT_FALLBACK, SUPPORT_HEADINGS,
};
pub use overlay::{overlay, AddedKind, AddedMark, AddedPart, OverlayCount, OverlaySummary};
#[cfg(test)]
use project::renumber_refs;
pub use project::{project, STEPS_LEAD};
pub use repeats::drop_repeated_steps;
pub use review::{note_missing_formats, settle_review};
pub use rules::{
    answer_lines, attach_scaffolds, auto_steps, frames_wanted, hints_wanted, item_levels,
    scaffold_levels, selected_kinds, ANSWER_LINES,
};
pub use sheet::{
    attach_text, frame_shown, hint_shown, keep_original_text, Sheet, SheetBlock, SheetGloss,
    SheetImage, SheetItem, SheetItemSupport, SheetSupport, SheetTable, SheetText, SheetWord,
    KIND_SIMPLIFIED,
};
pub use support_layout::{layout_of, SupportField, SupportLayout};
pub use terms::{blocks_text, unify_terms};
pub use text_units::{bank_text, block_name, text_units, TextUnit, UnitKind};

pub const WARMUP_ID: &str = "warmup";
pub const EXIT_ID: &str = "exit";
