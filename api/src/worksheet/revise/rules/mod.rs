use super::{NEW, REPLY_CHARS};
use crate::worksheet::words::{occurs_in, valid_word, WORD_CHARS};
use crate::worksheet::AnswerFormat;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::super::checks::{
    evaluate_revision, item_frame, CleanSectionItem, RevisionDraft, SectionCtx, ITEM_FRAME_CHARS,
};
use super::super::comments::{Comment, Field};
use super::super::images::actions::{self, RawPictureAction};
use super::super::material::MaterialParagraph as Paragraph;
use super::super::template::{
    ITEM_ANSWER_CHARS, ITEM_OPTIONS, ITEM_OPTION_CHARS, ITEM_PROMPT_CHARS, MSG_EXTERNAL,
    SECTION_INSTRUCTIONS_CHARS, SECTION_TITLE_CHARS,
};
use super::super::Bloom;
use super::super::{
    Block, Gloss, Item, Level, Origin, Scaffold, ScaffoldType, Vocab, ANSWER_FORMATS, KIND_EXAMPLE,
    KIND_FRAMES, KIND_GUIDING, KIND_STEPS, KIND_WORD_LIST, MAX_ID_CHARS, MAX_ITEMS, MAX_LIST,
};
use crate::ai::schema::{enum_of, obj, s_max, strings_max};
use crate::text::clean_text;
use crate::vocabulary::Lexicon;
use crate::worksheet::schemas::RawOutItem;

mod wire;
pub use wire::{
    code, gloss_code, max_items, max_tokens, scaffold_code, schema, word_code, Extras,
    RawBlockRevision, RawGlossEdit, RawRevisedItem, RawScaffoldEdit, RawWordEdit, ACTIONS,
    ADDABLE_KINDS, FRAME_REMOVE, MAX_STEPS, MEANING_CHARS, SCAFFOLD_CONTENT_CHARS,
    SCAFFOLD_STEP_CHARS,
};
use wire::{index_of, index_with, revised_frame, MAX_ADDED};

mod scope;
pub use scope::Scope;

mod merge;
pub use merge::{asks_for_frames, false_absences, frames_ok, merge, MergeCtx, Merged};

mod changes;
pub use changes::{changes, Changes, ExtraChange, ItemChange};

#[cfg(test)]
mod tests;
