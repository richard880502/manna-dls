//! 詞彙級別檢查：處理超出級別的字 (docs/API.md「詞彙級別檢查：處理超出級別的字」).
//!
//! For each word above the target level the teacher chooses 提供字義 (keep the word, add its
//! meaning to the block's Glossary), 換字 or 不處理. Meanings come from one bounded model call
//! for all the chosen words (the 參考詞彙表 has levels and parts of speech but no meanings).
//!
//! 換字 works on sentences, not on word forms: swapping a form in place gave ungrammatical text
//! (「according to the text」→「as said to the text」). Every sentence 換字 may change is sent
//! whole, and the model writes it again with as small a change as it can; the server keeps a
//! rewrite only when every word it adds is within the target level, the word is gone, and the
//! change stays near the word ([`check_rewrite`]). The teacher sees each sentence before → after,
//! can untick any, and applying writes exactly what was shown, as one new worksheet version
//! (`cause = "vocabulary"`) through the same version-and-history path as the other edits, so
//! 「復原上一版」 works per block.
//!
//! What 換字 never changes: the reading text itself (it is not part of the worksheet), the key
//! words the lesson teaches (字詞表), word banks (they are the answers), a simplified text
//! (調整文本 is the reading text rewritten), the title and the objectives, picture captions,
//! and a word in quotation marks (it names the word or quotes the text).

use serde::{Deserialize, Serialize};

pub const KEY_GLOSS: &str = "worksheet_vocab_gloss";
pub const KEY_REPLACE: &str = "worksheet_vocab_replace";
pub const SCAFFOLD: &str = "SC-WS-VOCAB";
pub const SCHEMA_GLOSS: &str = "worksheet_vocab_gloss";
pub const SCHEMA_REPLACE: &str = "worksheet_vocab_replace";

/// Most words in one suggestion request (one model call).
pub const MAX_WORDS: usize = 20;
/// Most sentences one 換字 request rewrites (one model call).
pub const MAX_PLACES: usize = 40;
/// Words a replacement hint may have (`give up`).
pub const MAX_REPLACEMENT_WORDS: usize = 3;
/// A rewrite may change at most this many words of the original per occurrence of a word to
/// avoid (「according to」 is two)…
pub const CHANGED_PER_OCCURRENCE: usize = 2;
/// …and add at most this many per occurrence (plus one).
pub const ADDED_PER_OCCURRENCE: usize = 3;
/// A change must start or end within this many tokens of a word to avoid.
pub const CHANGE_WINDOW: usize = 3;
const WORD_CHARS: usize = 40;
const MODEL_MEANING_CHARS: usize = 30;
const MODEL_DEFINITION_CHARS: usize = 120;
const MODEL_POS_CHARS: usize = 12;
const BASE_TEMPERATURE: f32 = 0.3;

pub const MSG_STALE: &str = "學習單在這次分析之後改過了，請重新分析，再處理超出級別的字。";
pub const MSG_RUNNING: &str = "Manna 正在產生這份學習單，好了之後再處理。";

/// The Glossary entries go to this version only, or to every version that prints the word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GlossScope {
    #[default]
    Level,
    All,
}

mod apply;
mod checks;
mod fields;
mod schema;
mod suggest;
#[cfg(test)]
mod tests;

pub use apply::*;
pub use checks::*;
pub use fields::*;
pub use schema::*;
pub use suggest::*;
