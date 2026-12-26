use super::RealExample;
use super::WordStep;
use super::{check_counts, normalise_bloom_levels, Bloom, Output, QUESTION_COUNT_RANGE};
use crate::lesson_text::{ExitKind, InfoFunction};
use crate::validation::{max_chars, MAX_FIELD_CHARS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---------------------------------------------------------------- fixed labels (spec §5)
// These are display labels fixed by the spec: never rename, merge or split them.

/// 學生任務, grouped only for display (spec §5.2, §6).
pub const STUDENT_TASK_GROUPS: [(&str, &[&str]); 5] = [
    (
        "語言與內容學習",
        &["理解內容", "字彙練習", "文法／句型練習"],
    ),
    (
        "思考與資訊處理",
        &[
            "比較／分類",
            "推論／預測",
            "評估／提出理由",
            "蒐集資料",
            "整理／分析資料",
        ],
    ),
    ("互動與合作", &["討論／分享", "小組共同完成"]),
    ("表達與成果", &["寫作", "製作成果", "成果發表"]),
    ("反思與評量", &["學習反思", "自我評量", "同儕互評"]),
];

pub fn student_tasks() -> Vec<&'static str> {
    STUDENT_TASK_GROUPS
        .iter()
        .flat_map(|(_, labels)| labels.iter().copied())
        .collect()
}

pub const ANSWER_FORMATS: [&str; 8] = [
    "填空題",
    "選擇題",
    "是非題",
    "配對題",
    "簡答題",
    "表格整理",
    "圖像組織",
    "段落寫作",
];
pub const FMT_BLANK: &str = "填空題";
pub const FMT_CHOICE: &str = "選擇題";
pub const FMT_TRUE_FALSE: &str = "是非題";
pub const FMT_MATCHING: &str = "配對題";
pub const FMT_SHORT: &str = "簡答題";
pub const FMT_TABLE: &str = "表格整理";
pub const FMT_ORGANIZER: &str = "圖像組織";
pub const FMT_PARAGRAPH: &str = "段落寫作";

/// Stored labels are lossless, including unknown values in older documents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum AnswerFormat {
    Blank,
    Choice,
    TrueFalse,
    Matching,
    Short,
    Table,
    Organizer,
    Paragraph,
    Other(String),
}

impl AnswerFormat {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Blank => FMT_BLANK,
            Self::Choice => FMT_CHOICE,
            Self::TrueFalse => FMT_TRUE_FALSE,
            Self::Matching => FMT_MATCHING,
            Self::Short => FMT_SHORT,
            Self::Table => FMT_TABLE,
            Self::Organizer => FMT_ORGANIZER,
            Self::Paragraph => FMT_PARAGRAPH,
            Self::Other(value) => value,
        }
    }
}

