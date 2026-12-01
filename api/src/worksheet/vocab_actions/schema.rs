//! What the model writes and what the teacher gets back, with the schemas of the two calls.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::schema::{enum_of, obj, s_max};

use super::{Place, MODEL_DEFINITION_CHARS, MODEL_MEANING_CHARS, MODEL_POS_CHARS, WORD_CHARS};

// ---------------------------------------------------------------- what the model writes

#[derive(Debug, Clone, Deserialize)]
pub struct RawGlosses {
    pub glosses: Vec<RawGloss>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawGloss {
    pub word: String,
    #[serde(default)]
    pub pos: String,
    #[serde(default)]
    pub meaning_zh: String,
    #[serde(default)]
    pub definition_en: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawReplace {
    #[serde(default)]
    pub words: Vec<RawWordHint>,
    pub sentences: Vec<RawSentence>,
}

/// The word the model mostly uses instead (shown to the teacher as a hint only).
#[derive(Debug, Clone, Deserialize)]
pub struct RawWordHint {
    pub word: String,
    #[serde(default)]
    pub replacement: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawSentence {
    pub id: String,
    #[serde(default)]
    pub rewritten: String,
}

/// `worksheet_vocab_gloss`: one entry per word, `word` from the words asked about, then `pos`,
/// `meaning_zh` (one line) and `definition_en`; every string bounded.
pub fn gloss_schema(bases: &[String]) -> Value {
    let words: Vec<&str> = bases.iter().map(String::as_str).collect();
    obj(vec![(
        "glosses",
        json!({
            "type": "array",
            "items": obj(vec![
                ("word", enum_of(&words)),
                ("pos", s_max(MODEL_POS_CHARS)),
                ("meaning_zh", s_max(MODEL_MEANING_CHARS)),
                ("definition_en", s_max(MODEL_DEFINITION_CHARS)),
            ]),
            "minItems": words.len(),
            "maxItems": words.len(),
        }),
    )])
}

/// The longest rewrite of a sentence the schema allows.
pub(super) fn rewrite_chars(original: &str) -> usize {
    (original.chars().count() + 60).min(800)
}

/// `worksheet_vocab_replace`: first one entry per word (`word` from the words, the
/// `replacement` it mostly uses), then one entry per sentence (`id` from the sentences, the
/// sentence written again); every string bounded.
pub fn replace_schema(bases: &[String], places: &[Place]) -> Value {
    let words: Vec<&str> = bases.iter().map(String::as_str).collect();
    let ids: Vec<&str> = places.iter().map(|p| p.id.as_str()).collect();
    let longest = places
        .iter()
        .map(|p| rewrite_chars(&p.original))
        .max()
        .unwrap_or(200);
    obj(vec![
        (
            "words",
            json!({
                "type": "array",
                "items": obj(vec![
                    ("word", enum_of(&words)),
                    ("replacement", s_max(WORD_CHARS)),
                ]),
                "minItems": words.len(),
                "maxItems": words.len(),
            }),
        ),
        (
            "sentences",
            json!({
                "type": "array",
                "items": obj(vec![
                    ("id", enum_of(&ids)),
                    ("rewritten", s_max(longest)),
                ]),
                "minItems": ids.len(),
                "maxItems": ids.len(),
            }),
        ),
    ])
}

// ---------------------------------------------------------------- what the teacher gets

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GlossSuggestion {
    pub pos: String,
    pub meaning_zh: String,
    pub definition_en: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WordSuggestion {
    pub base: String,
    /// The call that wrote it (for `teacher_decisions`); `null` when none did.
    pub interaction_id: Option<i64>,
    /// 提供字義
    pub gloss: Option<GlossSuggestion>,
    /// 換字: the word the rewrites mostly use (a hint; checked to be within the level).
    pub replacement: Option<String>,
    /// 換字: the sentences ([`Suggestions::places`]) that have this word.
    pub places: Vec<String>,
    /// What the code set aside, in the teacher's words.
    pub notes: Vec<String>,
}

impl WordSuggestion {
    /// A word with nothing suggested for it yet.
    pub(super) fn new(base: &str) -> Self {
        Self {
            base: base.to_string(),
            interaction_id: None,
            gloss: None,
            replacement: None,
            places: Vec::new(),
            notes: Vec::new(),
        }
    }
}

/// One sentence 換字 rewrites, before → after.
#[derive(Debug, Clone, Serialize)]
pub struct PlaceSuggestion {
    #[serde(flatten)]
    pub place: Place,
    /// The sentence written again; `null` when no rewrite passed the checks.
    pub rewritten: Option<String>,
    /// The call that wrote it.
    pub interaction_id: Option<i64>,
    /// Why there is none.
    pub problem: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Suggestions {
    pub action: String,
    /// `shown` (at least one word has a suggestion) | `blocked` | `timeout` | `error` | `disabled`
    pub status: &'static str,
    pub message: Option<String>,
    /// The last call made.
    pub interaction_id: Option<i64>,
    /// In the order asked.
    pub words: Vec<WordSuggestion>,
    /// 換字 only: every sentence, in worksheet order.
    pub places: Vec<PlaceSuggestion>,
}
