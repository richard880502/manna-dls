use super::{
    labels_settings::normalise_labels, normalise_levels, student_tasks, AnswerFormat, BlockKind,
    Bloom, ItemTier, Level, Origin, ScaffoldType, Settings, ANSWER_FORMATS, FMT_CHOICE,
    FMT_MATCHING, FMT_ORGANIZER, FMT_TRUE_FALSE, KIND_WORD_LIST, MAX_BLOCKS, MAX_ITEMS, MAX_LIST,
    MAX_REMOVED_SCAFFOLDS,
};
use crate::lesson_text::{ExitKind, InfoFunction};
use crate::validation::{max_chars, unique_ids, MAX_FIELD_CHARS, MAX_ID_CHARS};
use crate::worksheet::{images, table, task_words, words, Organizer};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

// ---------------------------------------------------------------- document

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Objective {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: crate::lesson_text::ObjectiveType,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub student_facing_en: String,
    #[serde(default)]
    pub origin: Origin,
    pub sop_id: Option<String>,
}

/// Which language the Key Vocabulary table prints its meanings in (one choice per worksheet, or
/// one per version: [`Content::vocabulary_language_for`]).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum VocabLang {
    /// English meanings (the default).
    #[default]
    En,
    /// Chinese meanings (a word without one keeps its English meaning).
    Zh,
    /// The English meaning, then the Chinese one (a word without one of them prints the other).
    Both,
}

impl VocabLang {
    pub fn is_en(&self) -> bool {
        *self == Self::En
    }

    /// The choice in the teacher's words.
    pub fn label(self) -> &'static str {
        match self {
            Self::En => "英文",
            Self::Zh => "中文",
            Self::Both => "中英雙語",
        }
    }
}

/// A row of the Key Vocabulary table. Both meanings are kept, so switching the table's language
/// loses neither: `definition` is the English one, `meaning_zh` the Traditional Chinese one.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Vocab {
    pub word: String,
    /// Always looked up in `vocabulary_items` by the server; never taken from the model or from
    /// the client. `None`: not in the list, or no list imported.
    pub level: Option<u8>,
    /// The English meaning.
    pub definition: String,
    pub context: String,
    pub paragraph_id: Option<String>,
    /// A word of the instructions (compare, support your answer …) listed by the code with a
    /// fixed English definition and Chinese hint (SIOP V2, [`task_words`]); not a key word of
    /// the text.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub task_word: bool,
    /// Part of speech as the word is used here (`n.`, `v.`, `adj.` …, see [`words`]); empty
    /// when unknown (a worksheet made before this existed).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pos: String,
    /// The short Traditional Chinese meaning; empty when none was written yet (the English one
    /// is printed instead).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub meaning_zh: String,
}

/// What is stored (and what the editor sends): [`Vocab`] before old content is read correctly.
#[derive(Deserialize, Default)]
#[serde(default)]
struct VocabWire {
    word: String,
    level: Option<u8>,
    definition: String,
    context: String,
    paragraph_id: Option<String>,
    task_word: bool,
    pos: String,
    meaning_zh: String,
}

impl From<VocabWire> for Vocab {
    /// Old content: before the two languages were kept apart, a task word's `definition` was
    /// its Chinese hint. It moves to `meaning_zh` and the fixed English definition takes its
    /// place, so every reader sees the new shape.
    fn from(w: VocabWire) -> Self {
        let mut v = Vocab {
            word: w.word,
            level: w.level,
            definition: w.definition,
            context: w.context,
            paragraph_id: w.paragraph_id,
            task_word: w.task_word,
            pos: w.pos,
            meaning_zh: w.meaning_zh,
        };
        if v.task_word {
            let fixed = task_words::lookup(&v.word);
            if v.meaning_zh.trim().is_empty() && crate::text::contains_cjk(&v.definition) {
                v.meaning_zh = std::mem::take(&mut v.definition);
            }
            if let Some(t) = fixed {
                if v.definition.trim().is_empty() {
                    v.definition = t.definition_en.to_string();
                }
                if v.pos.trim().is_empty() {
                    v.pos = t.pos.to_string();
                }
            }
        }
        v
    }
}

impl<'de> Deserialize<'de> for Vocab {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        VocabWire::deserialize(d).map(Vocab::from)
    }
}

/// The meaning printed in `lang` out of the English and the Chinese one (see [`Vocab::meaning`]).
pub(crate) fn pick_meaning<'a>(en: &'a str, zh: &'a str, lang: VocabLang) -> Cow<'a, str> {
    let (en, zh) = (en.trim(), zh.trim());
    match lang {
        VocabLang::Zh if !zh.is_empty() => zh.into(),
        // An English field that already has the Chinese in it (typed there by hand) says it once.
        VocabLang::Both if !en.is_empty() && !en.contains(zh) => format!("{en} {zh}").into(),
        _ if !en.is_empty() => en.into(),
        _ => zh.into(),
    }
}