impl From<&str> for AnswerFormat {
    fn from(value: &str) -> Self {
        match value {
            FMT_BLANK => Self::Blank,
            FMT_CHOICE => Self::Choice,
            FMT_TRUE_FALSE => Self::TrueFalse,
            FMT_MATCHING => Self::Matching,
            FMT_SHORT => Self::Short,
            FMT_TABLE => Self::Table,
            FMT_ORGANIZER => Self::Organizer,
            FMT_PARAGRAPH => Self::Paragraph,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for AnswerFormat {
    fn from(value: String) -> Self {
        Self::from(value.as_str())
    }
}

impl From<AnswerFormat> for String {
    fn from(value: AnswerFormat) -> Self {
        match value {
            AnswerFormat::Other(label) => label,
            known => known.as_str().to_owned(),
        }
    }
}

pub const GEN_WARMUP: &str = "加入暖身活動";
pub const GEN_OBJECTIVES: &str = "顯示學習目標";
pub const GEN_GUIDING: &str = "提供引導問題";
pub const GEN_EXAMPLE: &str = "顯示作答示例";
pub const GEN_WORD_LIST: &str = "提供字詞表";
pub const GEN_FRAMES: &str = "提供句型框架";
/// 產生設定 without its seventh entry, 「產生基礎版／一般版／進階版」, which is the three
/// independently selectable versions in [`Settings::levels`].
pub const GENERATION_OPTIONS: [&str; 6] = [
    GEN_WARMUP,
    GEN_OBJECTIVES,
    GEN_GUIDING,
    GEN_EXAMPLE,
    GEN_WORD_LIST,
    GEN_FRAMES,
];

/// Labels the spec explicitly keeps out of the options (§5, §6, §10.2). Only used by tests and
/// documentation: they are rejected like any other string outside the sets.
pub const FORBIDDEN_LABELS: [&str; 7] = [
    "課綱議題",
    "SDGs",
    "SEL",
    "探究",
    "高層次思考",
    "專題任務",
    "合作活動",
];

// Scaffold kinds: the examples the spec lists for each of the three scaffold types (§3).
pub const KIND_GUIDING: &str = "引導問題";
pub const KIND_WORD_LIST: &str = "字詞表";
pub const KIND_FRAMES: &str = "句型框架";
pub const KIND_EXAMPLE: &str = "作答示例";
pub const VERBAL_KINDS: [&str; 8] = [
    "改述或重述",
    "思考放聲",
    "提示與追問",
    "透過上下文解釋詞義",
    KIND_GUIDING,
    KIND_WORD_LIST,
    KIND_FRAMES,
    KIND_EXAMPLE,
];
pub const INSTRUCTIONAL_KINDS: [&str; 4] = [
    "圖像組織",
    "部分完成的大綱或內容",
    "調整文本",
    "標示關鍵概念或字彙",
];
pub const KIND_STEPS: &str = "清楚的分步指示及完成順序";
pub const PROCEDURAL_KINDS: [&str; 4] = [
    KIND_STEPS,
    "個別或小組指導安排",
    "策略性配對或分組",
    "逐步減少支持",
];

pub const INFO_FUNCTIONS: [(InfoFunction, &str); 5] = [
    (InfoFunction::Discover, "發現資訊"),
    (InfoFunction::Organize, "整理資訊"),
    (InfoFunction::Analyze, "分析資訊"),
    (InfoFunction::Compare, "比較資訊"),
    (InfoFunction::Create, "創造資訊"),
];

pub fn info_function_label(f: InfoFunction) -> &'static str {
    INFO_FUNCTIONS
        .iter()
        .find(|(x, _)| *x == f)
        .map(|(_, l)| *l)
        .unwrap_or("")
}

pub fn info_function_from_label(label: &str) -> Option<InfoFunction> {
    INFO_FUNCTIONS
        .iter()
        .find(|(_, l)| *l == label)
        .map(|(f, _)| *f)
}

/// The first student-task label the spec relates to an information function (§8). A reference
/// relation for suggestions, never a restriction.
pub fn task_for_function(f: InfoFunction) -> &'static str {
    match f {
        InfoFunction::Discover => "理解內容",
        InfoFunction::Organize => "整理／分析資料",
        InfoFunction::Analyze => "推論／預測",
        InfoFunction::Compare => "比較／分類",
        InfoFunction::Create => "寫作",
    }
}

pub const EXIT_PURPOSES: [(ExitKind, &str); 3] = [
    (ExitKind::Formative, "形成性評量"),
    (ExitKind::Reflection, "學生反思"),
    (ExitKind::Questions, "蒐集問題"),
];

pub fn exit_kind_label(kind: ExitKind) -> &'static str {
    EXIT_PURPOSES
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("", |(_, l)| *l)
}

pub fn exit_kind_from_label(label: &str) -> Option<ExitKind> {
    EXIT_PURPOSES
        .iter()
        .find(|(_, l)| *l == label)
        .map(|(k, _)| *k)
}

// ---------------------------------------------------------------- limits

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_BLOCKS: usize = 60;
pub const MAX_ITEMS: usize = 60;
pub const MAX_LIST: usize = 60;
/// Removed scaffolds a block keeps for 恢復: saving drops the oldest beyond this (the page keeps
/// the same number, `web/src/lib/worksheet/labels.ts`).
pub const MAX_REMOVED_SCAFFOLDS: usize = 20;
pub const MINUTES_RANGE: std::ops::RangeInclusive<i32> = 5..=240;

