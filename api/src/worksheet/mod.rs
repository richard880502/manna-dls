//! 學習單產生器 (worksheet generator): the fixed option labels, the worksheet document and the
//! rules that turn the teacher's selections into what is generated. Contract: docs/API.md
//! 「Phase 2.3」; product rules: 《學習單產生器：教師選項與 SOP 整合規格》 §4–§9.
//!
//! The worksheet is one ordered list of blocks. The student and teacher versions of each level
//! (基礎版／一般版／進階版) are projections of it made in code ([`assemble::project`]): the three
//! levels share the objectives and the core items and differ only in which items and scaffolds
//! they show and how much room there is to answer (spec §5.4). In a 差異化學習單 every question is
//! in all three and carries its own support and answer per version ([`Item::tiers`]).

pub mod ai;
pub mod assemble;
pub mod bloom;
pub mod checks;
pub mod comments;
pub mod differentiate;
mod exam_items;
mod exam_read;
pub mod examples;
pub mod export;
pub mod fake;
pub mod frames;
pub mod from_text;
pub mod history;
pub mod images;
pub mod key_vocab;
pub mod material;
pub mod model;
pub mod organizer;
pub mod pattern_suggest;
pub mod restore;
pub mod revise;
pub mod schemas;
pub mod sharing;
pub mod store;
pub mod table;
pub mod task_marks;
pub mod task_words;
pub mod template;
pub mod thumbnail;
pub mod tiered;
pub mod vocab;
pub mod vocab_actions;
pub mod word_suggest;
pub mod words;

use crate::validation::MAX_ID_CHARS;
pub use material::Material;
pub use model::{
    auto_filename, auto_title, check_counts, columns_from_prompt, exit_count, exit_kind_from_label,
    exit_kind_label, info_function_from_label, info_function_label, item_budget,
    normalise_bloom_levels, parse_word_list, pattern_filename, pattern_title, resolve,
    safe_filename, student_tasks, suggest_direct, task_for_function, uses_choices, vocab_count,
    vocabulary_filename, vocabulary_title, AnswerFormat, Audience, BankWord, Block, BlockKind,
    Bloom, Brief, Chosen, ClassDesign, Content, Family, Gloss, Item, ItemTable, ItemTier, Level,
    Objective, OrganizerKind, Origin, Output, PictureAsk, PicturePlace, Practice, Scaffold,
    ScaffoldType, SeedExit, SeedTask, Settings, SettingsPatch, SuppliedMaterial, SupportKind,
    Vocab, VocabLang, WordBank, ANSWER_FORMATS, DEFAULT_COMPREHENSION_COUNT, DEFAULT_TIERED_COUNT,
    EXIT_PURPOSES, FMT_BLANK, FMT_CHOICE, FMT_MATCHING, FMT_ORGANIZER, FMT_PARAGRAPH, FMT_SHORT,
    FMT_TABLE, FMT_TRUE_FALSE, FORBIDDEN_LABELS, GENERATION_OPTIONS, GEN_EXAMPLE, GEN_FRAMES,
    GEN_GUIDING, GEN_OBJECTIVES, GEN_WARMUP, GEN_WORD_LIST, GLOSS_DEFINITION_CHARS,
    GLOSS_MEANING_CHARS, GLOSS_POS_CHARS, GLOSS_WORD_CHARS, INFO_FUNCTIONS, INSTRUCTIONAL_KINDS,
    KIND_EXAMPLE, KIND_FRAMES, KIND_GUIDING, KIND_STEPS, KIND_WORD_LIST, MAX_BANK_WORDS,
    MAX_BLOCKS, MAX_CELLS, MAX_GLOSSES, MAX_ITEMS, MAX_LEVEL_COUNT, MAX_LIST, MAX_NOTES_CHARS,
    MAX_REMOVED_SCAFFOLDS, MAX_SCAFFOLD_HEADING_CHARS, MAX_TABLE_COLUMNS, MAX_TABLE_ROWS,
    MAX_TITLE_CHARS, MINUTES_RANGE, PROCEDURAL_KINDS, QUESTION_COUNT_RANGE, STUDENT_TASK_GROUPS,
    TABLE_ROWS, VERBAL_KINDS,
};
pub use model::{
    normalise_examples, source_mark, split_options, still_hold, Credit, ExampleKind, RealExample,
    RealSource, MAX_PATTERN_PICKS, MAX_WORD_PICKS, MSG_NO_KEY,
};
pub use model::{
    normalise_extras, normalise_words, WordExtra, WordStep, MAX_SHEET_WORDS, MSG_NEED_WORDS,
    SHEET_PHRASE_WORDS, SHEET_WORD_CHARS,
};
pub(crate) use model::{normalise_levels, pick_meaning};
pub use model::{
    ExampleSource, PatternApproach, PatternAsk, PatternExample, PatternMemo, PatternStep,
    MAX_PATTERN_EXAMPLES, MSG_EXAMPLE_LONG, MSG_NEED_PATTERN, MSG_NEED_RULE, MSG_PATTERN_LONG,
    MSG_RULE_LONG, MSG_TOO_MANY_EXAMPLES, PATTERN_CHARS, PATTERN_EXAMPLE_CHARS, PATTERN_RULE_CHARS,
};
pub use organizer::Organizer;