impl Vocab {
    /// The meaning printed in `lang`: the Chinese one when asked for and written, else the
    /// English one; and the other way round when the English one is empty. Both: English, a
    /// space, Chinese.
    pub fn meaning(&self, lang: VocabLang) -> Cow<'_, str> {
        pick_meaning(&self.definition, &self.meaning_zh, lang)
    }

    /// Whether the Chinese meaning is still to be written.
    pub fn lacks_zh(&self) -> bool {
        self.meaning_zh.trim().is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub answer_format: Option<AnswerFormat>,
    pub prompt: String,
    pub options: Vec<String>,
    /// Teacher-reference version only.
    pub answer: String,
    /// Teacher-reference version only.
    pub evidence: String,
    pub purpose: Option<ExitKind>,
    pub levels: Vec<Level>,
    pub origin: Origin,
    /// The question's Bloom level (`null`: not labelled). Teacher version only.
    pub bloom: Option<Bloom>,
    /// A hint or sentence starter, printed only in 基礎版 (閱讀理解題, and 分層練習 made before
    /// the 差異化學習單 redesign).
    pub hint: String,
    /// 語言鷹架：給這一題的句型框架（SIOP Q2）, a short paragraph the student can say or write
    /// word for word with `___` for the blanks («Hello, everyone. My answer is ___ because ___.
    /// Thank you.»), printed under the question (`assemble::project`). Empty (every question
    /// made before, and every question that needs no spoken or written answer): none. Absent
    /// from the JSON when empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub frame: String,
    /// AI suggestion for the 一般版's 怎麼開始: shown in the editor only, never printed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub suggested_start: String,
    /// The same for 怎麼分享.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub suggested_share: String,
    /// 差異化學習單: the question's support, answer and scoring note per version (T3–T6); empty
    /// for every other question, which prints `hint` and `answer` as before.
    pub tiers: Vec<ItemTier>,
    /// 表格整理: the table students fill in. `None` (every generated question): the table its
    /// prompt names ([`ItemTable::for_prompt`]). Kept when the format changes; printed only for
    /// 表格整理.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<ItemTable>,
    /// Choices set aside when the teacher made the question a 是非題 (True／False took their
    /// place): changing it back to 選擇題 or 配對題 brings them back. Never printed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept_options: Vec<String>,
    /// Only untouched suggestions can be replaced on a retry.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub suggested_option_indices: Vec<usize>,
    /// 圖像組織: the organizer the sheet draws (printed only while `answer_format` is 圖像組織).
    /// A question without one (made before organizers, or by hand) prints an empty box.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organizer: Option<Organizer>,
}

impl Item {
    pub fn format(&self) -> Option<AnswerFormat> {
        self.answer_format.clone()
    }

    /// The question's part for one version of a 差異化學習單, if it has one.
    pub fn tier(&self, level: Level) -> Option<&ItemTier> {
        self.tiers.iter().find(|t| t.level == level)
    }

    /// The table a 表格整理 question prints: its own, or the one its prompt names.
    ///
    /// A placeholder heading an older worksheet may carry (「Column 1」) never prints: the headings
    /// the prompt names take its place, else it prints empty ([`ItemTable::without_placeholders`]).
    pub fn table_or_default(&self) -> ItemTable {
        self.table
            .clone()
            .unwrap_or_else(|| ItemTable::for_prompt(&self.prompt))
            .without_placeholders(&self.prompt)
    }

    /// The organizer the sheet draws: the question's, while its format is 圖像組織.
    pub fn printed_organizer(&self) -> Option<&Organizer> {
        self.organizer.as_ref().filter(|_| {
            self.answer_format.as_ref().map(AnswerFormat::as_str) == Some(FMT_ORGANIZER)
        })
    }
}

/// Whether a question of this format prints its `options` (choices to pick from): 選擇題, 是非題,
/// 配對題, and a question without a format (older data). Every other format keeps the options it
/// may have (the teacher can switch back) without printing them.
pub fn uses_choices(format: Option<&str>) -> bool {
    match format {
        None => true,
        Some(f) => [FMT_CHOICE, FMT_TRUE_FALSE, FMT_MATCHING].contains(&f),
    }
}

pub const MAX_TABLE_COLUMNS: usize = 6;
pub const MAX_TABLE_ROWS: u8 = 12;
/// Empty rows under the headings of a table that has no size of its own (what the sheet has
/// always printed).
pub const TABLE_ROWS: u8 = 3;
const TABLE_COLUMN_CHARS: usize = 40;

/// The answer table of a 表格整理 question: the column headings (printed as the first row when
/// any is filled in) and the number of empty rows for the answers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ItemTable {
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default = "table_rows")]
    pub rows: u8,
    /// What each row asks the student to write (「Claim」, 「Supporting detail」): printed as a
    /// first column under the headings. Empty (older tables, a table the teacher cleared): the
    /// rows are free. Row `i` has `row_labels[i]`; rows past the end of the list have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_labels: Vec<String>,
    /// The heading printed over the row labels (「Study Detail」 over 「Researcher」, …); empty:
    /// none. A model that named the label column among `columns` printed an extra, empty column
    /// (issue #289): the check moves that heading here.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label_heading: String,
}

fn table_rows() -> u8 {
    TABLE_ROWS
}

impl ItemTable {
    /// The table with its placeholder headings (「Column 1」, 「Header」) replaced: all headings
    /// by the ones the question names, else only the placeholders by empty ones. Empty
    /// headings are the teacher's own choice and stay.
    pub fn without_placeholders(mut self, prompt: &str) -> Self {
        let is_bad = |c: &String| !c.trim().is_empty() && table::is_placeholder(c);
        if self.columns.iter().any(is_bad) {
            match table::named_columns(prompt) {
                Some(named) => self.columns = named,
                None => {
                    for c in self.columns.iter_mut().filter(|c| is_bad(c)) {
                        c.clear();
                    }
                }
            }
        }
        self
    }

    /// The table of a question that has none of its own. The generator names the columns in the
    /// prompt (「Complete the table: Who? / What happened? / Why?」); without such a list, two
    /// columns without headings (the grid the sheet has always printed).
    pub fn for_prompt(prompt: &str) -> Self {
        Self {
            columns: table::named_columns(prompt).unwrap_or_else(|| vec![String::new(); 2]),
            rows: TABLE_ROWS,
            row_labels: Vec::new(),
            label_heading: String::new(),
        }
    }
}