// ---------------------------------------------------------------- enums

#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Basic,
    #[default]
    Standard,
    Advanced,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Basic, Level::Standard, Level::Advanced];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Basic => "basic",
            Self::Standard => "standard",
            Self::Advanced => "advanced",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.as_str() == s)
    }

    /// The spec's label of the version.
    pub fn label(self) -> &'static str {
        match self {
            Self::Basic => "基礎版",
            Self::Standard => "一般版",
            Self::Advanced => "進階版",
        }
    }

    pub fn english(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Standard => "Standard",
            Self::Advanced => "Advanced",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    Student,
    Teacher,
}

impl Audience {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "student" => Some(Self::Student),
            "teacher" => Some(Self::Teacher),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Student => "學生版",
            Self::Teacher => "教師參考版",
        }
    }
}

/// Who wrote something: the teacher, Manna, or Manna and then edited by the teacher.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    #[default]
    Teacher,
    Ai,
    AiEdited,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Warmup,
    #[default]
    Activity,
    ExitTicket,
}

impl BlockKind {
    /// The block's name in Chinese. The block-revision prompt says 活動區塊 on purpose and keeps
    /// its own wording.
    pub fn label(self) -> &'static str {
        match self {
            Self::Warmup => "暖身",
            Self::Activity => "活動",
            Self::ExitTicket => "Exit ticket",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScaffoldType {
    #[default]
    Verbal,
    Instructional,
    Procedural,
}

impl ScaffoldType {
    pub fn kinds(self) -> &'static [&'static str] {
        match self {
            Self::Verbal => &VERBAL_KINDS,
            Self::Instructional => &INSTRUCTIONAL_KINDS,
            Self::Procedural => &PROCEDURAL_KINDS,
        }
    }
}

// ---------------------------------------------------------------- settings

/// Most words of one 單字學習單 (#642).
pub const MAX_SHEET_WORDS: usize = 60;
/// Longest word or phrase of a 單字學習單, and most words in a phrase.
pub const SHEET_WORD_CHARS: usize = 40;
pub const SHEET_PHRASE_WORDS: usize = 4;
/// What generating a 單字學習單 without words answers.
pub const MSG_NEED_WORDS: &str = "請先填這次要教的字。";

/// 「加選活動」 of a 單字學習單, in the order they are stored and printed.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WordExtra {
    /// 同反義
    Synonyms,
    /// 分類
    Sorting,
    /// 心智圖: a centre with branches. Called 概念圖 before #687, so what was saved then has
    /// `concept_map`.
    #[serde(alias = "concept_map")]
    MindMap,
    /// 概念圖: pairs of words joined by a linking phrase (#687).
    RelationMap,
    /// 本義和比喻義: literal and metaphorical meanings.
    Literal,
}

impl WordExtra {
    pub const ALL: [WordExtra; 5] = [
        Self::Synonyms,
        Self::Sorting,
        Self::MindMap,
        Self::RelationMap,
        Self::Literal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Synonyms => "同反義",
            Self::Sorting => "分類",
            Self::MindMap => "心智圖",
            Self::RelationMap => "概念圖",
            Self::Literal => "本義和比喻義",
        }
    }

    /// The step of the sheet the activity is.
    pub fn step(self) -> WordStep {
        match self {
            Self::Synonyms => WordStep::Synonyms,
            Self::Sorting => WordStep::Sorting,
            Self::MindMap => WordStep::MindMap,
            Self::RelationMap => WordStep::RelationMap,
            Self::Literal => WordStep::Literal,
        }
    }
}

/// The extras without duplicates, in their fixed order.
pub fn normalise_extras(extras: &[WordExtra]) -> Vec<WordExtra> {
    WordExtra::ALL
        .into_iter()
        .filter(|e| extras.contains(e))
        .collect()
}

/// Whether `word` is an English word or short phrase: letters with spaces, hyphens and
/// apostrophes between them.
fn sheet_word(word: &str) -> bool {
    word.chars().count() <= SHEET_WORD_CHARS
        && word.split(' ').count() <= SHEET_PHRASE_WORDS
        && word
            .chars()
            .all(|c| c.is_ascii_alphabetic() || matches!(c, ' ' | '-' | '\''))
        && word
            .split(' ')
            .all(|w| w.chars().any(|c| c.is_ascii_alphabetic()))
}

