use super::{
    actions, enum_of, item_frame, json, obj, s_max, strings_max, Block, Bloom, Deserialize,
    RawPictureAction, Value, ANSWER_FORMATS, ITEM_ANSWER_CHARS, ITEM_FRAME_CHARS, ITEM_OPTIONS,
    ITEM_OPTION_CHARS, ITEM_PROMPT_CHARS, KIND_EXAMPLE, KIND_FRAMES, KIND_GUIDING, KIND_STEPS,
    MAX_ITEMS, NEW, REPLY_CHARS, SECTION_INSTRUCTIONS_CHARS, SECTION_TITLE_CHARS, WORD_CHARS,
};
use crate::text::collapse_ws;

// ---------------------------------------------------------------- what the model writes

#[derive(Debug, Clone, Deserialize)]
pub struct RawRevisedItem {
    /// `Q1`, `Q2` … (a question of the block) or `new`.
    pub source: String,
    pub keep: bool,
    pub answer_format: String,
    pub prompt: String,
    pub options: Vec<String>,
    pub answer: String,
    pub bloom: String,
    /// The question's own sentence frame: "" = as it is, [`FRAME_REMOVE`] = none, else the
    /// frame the question has from now on. (Calls made before frames have none.)
    #[serde(default)]
    pub frame: String,
}

/// One scaffold of the block as the model writes it: `source` is `S1`… or `new`; what it does is
/// `action`. A scaffold the model does not list stays as it is.
#[derive(Debug, Clone, Deserialize)]
pub struct RawScaffoldEdit {
    pub source: String,
    /// `keep` | `change` | `remove`
    pub action: String,
    /// Only a new scaffold takes its kind from here; a stored one keeps its own.
    #[serde(default)]
    pub kind: String,
    /// The text of a language / instructional scaffold.
    #[serde(default)]
    pub content: String,
    /// The steps of a procedural scaffold.
    #[serde(default)]
    pub steps: Vec<String>,
}

/// One row of the word table (`W1`… or `new`).
#[derive(Debug, Clone, Deserialize)]
pub struct RawWordEdit {
    pub source: String,
    /// `keep` | `change` | `remove`
    pub action: String,
    /// Only a new row takes its word from here.
    #[serde(default)]
    pub word: String,
    #[serde(default)]
    pub meaning: String,
}

/// One entry of the Glossary (`G1`…): kept or removed, nothing else.
#[derive(Debug, Clone, Deserialize)]
pub struct RawGlossEdit {
    pub source: String,
    /// `keep` | `remove`
    pub action: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct RawBlockRevision {
    /// "" when unchanged.
    pub title: String,
    /// "" when unchanged.
    pub instructions: String,
    pub items: Vec<RawRevisedItem>,
    /// Scaffolds to change, remove or add (only the ones that change need to be listed).
    #[serde(default)]
    pub scaffolds: Vec<RawScaffoldEdit>,
    /// Rows of the word table to change, remove or add.
    #[serde(default)]
    pub words: Vec<RawWordEdit>,
    /// Entries of the Glossary to remove.
    #[serde(default)]
    pub glossary: Vec<RawGlossEdit>,
    /// Pictures to add, redraw or remove (proposals; run when the teacher accepts).
    #[serde(default)]
    pub picture_actions: Vec<RawPictureAction>,
    pub reply: String,
}

/// The code of the `k`-th question (0-based) of the block, as the model sees it.
pub fn code(k: usize) -> String {
    format!("Q{}", k + 1)
}

/// The code of the `k`-th scaffold (0-based): `S1`…
pub fn scaffold_code(k: usize) -> String {
    format!("S{}", k + 1)
}

/// The code of the `k`-th row of the word table (0-based): `W1`…
pub fn word_code(k: usize) -> String {
    format!("W{}", k + 1)
}

/// The code of the `k`-th Glossary entry (0-based): `G1`…
pub fn gloss_code(k: usize) -> String {
    format!("G{}", k + 1)
}

pub(super) fn index_of(code: &str, n: usize) -> Option<usize> {
    index_with('Q', code, n)
}

pub(super) fn index_with(letter: char, code: &str, n: usize) -> Option<usize> {
    let k: usize = code.trim().strip_prefix(letter)?.parse().ok()?;
    (1..=n).contains(&k).then(|| k - 1)
}

/// Most questions a revised block may have: room to add a few, never past the worksheet limit.
pub fn max_items(current: usize) -> usize {
    (current + 6).clamp(12, MAX_ITEMS)
}

/// The output budget: about 220 tokens per question it may write, plus the rest.
pub fn max_tokens(max_items: usize) -> u32 {
    (1000 + 220 * max_items.min(30) as u32).clamp(2500, 6000)
}

/// What the block has besides its questions, for the schema and the budget.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extras {
    pub scaffolds: usize,
    /// The kinds the block's scaffolds have, in order (a schema enum needs them).
    pub kinds: Vec<String>,
    pub words: usize,
    pub glosses: usize,
}

impl Extras {
    pub fn of(block: &Block) -> Self {
        Self {
            scaffolds: block.scaffolds.len(),
            kinds: block.scaffolds.iter().map(|s| s.kind.clone()).collect(),
            words: block.vocabulary.len(),
            glosses: block.glosses.len(),
        }
    }

    /// Room for the scaffolds, words and glossary entries the model may write.
    pub fn tokens(&self) -> u32 {
        (400 + 90 * (self.scaffolds + self.words + self.glosses).min(40) as u32).min(4000)
    }
}