/// The columns a prompt lists after its last colon, separated by 「/」 or 「|」: two to six short
/// headings, else `None`. A closing 「(Question 3)」 is not part of the list. The editor reads
/// prompts the same way (`columnsFromPrompt` in web/src/lib/worksheet/tables.ts).
pub fn columns_from_prompt(prompt: &str) -> Option<Vec<String>> {
    let mut s = prompt.trim();
    if s.ends_with(')') {
        if let Some(i) = s.rfind('(') {
            s = s[..i].trim_end();
        }
    }
    let (_, list) = s.rsplit_once([':', '：'])?;
    let parts: Vec<String> = list
        .split(['/', '|', '／'])
        .map(|p| p.trim().trim_end_matches(['.', '。']).trim().to_string())
        .collect();
    let fits = (2..=MAX_TABLE_COLUMNS).contains(&parts.len())
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.chars().count() <= TABLE_COLUMN_CHARS
                && p.split_whitespace().count() <= 6
        });
    fits.then_some(parts)
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Scaffold {
    pub id: String,
    #[serde(rename = "type")]
    pub kind_type: ScaffoldType,
    pub kind: String,
    pub content: String,
    pub steps: Vec<String>,
    pub levels: Vec<Level>,
    /// A procedural scaffold added by the system without the teacher asking (spec §3.3).
    pub auto: bool,
    pub origin: Origin,
    /// The heading printed over it, when it is not the kind's own English heading
    /// (`assemble::support_heading`): a block made from a template prints the sample's own
    /// headings ("Directions", "Sentence Frame for Sharing"). A procedural scaffold with a
    /// heading prints as a box of lines under it instead of the block's numbered steps. Absent
    /// from the JSON when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// A 字詞表 (「Word bank」) scaffold made of plain words: the words with their part of speech
    /// and meanings, and which of them print their meaning. `content` is the same words as a
    /// comma-separated list (kept in step with `bank`, so every reader of `content` still
    /// works). `None`: not a word bank, or one with text that is not a plain list of words
    /// (「Linking words for …: …」), which prints as it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<WordBank>,
    /// Steps Manna wrote with a detail none of the block's questions has (#584): shown in the
    /// editor as 「請老師確認」, never printed. Each is one of `steps`; one the teacher rewrites
    /// is no longer there, so it is no longer asked about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub review: Vec<String>,
}

/// One word of a word bank.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct BankWord {
    pub word: String,
    /// Part of speech (one of `words::POS_SET`); empty when not known yet.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pos: String,
    /// The English meaning.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub definition: String,
    /// The Traditional Chinese meaning.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub meaning_zh: String,
    /// The teacher ticked it: the sheet prints this word's meaning (in the bank's language).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub show_meaning: bool,
}

/// The words of a word bank and the language of the meanings that print.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct WordBank {
    #[serde(skip_serializing_if = "VocabLang::is_en")]
    pub lang: VocabLang,
    pub words: Vec<BankWord>,
}

/// Most words a word bank holds.
pub const MAX_BANK_WORDS: usize = 40;

/// The words of a word bank's text when it is a plain list (`reason, result, however`, with or
/// without a leading 「Word bank:」); `None` for any other text (a lead sentence, a colon in the
/// middle, long entries).
pub fn parse_word_list(text: &str) -> Option<Vec<String>> {
    let mut text = text.trim();
    if let Some(head) = text.get(..10) {
        if head.eq_ignore_ascii_case("word bank:") {
            text = text[10..].trim();
        }
    }
    if text.is_empty() || text.contains([':', '：']) {
        return None;
    }
    let mut words: Vec<String> = Vec::new();
    for raw in text.split([',', '，', '、', ';', '；', '\n', '/']) {
        let w = raw.trim().trim_end_matches('.').trim();
        if w.is_empty() {
            continue;
        }
        let plain = w
            .chars()
            .all(|c| c.is_alphabetic() && c.is_ascii() || matches!(c, ' ' | '-' | '\'' | '’'));
        if !plain || w.split_whitespace().count() > 4 || w.chars().count() > 40 {
            return None;
        }
        if !words.iter().any(|x| x.eq_ignore_ascii_case(w)) {
            words.push(w.to_string());
        }
    }
    // One long entry is a sentence, not a list.
    if words.len() == 1 && words[0].split_whitespace().count() > 2 {
        return None;
    }
    (!words.is_empty() && words.len() <= MAX_BANK_WORDS).then_some(words)
}

/// What is stored (and what the editor sends): [`Scaffold`] before its word bank is read.
#[derive(Deserialize, Default)]
#[serde(default)]
struct ScaffoldWire {
    id: String,
    #[serde(rename = "type")]
    kind_type: ScaffoldType,
    kind: String,
    content: String,
    steps: Vec<String>,
    levels: Vec<Level>,
    auto: bool,
    origin: Origin,
    heading: Option<String>,
    bank: Option<WordBank>,
    review: Vec<String>,
}

impl From<ScaffoldWire> for Scaffold {
    /// A word bank written before words had their own entries (plain text) is read as its words.
    fn from(w: ScaffoldWire) -> Self {
        let mut s = Scaffold {
            id: w.id,
            kind_type: w.kind_type,
            kind: w.kind,
            content: w.content,
            steps: w.steps,
            levels: w.levels,
            auto: w.auto,
            origin: w.origin,
            heading: w.heading,
            bank: w.bank,
            review: w.review,
        };
        s.sync_bank();
        s
    }
}

impl<'de> Deserialize<'de> for Scaffold {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        ScaffoldWire::deserialize(d).map(Scaffold::from)
    }
}

/// Longest heading a scaffold may print over it.
pub const MAX_SCAFFOLD_HEADING_CHARS: usize = 80;
/// The longest teacher notes of a block: a 單字學習單 says there why each word's clue helps, a
/// line per word (#687).
pub const MAX_NOTES_CHARS: usize = 20_000;

