mod document;
mod kinds;
mod labels_settings;
mod rules;
#[cfg(test)]
mod tests;

pub(crate) use document::pick_meaning;
pub use document::{
    columns_from_prompt, parse_word_list, uses_choices, BankWord, Block, Chosen, ClassDesign,
    Content, Gloss, Item, ItemTable, Objective, Practice, Scaffold, SuppliedMaterial, Vocab,
    VocabLang, WordBank, GLOSS_DEFINITION_CHARS, GLOSS_MEANING_CHARS, GLOSS_POS_CHARS,
    GLOSS_WORD_CHARS, MAX_BANK_WORDS, MAX_GLOSSES, MAX_SCAFFOLD_HEADING_CHARS, MAX_TABLE_COLUMNS,
    MAX_TABLE_ROWS, TABLE_ROWS,
};
pub use kinds::{
    check_counts, normalise_bloom_levels, Bloom, Family, ItemTier, OrganizerKind, Output,
    SupportKind, DEFAULT_COMPREHENSION_COUNT, DEFAULT_TIERED_COUNT, MAX_CELLS, MAX_LEVEL_COUNT,
    QUESTION_COUNT_RANGE,
};
pub(crate) use labels_settings::normalise_levels;
pub use labels_settings::{
    exit_kind_from_label, exit_kind_label, info_function_from_label, info_function_label,
    student_tasks, task_for_function, AnswerFormat, Audience, BaseBlock, BaseQuestion, BasedOn,
    BlockKind, Brief, Level, Origin, ScaffoldType, SeedExit, SeedTask, Settings, SettingsPatch,
    ANSWER_FORMATS, BASE_MAX_BLOCKS, BASE_MAX_QUESTIONS, EXIT_PURPOSES, FMT_BLANK, FMT_CHOICE,
    FMT_MATCHING, FMT_ORGANIZER, FMT_PARAGRAPH, FMT_SHORT, FMT_TABLE, FMT_TRUE_FALSE,
    FORBIDDEN_LABELS, GENERATION_OPTIONS, GEN_EXAMPLE, GEN_FRAMES, GEN_GUIDING, GEN_OBJECTIVES,
    GEN_WARMUP, GEN_WORD_LIST, INFO_FUNCTIONS, INSTRUCTIONAL_KINDS, KIND_EXAMPLE, KIND_FRAMES,
    KIND_GUIDING, KIND_STEPS, KIND_WORD_LIST, MATERIAL_TYPES, MAX_BLOCKS, MAX_ITEMS, MAX_LIST,
    MAX_REMOVED_SCAFFOLDS, MAX_TITLE_CHARS, MINUTES_RANGE, PROCEDURAL_KINDS, STUDENT_TASK_GROUPS,
    VERBAL_KINDS,
};
pub(crate) use rules::material_types_for;
pub use rules::{
    auto_filename, auto_title, exit_count, item_budget, resolve, safe_filename, suggest_direct,
    vocab_count,
};