/// The words of a 單字學習單 as stored: trimmed, curly apostrophes straightened, duplicates
/// (in any case) dropped with the first spelling kept, at most [`MAX_SHEET_WORDS`].
pub fn normalise_words(words: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for raw in words {
        let word = crate::text::collapse_ws(&raw.replace('’', "'"));
        if word.is_empty() || out.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
            continue;
        }
        if !sheet_word(&word) {
            return Err(format!(
                "「{}」不是英文單字或片語。",
                crate::text::clip_chars(&word, SHEET_WORD_CHARS)
            ));
        }
        out.push(word);
        if out.len() > MAX_SHEET_WORDS {
            return Err(format!(
                "一份最多 {MAX_SHEET_WORDS} 個字：每個字都要由 AI 寫題目，再多會做不完。請分成兩份。"
            ));
        }
    }
    Ok(out)
}

/// Longest description of a picture the teacher asks for.
pub const PICTURE_WHAT_CHARS: usize = 120;

/// Where the teacher may ask for a picture (issue #655), in the order they are stored.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum PicturePlace {
    Warmup,
    /// The task blocks (閱讀理解題: the questions): one picture, in the block it suits best.
    Tasks,
    ExitTicket,
}

/// 「需要配圖」: the teacher wants a picture in this place.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PictureAsk {
    pub place: PicturePlace,
    /// What to draw, in the teacher's words; empty: Manna decides.
    #[serde(default)]
    pub what: String,
}

/// The asks checked (one per place, a short description without a web address) and put in
/// the order of the places.
pub fn normalise_pictures(asks: &[PictureAsk]) -> Result<Vec<PictureAsk>, String> {
    let mut out: Vec<PictureAsk> = Vec::new();
    for ask in asks {
        if out.iter().any(|a| a.place == ask.place) {
            return Err("同一個位置只能指定一張圖。".to_string());
        }
        let what = crate::text::collapse_ws(&ask.what);
        max_chars("要畫什麼", &what, PICTURE_WHAT_CHARS)?;
        if crate::worksheet::images::names_a_resource(&what) {
            return Err("要畫什麼不能有網址。".to_string());
        }
        out.push(PictureAsk {
            place: ask.place,
            what,
        });
    }
    out.sort_by_key(|a| a.place);
    Ok(out)
}

/// Longest pattern, textbook sentence and rule field of a 句型學習單 (#642), and most
/// textbook sentences. The web side (`web/src/lib/pattern.ts`) has the same numbers.
pub const PATTERN_CHARS: usize = 120;
pub const PATTERN_EXAMPLE_CHARS: usize = 200;
pub const PATTERN_RULE_CHARS: usize = 200;
pub const MAX_PATTERN_EXAMPLES: usize = 8;
pub const MSG_NEED_PATTERN: &str = "請先填這次要教的句型。";
pub const MSG_NEED_RULE: &str = "請先確認句型的形式、意思和用法。";
pub const MSG_PATTERN_LONG: &str = "句型最多 120 個字元。";
pub const MSG_TOO_MANY_EXAMPLES: &str = "課本例句最多 8 句。";
pub const MSG_EXAMPLE_LONG: &str = "每一句課本例句最多 200 個字元。";
pub const MSG_RULE_LONG: &str = "每一欄最多 200 個字元。";

/// 「學生怎麼學？」
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PatternApproach {
    /// 自己找規則: the rule prints last, on a page of its own.
    #[default]
    Discover,
    /// 先看規則再練習
    RuleFirst,
}

/// What a 句型學習單 teaches: the teacher's pattern, the textbook's sentences and the rule
/// she confirmed. Fields may be empty while she types; generating needs them.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PatternAsk {
    pub pattern: String,
    pub examples: Vec<String>,
    pub form: String,
    pub meaning: String,
    pub function: String,
    pub approach: PatternApproach,
}