/// A word bank's words as the comma-separated list its `content` holds.
fn bank_content(bank: &WordBank) -> String {
    bank.words
        .iter()
        .map(|w| w.word.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

impl Scaffold {
    /// A procedural scaffold the system adds (spec §3.3), written by Manna.
    pub fn procedural(id: String, kind: &str, steps: Vec<String>, levels: &[Level]) -> Self {
        Self {
            id,
            kind_type: ScaffoldType::Procedural,
            kind: kind.to_string(),
            steps,
            levels: levels.to_vec(),
            auto: true,
            origin: Origin::Ai,
            ..Self::default()
        }
    }

    /// A verbal or instructional support Manna wrote (`Origin::Ai`, not added on its own).
    pub fn support(
        id: String,
        kind_type: ScaffoldType,
        kind: &str,
        content: String,
        levels: Vec<Level>,
    ) -> Self {
        Self {
            id,
            kind_type,
            kind: kind.to_string(),
            content,
            levels,
            origin: Origin::Ai,
            ..Self::default()
        }
    }

    /// Whether this is a 字詞表 (「Word bank」) scaffold.
    pub fn is_word_bank(&self) -> bool {
        self.kind_type == ScaffoldType::Verbal && self.kind == KIND_WORD_LIST
    }

    /// Keeps `bank` and `content` in step. A word bank with words: the words are the truth
    /// (clean, no repeats, a valid part of speech) and `content` is their list. One without:
    /// its text is read as a plain list of words when it is one. Not a word bank: no bank.
    pub fn sync_bank(&mut self) {
        if !self.is_word_bank() {
            self.bank = None;
            return;
        }
        match self.bank.take() {
            Some(mut b) if !b.words.is_empty() => {
                let mut seen: Vec<String> = Vec::new();
                b.words.retain_mut(|w| {
                    w.word = w.word.trim().to_string();
                    w.pos = words::normalise_pos(&w.pos).unwrap_or_default().to_string();
                    let key = w.word.to_lowercase();
                    let keep = !key.is_empty() && !seen.contains(&key);
                    seen.push(key);
                    keep
                });
                self.content = bank_content(&b);
                self.bank = Some(b);
            }
            _ => {
                self.bank = parse_word_list(&self.content).map(|words| WordBank {
                    lang: VocabLang::En,
                    words: words
                        .into_iter()
                        .map(|word| BankWord {
                            word,
                            ..BankWord::default()
                        })
                        .collect(),
                });
                if let Some(b) = &self.bank {
                    self.content = bank_content(b);
                }
            }
        }
    }

    /// A new text for the word bank (the teacher's or the model's edit): the words it lists
    /// keep what is known about them (part of speech, meanings, ticks); new words start empty.
    pub fn set_text(&mut self, text: &str) {
        // The same words as now (whatever the writing): nothing changes.
        if let (Some(b), Some(words)) = (&self.bank, parse_word_list(text)) {
            let same = words.len() == b.words.len()
                && words
                    .iter()
                    .zip(&b.words)
                    .all(|(w, o)| w.eq_ignore_ascii_case(o.word.trim()));
            if same {
                return;
            }
        }
        let old = self.bank.take();
        self.content = text.to_string();
        self.bank = None;
        if !self.is_word_bank() {
            return;
        }
        let Some(words) = parse_word_list(text) else {
            return;
        };
        let (lang, old_words) = old.map_or((VocabLang::En, Vec::new()), |b| (b.lang, b.words));
        self.bank = Some(WordBank {
            lang,
            words: words
                .into_iter()
                .map(|word| {
                    old_words
                        .iter()
                        .find(|o| o.word.eq_ignore_ascii_case(&word))
                        .cloned()
                        .map(|o| BankWord {
                            word: word.clone(),
                            ..o
                        })
                        .unwrap_or(BankWord {
                            word,
                            ..BankWord::default()
                        })
                })
                .collect(),
        });
        self.sync_bank();
    }

    /// The heading of its own, trimmed; `None` when it has none (or only blanks).
    pub fn own_heading(&self) -> Option<&str> {
        self.heading
            .as_deref()
            .map(str::trim)
            .filter(|h| !h.is_empty())
    }
}

/// The teacher's own material a block's questions were written from (a block whose template
/// section needs material the article does not have).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SuppliedMaterial {
    pub material_id: i64,
    pub title: String,
}

/// The step of a 單字學習單 a block is (#642): what 重新產生 makes again, and which blocks a
/// 差異化學習單 leaves alone.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WordStep {
    Rate,
    Guess,
    Family,
    Chunks,
    Synonyms,
    Sorting,
    /// Saved as `concept_map` before #687.
    #[serde(alias = "concept_map")]
    MindMap,
    RelationMap,
    /// 本義和比喻義: literal and metaphorical meanings.
    Literal,
    /// 例句: the picks the teacher made beyond the words' own sentences.
    Exams,
    Write,
    Share,
    RateAgain,
}

impl WordStep {
    /// The steps every version of a 差異化學習單 prints the same.
    pub fn same_in_all_versions(self) -> bool {
        matches!(
            self,
            Self::Rate | Self::Exams | Self::Share | Self::RateAgain | Self::Literal
        )
    }
}

/// The step of a 句型學習單 a block is (#642).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PatternStep {
    Read,
    Look,
    Find,
    Rule,
    Check,
    Practice,
    Use,
    Share,
}

impl PatternStep {
    /// The steps every version of a 差異化學習單 prints the same.
    pub fn same_in_all_versions(self) -> bool {
        !matches!(self, Self::Practice | Self::Use)
    }

    /// The steps that come before the students may be told the rule.
    pub fn before_rule(self) -> bool {
        matches!(self, Self::Read | Self::Look | Self::Find | Self::Check)
    }
}

/// Where a sentence on a 句型學習單 came from, decided by the code.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExampleSource {
    Textbook,
    Article,
    /// A past exam paper the teacher picked from (歷屆試題).
    Exam,
    /// A corpus sentence the teacher picked.
    Corpus,
    #[default]
    Ai,
}

