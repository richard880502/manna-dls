//! 我的學習單版型 (worksheet templates): a teacher's own past worksheet, read as a reusable
//! design. Contract: docs/API.md「Phase 2.5：我的學習單版型」; validated approach:
//! docs/WORKSHEET_TEMPLATE_PROBE.md (v4 extraction in two calls, gen2 one call per block).
//!
//! This module holds the template document ([`WsTemplate`]), its validation (a teacher's save
//! is checked against the spec's fixed label sets, like `WorksheetSettings`), the clean-up of
//! what the model extracted, the JSON schemas of the three model calls, the settings a template
//! implies and the expansion of a template into blocks for a given material. The extraction job
//! lives in [`extract`], storage in [`store`]; generation is part of the worksheet pipeline
//! (`worksheet::ai`).

pub mod extract;
pub mod store;

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::Bloom;
use super::{
    student_tasks, BlockKind, ScaffoldType, Settings, ANSWER_FORMATS, GENERATION_OPTIONS,
    GEN_OBJECTIVES, INSTRUCTIONAL_KINDS, KIND_EXAMPLE, KIND_FRAMES, KIND_GUIDING, KIND_STEPS,
    KIND_WORD_LIST, MAX_ID_CHARS, PROCEDURAL_KINDS, VERBAL_KINDS,
};
use crate::ai::schema::{b, enum_array, enum_of, integer, obj, s_max, strings_max};
use crate::text::clip_chars;
use crate::validation::max_chars;

// ---------------------------------------------------------------- limits and labels

pub const INSTRUCTION_LANGUAGES: [&str; 3] = ["英文", "中文", "中英並用"];
pub const MAX_SECTIONS: usize = 12;
pub const MAX_ITEM_COUNT: i64 = 12;
/// Most blocks a worksheet made from a template may have after per-paragraph expansion.
pub const MAX_BLOCKS: usize = 16;
pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_KIND_CHARS: usize = 200;
pub const MAX_PURPOSE_CHARS: usize = 300;
pub const MAX_TEXT_SCOPE_CHARS: usize = 100;
pub const MAX_INSTRUCTION_STYLE_CHARS: usize = 200;
pub const MAX_ITEM_PATTERNS: usize = 6;
pub const MAX_ITEM_PATTERN_CHARS: usize = 300;
pub const MAX_STYLE_NOTES: usize = 8;
pub const MAX_STYLE_NOTE_CHARS: usize = 200;
pub const MAX_HEADER_FIELDS: usize = 20;
pub const MAX_HEADER_FIELD_CHARS: usize = 100;
pub const MAX_SUPPORTS: usize = 6;
pub const MAX_SUPPORT_HEADING_CHARS: usize = 60;
pub const MAX_SUPPORT_PATTERN_CHARS: usize = 300;

/// What a block that needs the teacher's own material says (contract, verbatim).
pub const MSG_EXTERNAL: &str = "這一區需要你提供素材（例如影片或另一篇文章），Manna 不會自己編造。";

pub const OUTLINE_SCHEMA_NAME: &str = "worksheet_template_outline";
pub const DETAILS_SCHEMA_NAME: &str = "worksheet_template_details";
pub const SECTION_SCHEMA_NAME: &str = "worksheet_template_section";

/// Every scaffold kind of the spec (§3): verbal, instructional and procedural.
pub fn scaffold_kinds() -> Vec<&'static str> {
    VERBAL_KINDS
        .iter()
        .chain(INSTRUCTIONAL_KINDS.iter())
        .chain(PROCEDURAL_KINDS.iter())
        .copied()
        .collect()
}

/// Which of the three scaffold types a kind belongs to.
pub fn scaffold_type_of(kind: &str) -> Option<ScaffoldType> {
    [
        ScaffoldType::Verbal,
        ScaffoldType::Instructional,
        ScaffoldType::Procedural,
    ]
    .into_iter()
    .find(|t| t.kinds().contains(&kind))
}

mod document;
use document::keep_labels;
pub use document::{SupportRole, WsTemplate, WsTemplateSection, WsTemplateSupport};

mod raw;
pub use raw::{RawDetails, RawOutline, RawOutlineItem, RawSection, RawSupport};

mod schema;
pub use schema::{
    details_schema, outline_schema, section_out_schema, ITEM_ANSWER_CHARS, ITEM_OPTIONS,
    ITEM_OPTION_CHARS, ITEM_PROMPT_CHARS, SECTION_INSTRUCTIONS_CHARS, SECTION_SCAFFOLD_LINES,
    SECTION_SCAFFOLD_LINE_CHARS, SECTION_TITLE_CHARS,
};

mod cleanup;
pub use cleanup::{from_extraction, names_specific_paragraphs};

mod settings;
pub use settings::prefill_settings;

mod expand;
use expand::drop_header_section;
pub use expand::{plan_blocks, title_for, Target};

#[cfg(test)]
mod tests;