impl PatternAsk {
    /// Trimmed, empty example lines dropped, lengths and counts checked. Nothing is required.
    pub fn normalised(&self) -> Result<PatternAsk, String> {
        let line = |text: &str, max: usize, message: &str| {
            let t = crate::text::collapse_ws(text);
            if t.chars().count() > max {
                Err(message.to_string())
            } else {
                Ok(t)
            }
        };
        let mut examples = Vec::new();
        for e in &self.examples {
            let e = line(e, PATTERN_EXAMPLE_CHARS, MSG_EXAMPLE_LONG)?;
            if !e.is_empty() {
                examples.push(e);
            }
        }
        if examples.len() > MAX_PATTERN_EXAMPLES {
            return Err(MSG_TOO_MANY_EXAMPLES.to_string());
        }
        Ok(PatternAsk {
            pattern: line(&self.pattern, PATTERN_CHARS, MSG_PATTERN_LONG)?,
            examples,
            form: line(&self.form, PATTERN_RULE_CHARS, MSG_RULE_LONG)?,
            meaning: line(&self.meaning, PATTERN_RULE_CHARS, MSG_RULE_LONG)?,
            function: line(&self.function, PATTERN_RULE_CHARS, MSG_RULE_LONG)?,
            approach: self.approach,
        })
    }

    /// Why a sheet cannot be generated from this.
    pub fn missing(&self) -> Option<&'static str> {
        if !self.pattern.chars().any(|c| c.is_ascii_alphabetic()) {
            Some(MSG_NEED_PATTERN)
        } else if [&self.form, &self.meaning, &self.function]
            .iter()
            .any(|f| f.trim().is_empty())
        {
            Some(MSG_NEED_RULE)
        } else {
            None
        }
    }
}

/// The teacher's selections in the four option blocks (all multi-select, all optional), the
/// selected versions and the optional 預計完成時間; what to make (`output`) and, for the outputs
/// made per Bloom level, the target levels and how many questions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Settings {
    pub student_tasks: Vec<String>,
    pub answer_formats: Vec<String>,
    pub generation: Vec<String>,
    pub levels: Vec<Level>,
    pub minutes: Option<i32>,
    /// `worksheet` (the four-step pipeline), `comprehension` or `tiered`.
    pub output: Output,
    /// Target levels, in Bloom order; empty means all six.
    pub bloom: Vec<Bloom>,
    /// 3–30; `None` uses the output's default (8, tiered 6).
    pub question_count: Option<i32>,
    /// Explicit questions per level (each 0–12, 3–30 in all); overrides `bloom` and
    /// `question_count` when set.
    pub bloom_counts: Option<BTreeMap<Bloom, i32>>,
    /// 內容目標 (≤300; one objective per line), the teacher's own or a draft she adopted. A row
    /// stored before the two fields existed has one `objective`: it is read as the 內容目標.
    #[serde(alias = "objective")]
    pub content_objective: Option<String>,
    /// 語言目標 (≤300; one objective per line).
    pub language_objective: Option<String>,
    /// The sheet has no exit ticket (a lesson's SOP turned it off). False: it ends with one.
    pub skip_exit_ticket: bool,
    /// The places the teacher asked for a picture in; none: Manna decides.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<PictureAsk>,
    /// 單字學習單: what is taught, in the teacher's order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// 單字學習單: 加選活動.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub word_extras: Vec<WordExtra>,
    /// 句型學習單: the pattern and its rule.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pattern: Option<PatternAsk>,
    /// 單字／句型學習單: the exam sentences the teacher picked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub real_examples: Vec<RealExample>,
}