impl ExampleSource {
    /// Picked by the teacher from the real examples.
    pub fn is_picked(self) -> bool {
        matches!(self, Self::Exam | Self::Corpus)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct PatternExample {
    pub text: String,
    pub source: ExampleSource,
    /// The article's paragraph, for [`ExampleSource::Article`].
    pub paragraph_id: Option<String>,
    /// The printed source of a picked sentence: 「114 統測」, or a noted corpus sentence's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// What a 句型學習單 was made with besides the teacher's own settings: needed to build a
/// step again and to keep later changes from giving the rule away.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct PatternMemo {
    /// What grammar books call the pattern.
    pub names: Vec<String>,
    pub examples: Vec<PatternExample>,
    /// A wrong sentence: an example with the key part of the pattern taken out.
    pub contrast: String,
    pub contrast_point: String,
    /// The example `contrast` is made from. Sheets made before #690 have none: their contrast is
    /// any sentence that differs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contrast_from: Option<PatternExample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Block {
    pub id: String,
    pub kind: BlockKind,
    pub enabled: bool,
    pub title: String,
    pub instructions: String,
    pub paragraph_ids: Vec<String>,
    pub info_function: Option<InfoFunction>,
    pub student_tasks: Vec<String>,
    pub objective_ids: Vec<String>,
    pub vocabulary: Vec<Vocab>,
    pub items: Vec<Item>,
    pub scaffolds: Vec<Scaffold>,
    /// Teacher-reference version only.
    pub teacher_notes: String,
    pub origin: Origin,
    /// Why this block has no generated content, when a step failed. Never blocks editing.
    pub message: Option<String>,
    pub sop_block_id: Option<String>,
    /// The template section this block was generated from (a worksheet made from a template):
    /// regenerating the block re-runs that section.
    pub template_section_id: Option<String>,
    /// The material the teacher gave this block (see [`SuppliedMaterial`]). Kept by every edit
    /// that copies the block; absent from the JSON when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplied_material: Option<SuppliedMaterial>,
    /// The Bloom level this block was generated for (閱讀理解題／差異化學習單): regenerating the
    /// block re-runs that level.
    pub bloom: Option<Bloom>,
    /// Pictures that belong in this block (written by the model that wrote the block, at most
    /// two; their pictures live in `worksheet_images`). Optional and kept by every edit that
    /// copies the block; absent from the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub image_slots: Vec<images::ImageSlot>,
    /// Where an activity block of the 完整學習單 stands in 示範 → 共同練習 → 同儕練習 → 獨立應用
    /// (SIOP Q4). Blocks made before (and of the other outputs) have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub practice: Option<Practice>,
    /// 詞彙級別檢查「提供字義」: meanings of words above the teacher's target level, printed in a
    /// Glossary box at the end of the block, each in the versions it lists. Kept by every edit
    /// that copies the block; absent from the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub glosses: Vec<Gloss>,
    /// 字詞表 rows the teacher (or Manna, at her request) took out of this block, kept so 「恢復字詞表」
    /// can put them back: the levels and the 指示用語 hints are computed again, not remembered.
    /// Never printed; absent from the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vocabulary_removed: Vec<Vocab>,
    /// 鷹架 the teacher took out of this block, kept so 「恢復」 can put them back as they were.
    /// Never printed, never counted as a scaffold of the block; absent from the JSON when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scaffolds_removed: Vec<Scaffold>,
    /// 單字學習單: which fixed step this block is; absent from the JSON for every other block.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_step: Option<WordStep>,
    /// Teacher review only (#687). No printable items exist until the teacher makes a choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synonym_review: Option<Vec<super::SynonymReview>>,
    /// 句型學習單: which fixed step this block is; absent from the JSON for every other block.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern_step: Option<PatternStep>,
}

impl Block {
    /// A fixed step that a 差異化學習單 prints the same in every version.
    pub fn same_in_all_versions(&self) -> bool {
        self.word_step.is_some_and(|s| s.same_in_all_versions())
            || self.pattern_step.is_some_and(|s| s.same_in_all_versions())
            || self.word_step == Some(WordStep::Chunks)
                && self.items.iter().all(|i| self.matches_phrases(i))
    }

    /// A question that matches words with their phrases (#687): its help is the list of phrases
    /// above it, and another wording could give a gap a second answer. Before #687 the step
    /// asked for sentences, which every version helps with in its own way.
    pub fn matches_phrases(&self, item: &Item) -> bool {
        self.word_step == Some(WordStep::Chunks)
            && item.answer_format == Some(AnswerFormat::Matching)
    }
}

/// One entry of a block's Glossary (詞彙級別檢查「提供字義」): a word above the target level
/// kept in the text, with its meaning. Not part of what the vocabulary check analyses.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Gloss {
    /// The dictionary form, as printed (e.g. `abandon`).
    pub word: String,
    /// Part of speech in this context, as the word list writes it (`v.`, `adj.`); may be "".
    pub pos: String,
    /// The Chinese meaning in this context (required).
    pub meaning_zh: String,
    /// A short English definition within the target level; may be "".
    pub definition_en: String,
    /// The versions that print it.
    pub levels: Vec<Level>,
    pub origin: Origin,
}

pub const MAX_GLOSSES: usize = 30;
pub const GLOSS_WORD_CHARS: usize = 60;
pub const GLOSS_POS_CHARS: usize = 20;
pub const GLOSS_MEANING_CHARS: usize = 60;
pub const GLOSS_DEFINITION_CHARS: usize = 200;

/// SIOP Q4: the order of the per-paragraph tasks of the 完整學習單, from the teacher showing
/// how to the students doing it alone (a student who is stuck goes back a step).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Practice {
    /// 示範: the teacher models the first item, thinking aloud.
    Model,
    /// 共同練習: the class does it with the teacher.
    Guided,
    /// 同儕練習: pairs or groups.
    Peer,
    /// 獨立應用: each student on their own.
    Independent,
}

impl Practice {
    pub const ALL: [Practice; 4] = [
        Practice::Model,
        Practice::Guided,
        Practice::Peer,
        Practice::Independent,
    ];

    /// The fixed label the model writes (`practice` in `worksheet_tasks`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Model => "示範",
            Self::Guided => "共同練習",
            Self::Peer => "同儕練習",
            Self::Independent => "獨立應用",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.label() == label.trim())
    }

    /// What the teacher reads in the block's notes.
    pub fn note(self) -> &'static str {
        match self {
            Self::Model => "教學順序：示範——老師先放聲思考，做第一題給學生看，再讓學生接著做。",
            Self::Guided => "教學順序：共同練習——全班和老師一起做，老師邊問邊引導。",
            Self::Peer => "教學順序：同儕練習——兩人或小組合作完成，老師巡視。",
            Self::Independent => {
                "教學順序：獨立應用——學生自己完成；卡住時可以回到前一個區塊的做法。"
            }
        }
    }

    /// The stage of the block at `index` of `count` blocks in paragraph order: the first one
    /// models, the last one is independent, the ones between move forward (all four from four
    /// blocks on).
    pub fn for_position(index: usize, count: usize) -> Self {
        match count {
            0 | 1 => Self::Independent,
            2 => [Self::Model, Self::Independent][index.min(1)],
            3 => [Self::Model, Self::Peer, Self::Independent][index.min(2)],
            n => Self::ALL[(index.min(n - 1) * 4 / n).min(3)],
        }
    }

    /// Whether the stages of the blocks, in order, follow Q4: every block has one, they never
    /// go back, the first models and the last is independent (from two blocks on), and all
    /// four are there (from four blocks on).
    pub fn in_order(stages: &[Option<Practice>]) -> bool {
        let Some(stages) = stages.iter().copied().collect::<Option<Vec<Practice>>>() else {
            return false;
        };
        let n = stages.len();
        if n < 2 {
            return true;
        }
        let forward = stages.windows(2).all(|w| w[0] <= w[1]);
        let ends = stages[0] == Self::Model && stages[n - 1] == Self::Independent;
        let all = n < 4 || Self::ALL.iter().all(|p| stages.contains(p));
        forward && ends && all
    }
}

