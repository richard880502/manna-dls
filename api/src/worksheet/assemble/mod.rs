//! Assembly in code (docs/LLM_VALIDATION.md section 10: the worksheet is put together by the
//! program, not by the model). The checked outputs of the steps become blocks; the order
//! (warm-up first, activity blocks in paragraph order, exit ticket last), the item numbers, the
//! differences between the versions and the student / teacher split are all decided here, so
//! they cannot go wrong the way a model-written sheet can: an answer has no place to appear in
//! a student sheet.

mod blocks;
mod labels;
mod overlay;
mod project;
mod rules;
mod sheet;
mod support_layout;
mod terms;
#[cfg(test)]
mod tests;
mod text_units;

pub use blocks::*;
pub use labels::*;
pub use overlay::*;
pub use project::*;
pub use rules::*;
pub use sheet::*;
pub use support_layout::*;
pub use terms::*;
pub use text_units::*;

pub const WARMUP_ID: &str = "warmup";
pub const EXIT_ID: &str = "exit";