/// What the model writes in a question's `frame` to take its sentence frame away ("" leaves it).
pub const FRAME_REMOVE: &str = "(none)";

/// The sentence frame a revised question has: `Ok(None)` when it stays as it is (nothing
/// written, or the same words: the lines of a frame may come back as one), `Ok(Some(""))` when it
/// goes, `Ok(Some(text))` for a new one, and `Err` (the reason) when what the model wrote is not
/// a frame ([`item_frame`]).
pub(super) fn revised_frame(raw: &str, old: &str, answer: &str) -> Result<Option<String>, String> {
    let raw = raw.trim();
    if raw.is_empty() || collapse_ws(raw) == collapse_ws(old) {
        return Ok(None);
    }
    if raw.eq_ignore_ascii_case(FRAME_REMOVE) || raw.eq_ignore_ascii_case("none") {
        return Ok(Some(String::new()));
    }
    item_frame(raw, answer).map(Some)
}

/// Kinds of scaffold the model may add (the ones a teacher asks for by name).
pub const ADDABLE_KINDS: [&str; 4] = [KIND_FRAMES, KIND_GUIDING, KIND_EXAMPLE, KIND_STEPS];
pub const ACTIONS: [&str; 3] = ["keep", "change", "remove"];
pub const SCAFFOLD_CONTENT_CHARS: usize = 1200;
pub const SCAFFOLD_STEP_CHARS: usize = 300;
pub const MAX_STEPS: usize = 12;
pub const MEANING_CHARS: usize = 200;
/// At most this many scaffolds or words are added by one revision.
pub(super) const MAX_ADDED: usize = 5;

/// `worksheet_block_revise`, properties in the order they are written: the title and
/// instructions ("" = unchanged), every question (`source` and `keep` first, so the model
/// decides what to keep before it writes), the scaffolds, the word table and the Glossary
/// (`source` and `action` first), then the reply.
pub fn schema(
    question_count: usize,
    max_items: usize,
    block_id: &str,
    slot_ids: &[String],
    picture_max: usize,
    extras: &Extras,
) -> Value {
    let mut sources: Vec<String> = (0..question_count).map(code).collect();
    sources.push(NEW.to_string());
    let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
    let blooms: Vec<&str> = Bloom::ALL.iter().map(|b| b.as_str()).collect();
    let item = obj(vec![
        ("source", enum_of(&sources)),
        ("keep", json!({ "type": "boolean" })),
        ("answer_format", enum_of(&ANSWER_FORMATS)),
        ("prompt", s_max(ITEM_PROMPT_CHARS)),
        ("options", strings_max(ITEM_OPTIONS, ITEM_OPTION_CHARS)),
        ("answer", s_max(ITEM_ANSWER_CHARS)),
        ("bloom", enum_of(&blooms)),
        ("frame", s_max(ITEM_FRAME_CHARS)),
    ]);
    let coded = |f: fn(usize) -> String, n: usize, with_new: bool| -> Vec<String> {
        let mut v: Vec<String> = (0..n).map(f).collect();
        if with_new {
            v.push(NEW.to_string());
        }
        v
    };
    let enum_strings = |v: &[String]| enum_of(&v.iter().map(String::as_str).collect::<Vec<_>>());
    let mut kinds: Vec<String> = ADDABLE_KINDS.iter().map(|k| k.to_string()).collect();
    for k in &extras.kinds {
        if !kinds.contains(k) {
            kinds.push(k.clone());
        }
    }
    let scaffold = obj(vec![
        (
            "source",
            enum_strings(&coded(scaffold_code, extras.scaffolds, true)),
        ),
        ("action", enum_of(&ACTIONS)),
        ("kind", enum_strings(&kinds)),
        ("content", s_max(SCAFFOLD_CONTENT_CHARS)),
        ("steps", strings_max(MAX_STEPS, SCAFFOLD_STEP_CHARS)),
    ]);
    let word = obj(vec![
        (
            "source",
            enum_strings(&coded(word_code, extras.words, true)),
        ),
        ("action", enum_of(&ACTIONS)),
        ("word", s_max(WORD_CHARS)),
        ("meaning", s_max(MEANING_CHARS)),
    ]);
    // A schema enum cannot be empty: without a Glossary the list may have no entries at all.
    let gloss = obj(vec![
        (
            "source",
            enum_strings(&coded(gloss_code, extras.glosses.max(1), false)),
        ),
        ("action", enum_of(&["keep", "remove"])),
    ]);
    obj(vec![
        ("title", s_max(SECTION_TITLE_CHARS)),
        ("instructions", s_max(SECTION_INSTRUCTIONS_CHARS)),
        (
            "items",
            json!({ "type": "array", "items": item, "maxItems": max_items }),
        ),
        (
            "scaffolds",
            json!({ "type": "array", "items": scaffold,
                    "maxItems": extras.scaffolds + MAX_ADDED }),
        ),
        (
            "words",
            json!({ "type": "array", "items": word, "maxItems": extras.words + MAX_ADDED }),
        ),
        (
            "glossary",
            json!({ "type": "array", "items": gloss, "maxItems": extras.glosses }),
        ),
        (
            "picture_actions",
            actions::schema(&[block_id.to_string()], slot_ids, picture_max),
        ),
        ("reply", s_max(REPLY_CHARS)),
    ])
}