impl Default for Block {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: BlockKind::Activity,
            enabled: true,
            title: String::new(),
            instructions: String::new(),
            paragraph_ids: Vec::new(),
            info_function: None,
            student_tasks: Vec::new(),
            objective_ids: Vec::new(),
            vocabulary: Vec::new(),
            items: Vec::new(),
            scaffolds: Vec::new(),
            teacher_notes: String::new(),
            origin: Origin::Teacher,
            message: None,
            sop_block_id: None,
            template_section_id: None,
            supplied_material: None,
            bloom: None,
            image_slots: Vec::new(),
            practice: None,
            glosses: Vec::new(),
            vocabulary_removed: Vec::new(),
            scaffolds_removed: Vec::new(),
            word_step: None,
            synonym_review: None,
            pattern_step: None,
        }
    }
}

/// What the system actually used for a generation (spec §4.6: shown to the teacher).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(from = "ChosenWire")]
pub struct Chosen {
    pub settings: Settings,
    /// Which parts the system decided: `student_tasks`, `answer_formats`, `generation`,
    /// `levels`, `minutes`.
    pub auto: Vec<String>,
    pub item_budget: usize,
    pub reasons: Vec<String>,
    /// 句型學習單 only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern_memo: Option<PatternMemo>,
}

/// What is stored: [`Chosen`] before the parts about a setting that no longer exists are left
/// out, so no page shows them.
#[derive(Deserialize, Default)]
#[serde(default)]
struct ChosenWire {
    settings: Settings,
    auto: Vec<String>,
    item_budget: usize,
    reasons: Vec<String>,
    pattern_memo: Option<PatternMemo>,
}