/// A partial `Settings` (`POST /api/worksheets { settings }`, `PUT …/:id { settings }`): the
/// fields given replace the current ones, the others stay. `null` clears the optional ones.
#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SettingsPatch {
    pub student_tasks: Option<Vec<String>>,
    pub answer_formats: Option<Vec<String>>,
    pub generation: Option<Vec<String>>,
    pub levels: Option<Vec<Level>>,
    #[serde(deserialize_with = "crate::serde_support::double_option")]
    pub minutes: Option<Option<i32>>,
    pub output: Option<Output>,
    pub bloom: Option<Vec<Bloom>>,
    #[serde(deserialize_with = "crate::serde_support::double_option")]
    pub question_count: Option<Option<i32>>,
    #[serde(deserialize_with = "crate::serde_support::double_option")]
    pub bloom_counts: Option<Option<BTreeMap<Bloom, i32>>>,
    #[serde(deserialize_with = "crate::serde_support::double_option")]
    pub content_objective: Option<Option<String>>,
    #[serde(deserialize_with = "crate::serde_support::double_option")]
    pub language_objective: Option<Option<String>>,
    pub skip_exit_ticket: Option<bool>,
    pub pictures: Option<Vec<PictureAsk>>,
    pub words: Option<Vec<String>>,
    pub word_extras: Option<Vec<WordExtra>>,
    #[serde(deserialize_with = "crate::serde_support::double_option")]
    pub pattern: Option<Option<PatternAsk>>,
    pub real_examples: Option<Vec<RealExample>>,
}

impl SettingsPatch {
    /// `base` with the given fields replaced (not yet validated: call `normalised`).
    pub fn apply(&self, base: &Settings) -> Settings {
        let mut s = base.clone();
        let take = |v: &Option<Vec<String>>, old: &mut Vec<String>| {
            if let Some(v) = v {
                *old = v.clone();
            }
        };
        take(&self.student_tasks, &mut s.student_tasks);
        take(&self.answer_formats, &mut s.answer_formats);
        take(&self.generation, &mut s.generation);
        if let Some(v) = &self.levels {
            s.levels = v.clone();
        }
        if let Some(v) = self.minutes {
            s.minutes = v;
        }
        if let Some(v) = self.output {
            s.output = v;
        }
        if let Some(v) = &self.bloom {
            s.bloom = v.clone();
        }
        if let Some(v) = self.question_count {
            s.question_count = v;
        }
        if let Some(v) = &self.bloom_counts {
            s.bloom_counts = v.clone();
        }
        if let Some(v) = &self.content_objective {
            s.content_objective = v.clone();
        }
        if let Some(v) = &self.language_objective {
            s.language_objective = v.clone();
        }
        if let Some(v) = self.skip_exit_ticket {
            s.skip_exit_ticket = v;
        }
        if let Some(v) = &self.pictures {
            s.pictures = v.clone();
        }
        if let Some(v) = &self.words {
            s.words = v.clone();
        }
        if let Some(v) = &self.word_extras {
            s.word_extras = v.clone();
        }
        if let Some(v) = &self.pattern {
            s.pattern = v.clone();
        }
        if let Some(v) = &self.real_examples {
            s.real_examples = v.clone();
        }
        s
    }
}

/// Keeps `chosen` in the order of `allowed`, without duplicates; a value outside the set is an
/// error naming it.
pub(super) fn normalise_labels(
    what: &str,
    chosen: &[String],
    allowed: &[&str],
) -> Result<Vec<String>, String> {
    if let Some(bad) = chosen.iter().find(|c| !allowed.contains(&c.as_str())) {
        return Err(format!(
            "「{}」不是「{what}」的選項。",
            crate::text::clip_chars(bad, 40)
        ));
    }
    Ok(allowed
        .iter()
        .filter(|a| chosen.iter().any(|c| c == *a))
        .map(|a| a.to_string())
        .collect())
}

pub(crate) fn normalise_levels(levels: &[Level]) -> Vec<Level> {
    Level::ALL
        .into_iter()
        .filter(|l| levels.contains(l))
        .collect()
}