impl From<ChosenWire> for Chosen {
    fn from(mut w: ChosenWire) -> Self {
        w.auto.retain(|a| a != "material_types");
        w.reasons.retain(|r| !r.starts_with("素材類型："));
        Self {
            settings: w.settings,
            auto: w.auto,
            item_budget: w.item_budget,
            reasons: w.reasons,
            pattern_memo: w.pattern_memo,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Content {
    pub objectives: Vec<Objective>,
    pub show_objectives: bool,
    pub blocks: Vec<Block>,
    pub levels: Vec<Level>,
    /// The order the students' codes follow (T9): the first level here prints 「Version A」, the
    /// next 「Version B」…. A 差異化學習單 gets a random order when it is first generated (and keeps
    /// it), so the codes don't tell students which version has the most support. Empty (older
    /// worksheets): the order of `levels`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub student_order: Vec<Level>,
    /// 字詞表放在學習單最後: every block's word table is printed once, after the last block,
    /// instead of inside its block. Off (the tables stay in their blocks) when absent.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub vocabulary_at_end: bool,
    /// The language of the Key Vocabulary meanings, one choice for the worksheet (English when
    /// absent). What a version prints: [`Content::vocabulary_language_for`].
    #[serde(skip_serializing_if = "VocabLang::is_en")]
    pub vocabulary_language: VocabLang,
    /// 差異化學習單: the versions with a choice of their own; every other version follows
    /// `vocabulary_language`. One for a version the worksheet does not have (now) is kept and
    /// has no effect, so making the versions again keeps the teacher's choices.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub vocabulary_language_by_level: BTreeMap<Level, VocabLang>,
    pub chosen: Option<Chosen>,
    /// 差異化學習單: the version the 基礎版 and 進階版 were made from. While set, a question
    /// without its own version prints the 一般版's hint and frame in every version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub differentiated_from: Option<i32>,
    pub notices: Vec<String>,
    /// How the latest generation arranged the work for the class (#635); absent for a class
    /// without a profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_design: Option<ClassDesign>,
}

/// The arrangement of one generation for its class, and why. Teacher only: it is never printed
/// on a student's sheet and never goes to another teacher.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ClassDesign {
    pub steps_zh: String,
    pub grouping_zh: String,
    pub share_zh: String,
    /// One sentence for the teacher.
    pub reason_zh: String,
}

impl Default for Content {
    fn default() -> Self {
        Self {
            objectives: Vec::new(),
            show_objectives: true,
            blocks: Vec::new(),
            levels: Vec::new(),
            student_order: Vec::new(),
            vocabulary_at_end: false,
            vocabulary_language: VocabLang::En,
            vocabulary_language_by_level: BTreeMap::new(),
            chosen: None,
            differentiated_from: None,
            notices: Vec::new(),
            class_design: None,
        }
    }
}

// ---------------------------------------------------------------- validation of a saved document

/// Most lines of one version's 怎麼開始.
const MAX_START_LINES: usize = 6;

/// A question's versions (差異化學習單): one per level, in level order, each within the limits.
fn check_tiers(tiers: &mut [ItemTier]) -> Result<(), String> {
    if tiers.len() > Level::ALL.len() {
        return Err("一題最多有三個版本。".to_string());
    }
    let mut seen = HashSet::new();
    for t in tiers.iter_mut() {
        t.start.retain(|line| !line.trim().is_empty());
        if t.start.len() > MAX_START_LINES {
            return Err(format!("「怎麼開始」最多 {MAX_START_LINES} 行。"));
        }
        for line in &t.start {
            max_chars("怎麼開始", line, MAX_FIELD_CHARS)?;
        }
        max_chars("怎麼分享", &t.share, MAX_FIELD_CHARS)?;
        max_chars("題目", &t.prompt, MAX_FIELD_CHARS)?;
        if t.options.len() > 12 {
            return Err("一題最多 12 個選項。".to_string());
        }
        for o in &t.options {
            max_chars("選項", o, MAX_FIELD_CHARS)?;
        }
        if !seen.insert(t.level) {
            return Err("一題的同一個版本只能有一份。".to_string());
        }
        if t.support.len() > 12 || t.word_bank.len() > 30 {
            return Err("一題的支持或字庫太多了。".to_string());
        }
        for line in t.support.iter().chain(&t.word_bank) {
            max_chars("支持", line, MAX_FIELD_CHARS)?;
        }
        max_chars("範句", &t.model_sentence, MAX_FIELD_CHARS)?;
        max_chars("參考答案", &t.answer, MAX_FIELD_CHARS)?;
        max_chars("評分說明", &t.scoring, MAX_FIELD_CHARS)?;
    }
    tiers.sort_by_key(|t| t.level);
    Ok(())
}

/// A block's Glossary: within the limits, every entry with a word and a meaning, one entry per
/// word, levels in canonical order (an entry printed in no version is dropped).
fn check_glosses(glosses: &mut Vec<Gloss>) -> Result<(), String> {
    if glosses.len() > MAX_GLOSSES {
        return Err(format!("一個區塊的字義註解最多 {MAX_GLOSSES} 個。"));
    }
    let mut seen = HashSet::new();
    for g in glosses.iter_mut() {
        g.word = g.word.trim().to_string();
        g.pos = g.pos.trim().to_string();
        g.meaning_zh = g.meaning_zh.trim().to_string();
        g.definition_en = g.definition_en.trim().to_string();
        if g.word.is_empty() || g.meaning_zh.is_empty() {
            return Err("字義註解要有字和中文意思。".to_string());
        }
        max_chars("字義註解的字", &g.word, GLOSS_WORD_CHARS)?;
        max_chars("字義註解的詞性", &g.pos, GLOSS_POS_CHARS)?;
        max_chars("字義註解的中文意思", &g.meaning_zh, GLOSS_MEANING_CHARS)?;
        max_chars(
            "字義註解的英文解釋",
            &g.definition_en,
            GLOSS_DEFINITION_CHARS,
        )?;
        if !seen.insert(g.word.to_lowercase()) {
            return Err(format!("字義註解「{}」重複。", g.word));
        }
        g.levels = normalise_levels(&g.levels);
    }
    glosses.retain(|g| !g.levels.is_empty());
    Ok(())
}

impl Content {
    /// Regeneration uses the original generation settings when available.
    pub fn generation_settings<'a>(&'a self, own: &'a Settings) -> &'a Settings {
        self.chosen.as_ref().map_or(own, |chosen| &chosen.settings)
    }

    /// The worksheet's versions, in order (一般版 when none is set).
    pub fn printed_levels(&self) -> Vec<Level> {
        if self.levels.is_empty() {
            vec![Level::Standard]
        } else {
            self.levels.clone()
        }
    }

    /// The language version `level` prints its Key Vocabulary meanings in.
    pub fn vocabulary_language_for(&self, level: Level) -> VocabLang {
        self.vocabulary_language_by_level
            .get(&level)
            .copied()
            .unwrap_or(self.vocabulary_language)
    }

    /// Checks what a client sent and puts labels and levels in canonical order. Labels must come
    /// from the spec's sets here too, so an edit can never introduce another one.
    pub fn normalise(&mut self) -> Result<(), String> {
        if self.blocks.len() > MAX_BLOCKS {
            return Err(format!("一份學習單最多 {MAX_BLOCKS} 個區塊。"));
        }
        if self.objectives.len() > MAX_LIST {
            return Err(format!("學習目標最多 {MAX_LIST} 項。"));
        }
        self.levels = normalise_levels(&self.levels);
        unique_ids("學習目標", self.objectives.iter().map(|o| o.id.as_str()))?;
        for o in &self.objectives {
            max_chars("學習目標", &o.text, MAX_FIELD_CHARS)?;
            max_chars("學習目標", &o.student_facing_en, MAX_FIELD_CHARS)?;
        }
        if let Some(d) = &self.class_design {
            for text in [&d.steps_zh, &d.grouping_zh, &d.share_zh, &d.reason_zh] {
                max_chars("設計理由", text, MAX_FIELD_CHARS)?;
            }
        }
        unique_ids("區塊", self.blocks.iter().map(|b| b.id.as_str()))?;
        unique_ids(
            "題目",
            self.blocks
                .iter()
                .flat_map(|b| b.items.iter().map(|i| i.id.as_str())),
        )?;
        let mut slot_ids = HashSet::new();
        for b in &self.blocks {
            images::check_block_slots(b, &mut slot_ids)?;
        }
        let all_tasks = student_tasks();
        for b in &mut self.blocks {
            if let Some(rows) = &b.synonym_review {
                if b.word_step != Some(WordStep::Synonyms)
                    || b.enabled
                    || !b.items.is_empty()
                    || !b.scaffolds.is_empty()
                {
                    return Err("請先確認同反義字再加入學習單。".to_string());
                }
                super::synonyms::validate_synonyms(rows)?;
            }
            let dropped = b
                .scaffolds_removed
                .len()
                .saturating_sub(MAX_REMOVED_SCAFFOLDS);
            b.scaffolds_removed.drain(..dropped);
            if b.items.len() > MAX_ITEMS
                || b.scaffolds.len() > MAX_LIST
                || b.vocabulary.len() > MAX_LIST
                || b.vocabulary_removed.len() > MAX_LIST
            {
                return Err("一個區塊裡的題目、鷹架或字詞太多了。".to_string());
            }
            max_chars("區塊標題", &b.title, MAX_FIELD_CHARS)?;
            max_chars("作答指示", &b.instructions, MAX_FIELD_CHARS)?;
            max_chars("教師備註", &b.teacher_notes, MAX_NOTES_CHARS)?;
            if let Some(m) = &b.supplied_material {
                max_chars("素材標題", &m.title, MAX_FIELD_CHARS)?;
            }
            if b.template_section_id
                .as_ref()
                .is_some_and(|id| id.chars().count() > MAX_ID_CHARS)
            {
                return Err(format!("版型區塊的 id 最多 {MAX_ID_CHARS} 個字元。"));
            }
            b.student_tasks = normalise_labels("學生任務", &b.student_tasks, &all_tasks)?;
            unique_ids(
                "鷹架",
                b.scaffolds
                    .iter()
                    .chain(&b.scaffolds_removed)
                    .map(|s| s.id.as_str()),
            )?;
            for i in &mut b.items {
                max_chars("題目", &i.prompt, MAX_FIELD_CHARS)?;
                max_chars("參考答案", &i.answer, MAX_FIELD_CHARS)?;
                max_chars("依據", &i.evidence, MAX_FIELD_CHARS)?;
                max_chars("提示", &i.hint, MAX_FIELD_CHARS)?;
                max_chars("句型框架", &i.frame, MAX_FIELD_CHARS)?;
                max_chars("建議的提示", &i.suggested_start, MAX_FIELD_CHARS)?;
                max_chars("建議的分享句型", &i.suggested_share, MAX_FIELD_CHARS)?;
                check_tiers(&mut i.tiers)?;
                if let Some(org) = &mut i.organizer {
                    org.validate()?;
                }
                if i.options.len() > 12
                    || i.kept_options.len() > 12
                    || i.suggested_option_indices.len() > 12
                    || i.suggested_option_indices.iter().any(|&n| n >= 12)
                {
                    return Err("一題最多 12 個選項。".to_string());
                }
                for o in i.options.iter().chain(&i.kept_options) {
                    max_chars("選項", o, MAX_FIELD_CHARS)?;
                }
                if let Some(t) = &i.table {
                    if t.columns.is_empty() || t.columns.len() > MAX_TABLE_COLUMNS {
                        return Err(format!("表格要有 1 到 {MAX_TABLE_COLUMNS} 欄。"));
                    }
                    // A 單字學習單 has a row per word (#687).
                    let most = if b.word_step.is_some() {
                        super::MAX_SHEET_WORDS as u8
                    } else {
                        MAX_TABLE_ROWS
                    };
                    if !(1..=most).contains(&t.rows) {
                        return Err(format!("表格要有 1 到 {most} 列。"));
                    }
                    if t.row_labels.len() > usize::from(most)
                        || t.row_labels.iter().any(|l| l.chars().count() > 200)
                    {
                        return Err("列標籤太多或太長了。".to_string());
                    }
                    for c in &t.columns {
                        max_chars("表格的欄名", c, 200)?;
                    }
                }
                if let Some(f) = &i.answer_format {
                    if !ANSWER_FORMATS.contains(&f.as_str()) {
                        return Err(format!(
                            "「{}」不是「作答方式」的選項。",
                            crate::text::clip_chars(f.as_str(), 40)
                        ));
                    }
                }
                i.levels = normalise_levels(&i.levels);
            }
            for s in b.scaffolds.iter_mut().chain(&mut b.scaffolds_removed) {
                max_chars("鷹架", &s.content, MAX_FIELD_CHARS)?;
                // Only a step that is still there can be asked about (#584).
                let mut kept: Vec<String> = Vec::new();
                for r in std::mem::take(&mut s.review) {
                    if s.steps.contains(&r) && !kept.contains(&r) {
                        kept.push(r);
                    }
                }
                s.review = kept;
                if let Some(bank) = &mut s.bank {
                    if bank.lang == VocabLang::Both {
                        return Err("字詞表鷹架的字義只能選英文或中文。".to_string());
                    }
                    bank.words.truncate(MAX_BANK_WORDS);
                    for w in &bank.words {
                        max_chars("字詞", &w.word, 80)?;
                        max_chars("字詞解釋", &w.definition, MAX_FIELD_CHARS)?;
                        max_chars("字詞中文解釋", &w.meaning_zh, MAX_FIELD_CHARS)?;
                    }
                }
                s.sync_bank();
                s.heading = s.own_heading().map(str::to_string);
                if let Some(h) = &s.heading {
                    max_chars("鷹架的標題", h, MAX_SCAFFOLD_HEADING_CHARS)?;
                }
                if s.steps.len() > 12 {
                    return Err("一個程序鷹架最多 12 個步驟。".to_string());
                }
                for step in &s.steps {
                    max_chars("步驟", step, MAX_FIELD_CHARS)?;
                }
                if !s.kind_type.kinds().contains(&s.kind.as_str()) {
                    return Err(format!(
                        "「{}」不是這一類鷹架的種類。",
                        crate::text::clip_chars(&s.kind, 40)
                    ));
                }
                s.levels = normalise_levels(&s.levels);
            }
            for v in b.vocabulary.iter_mut().chain(&mut b.vocabulary_removed) {
                max_chars("字詞", &v.word, 80)?;
                max_chars("字詞解釋", &v.definition, MAX_FIELD_CHARS)?;
                max_chars("字詞中文解釋", &v.meaning_zh, MAX_FIELD_CHARS)?;
                // A part of speech is one of the fixed set (or empty), whatever the editor sent.
                v.pos = words::normalise_pos(&v.pos).unwrap_or_default().to_string();
                max_chars("字詞例句", &v.context, MAX_FIELD_CHARS)?;
            }
            check_glosses(&mut b.glosses)?;
        }
        if let Some(chosen) = &mut self.chosen {
            chosen.settings = chosen.settings.normalised()?;
        }
        if self.notices.len() > MAX_LIST {
            self.notices.truncate(MAX_LIST);
        }
        Ok(())
    }

    /// Whether this is a 句型學習單 whose students find the rule themselves: told by what the
    /// sheet was made with, never by the settings as they are now.
    pub fn discovers(&self) -> bool {
        self.chosen
            .as_ref()
            .and_then(|c| c.settings.pattern.as_ref())
            .is_some_and(|p| p.approach == super::PatternApproach::Discover)
    }

    pub fn block(&self, id: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id)
    }
}