impl Settings {
    /// Validates against the spec's label sets and puts every list in the spec's order.
    pub fn normalised(&self) -> Result<Settings, String> {
        if let Some(m) = self.minutes {
            if !MINUTES_RANGE.contains(&m) {
                return Err(format!(
                    "預計完成時間需為 {} 到 {} 分鐘；也可以不填。",
                    MINUTES_RANGE.start(),
                    MINUTES_RANGE.end()
                ));
            }
        }
        if let Some(n) = self.question_count {
            if !QUESTION_COUNT_RANGE.contains(&n) {
                return Err(format!(
                    "題數需為 {} 到 {} 題；也可以不填。",
                    QUESTION_COUNT_RANGE.start(),
                    QUESTION_COUNT_RANGE.end()
                ));
            }
        }
        if let Some(counts) = &self.bloom_counts {
            check_counts(counts)?;
        }
        let content_objective =
            crate::objectives::normalised_field("內容目標", self.content_objective.as_deref())?;
        let language_objective =
            crate::objectives::normalised_field("語言目標", self.language_objective.as_deref())?;
        let words = normalise_words(&self.words)?;
        Ok(Settings {
            real_examples: super::normalise_examples(&self.real_examples, &words)?,
            words,
            student_tasks: normalise_labels("學生任務", &self.student_tasks, &student_tasks())?,
            answer_formats: normalise_labels("作答方式", &self.answer_formats, &ANSWER_FORMATS)?,
            generation: normalise_labels("產生設定", &self.generation, &GENERATION_OPTIONS)?,
            levels: normalise_levels(&self.levels),
            minutes: self.minutes,
            output: self.output,
            bloom: normalise_bloom_levels(&self.bloom),
            question_count: self.question_count,
            bloom_counts: self.bloom_counts.clone(),
            content_objective,
            language_objective,
            skip_exit_ticket: self.skip_exit_ticket,
            pictures: normalise_pictures(&self.pictures)?,
            word_extras: normalise_extras(&self.word_extras),
            pattern: self
                .pattern
                .as_ref()
                .map(PatternAsk::normalised)
                .transpose()?,
        })
    }

    /// The same settings with what says what to make (`output`, `bloom`, `question_count`,
    /// `bloom_counts`, the two objectives) and the pictures asked for taken from `other`.
    pub fn with_focus_of(mut self, other: &Settings) -> Settings {
        self.output = other.output;
        self.bloom = other.bloom.clone();
        self.question_count = other.question_count;
        self.bloom_counts = other.bloom_counts.clone();
        self.content_objective = other.content_objective.clone();
        self.language_objective = other.language_objective.clone();
        self.pictures = other.pictures.clone();
        self.words = other.words.clone();
        self.word_extras = other.word_extras.clone();
        self.pattern = other.pattern.clone();
        self.real_examples = other.real_examples.clone();
        self
    }

    /// The teacher's 內容目標 and 語言目標, one line per objective.
    pub fn teacher_objectives(&self) -> crate::objectives::TeacherObjectives {
        crate::objectives::TeacherObjectives::from_fields(
            self.content_objective.as_deref(),
            self.language_objective.as_deref(),
        )
    }

    pub fn wants(&self, generation_option: &str) -> bool {
        self.generation.iter().any(|g| g == generation_option)
    }
}

// ---------------------------------------------------------------- brief (carried over from the SOP)

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SeedTask {
    pub id: String,
    pub paragraph_ids: Vec<String>,
    pub function: Option<InfoFunction>,
    pub text: String,
    pub sop_block_id: Option<String>,
    pub sop_task_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SeedExit {
    pub kind: ExitKind,
    pub text: String,
}

/// What a lesson's SOP put in front of the generator. Suggestions only: the teacher can edit or
/// remove every entry before generating.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Brief {
    pub tasks: Vec<SeedTask>,
    pub warmup: Vec<String>,
    pub vocabulary: Vec<String>,
    pub exit_ticket: Vec<SeedExit>,
}

impl Brief {
    pub fn validate(&self) -> Result<(), String> {
        if self.tasks.len() > MAX_LIST
            || self.warmup.len() > MAX_LIST
            || self.vocabulary.len() > MAX_LIST
            || self.exit_ticket.len() > MAX_LIST
        {
            return Err(format!("帶入的內容每一類最多 {MAX_LIST} 項。"));
        }
        let texts = self
            .tasks
            .iter()
            .map(|t| &t.text)
            .chain(&self.warmup)
            .chain(&self.vocabulary)
            .chain(self.exit_ticket.iter().map(|e| &e.text));
        for t in texts {
            max_chars("帶入的內容每一項", t, MAX_FIELD_CHARS)?;
        }
        Ok(())
    }
}
