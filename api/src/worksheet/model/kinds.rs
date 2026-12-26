use super::{
    Level, FMT_BLANK, FMT_CHOICE, FMT_MATCHING, FMT_ORGANIZER, FMT_PARAGRAPH, FMT_SHORT, FMT_TABLE,
    FMT_TRUE_FALSE, GEN_FRAMES, GEN_WARMUP, GEN_WORD_LIST,
};
use crate::text::clip_chars;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

// ---------------------------------------------------------------- the six levels

/// One of Bloom's six cognitive levels, ordered from remember (lowest) to create (highest).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Bloom {
    Remember,
    Understand,
    Apply,
    Analyze,
    Evaluate,
    Create,
}

impl Bloom {
    pub const ALL: [Bloom; 6] = [
        Bloom::Remember,
        Bloom::Understand,
        Bloom::Apply,
        Bloom::Analyze,
        Bloom::Evaluate,
        Bloom::Create,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Remember => "remember",
            Self::Understand => "understand",
            Self::Apply => "apply",
            Self::Analyze => "analyze",
            Self::Evaluate => "evaluate",
            Self::Create => "create",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.as_str() == s.trim())
    }

    /// 0 for remember … 5 for create.
    pub fn rank(self) -> usize {
        self as usize
    }

    /// The Chinese label shown to teachers: 記憶、理解…
    pub fn label(self) -> &'static str {
        match self {
            Self::Remember => "記憶",
            Self::Understand => "理解",
            Self::Apply => "應用",
            Self::Analyze => "分析",
            Self::Evaluate => "評鑑",
            Self::Create => "創造",
        }
    }

    pub fn english(self) -> &'static str {
        match self {
            Self::Remember => "Remember",
            Self::Understand => "Understand",
            Self::Apply => "Apply",
            Self::Analyze => "Analyze",
            Self::Evaluate => "Evaluate",
            Self::Create => "Create",
        }
    }

    /// What the students do at this level (prompt text).
    pub fn definition(self) -> &'static str {
        match self {
            Self::Remember => "回想或找出文本明白寫出的事實（人物、事件、時間、地點、數字、細節）。",
            Self::Understand => {
                "解釋、改述、摘要文本的意思，或從上下文推知詞義（例如段落主旨、用自己的話說明）。"
            }
            Self::Apply => "把文本的概念或語言用在新的情境（例如自己的生活、學校，或用文中的詞語造句）。",
            Self::Analyze => {
                "分析關係：因果、比較、文章結構、寫作目的，或分辨事實與意見（例如作者為什麼這樣寫、第 2 段和第 3 段有什麼不同）。"
            }
            Self::Evaluate => "根據文本的證據做判斷並說明理由（例如是否同意、哪一個做法最好，並舉出文中的理由）。",
            Self::Create => "根據文本產出新的東西（例如改寫結局、設計海報或計畫、寫出想問作者的問題）。",
        }
    }

    /// English question stems for EFL high-school students (prompt text).
    pub fn stems(self) -> &'static str {
        match self {
            Self::Remember => {
                "Who / What / When / Where …? According to paragraph n, …? List the …"
            }
            Self::Understand => {
                "What is the main idea of paragraph n? In your own words, …? What does \"X\" mean in paragraph n?"
            }
            Self::Apply => {
                "How could you use … at your school? Give an example from your own life of … Use \"X\" in a sentence about …"
            }
            Self::Analyze => {
                "Why does the writer …? Compare paragraph 2 and 3. What is the purpose of …? Which sentence is an opinion?"
            }
            Self::Evaluate => {
                "Do you agree that …? Give two reasons from the text. Which solution is the best, and why?"
            }
            Self::Create => {
                "Write a new ending … Design a poster/plan … Write three questions you would ask the writer."
            }
        }
    }

    /// The answer formats that suit this level (fixed labels, in the contract's order).
    pub fn formats(self) -> &'static [&'static str] {
        match self {
            Self::Remember => &[
                FMT_CHOICE,
                FMT_TRUE_FALSE,
                FMT_BLANK,
                FMT_MATCHING,
                FMT_SHORT,
            ],
            Self::Understand => &[FMT_CHOICE, FMT_BLANK, FMT_SHORT, FMT_MATCHING],
            Self::Apply => &[FMT_SHORT, FMT_BLANK],
            Self::Analyze => &[FMT_TABLE, FMT_ORGANIZER, FMT_SHORT, FMT_CHOICE],
            Self::Evaluate => &[FMT_SHORT, FMT_PARAGRAPH],
            Self::Create => &[FMT_PARAGRAPH, FMT_SHORT],
        }
    }

    /// Remember and understand questions must quote the text as their evidence.
    pub fn needs_evidence(self) -> bool {
        matches!(self, Self::Remember | Self::Understand)
    }

    /// The 學生任務 labels of a block of this level.
    pub fn student_tasks(self) -> &'static [&'static str] {
        match self {
            Self::Remember | Self::Understand => &["理解內容"],
            Self::Apply => &["字彙練習"],
            Self::Analyze => &["推論／預測", "比較／分類"],
            Self::Evaluate => &["評估／提出理由"],
            Self::Create => &["寫作"],
        }
    }

    /// The fixed part of a block's title (after 「Part A · 」).
    pub fn title_name(self) -> &'static str {
        match self {
            Self::Remember => "Find the Facts",
            Self::Understand => "Understand the Text",
            Self::Apply => "Use It",
            Self::Analyze => "Look Closer",
            Self::Evaluate => "What Do You Think?",
            Self::Create => "Make Something New",
        }
    }

    /// The block's instruction (作答指示) when the model wrote none (prompt version 2 writes
    /// steps, not instructions): one sentence that introduces the part, in the form the PI asked
    /// for introductions (「In this …, you will …」, migration 0053). How to work is the steps
    /// printed under it, so it names no answer format, and it points at no paragraph (where the
    /// answer is stays for the students to find). Issue #533.
    pub fn intro(self) -> &'static str {
        match self {
            Self::Remember => "In this part, you will find facts that the text gives.",
            Self::Understand => "In this part, you will think about what the text means.",
            Self::Apply => "In this part, you will use ideas from the text in a new situation.",
            Self::Analyze => "In this part, you will look at how the ideas in the text connect.",
            Self::Evaluate => {
                "In this part, you will decide what you think about the text and give reasons."
            }
            Self::Create => "In this part, you will use ideas from the text to make something new.",
        }
    }

    /// The tag printed after a question in the teacher version: 〔Bloom：分析 Analyze〕.
    pub fn tag(self) -> String {
        format!("〔Bloom：{} {}〕", self.label(), self.english())
    }
}

impl<'de> Deserialize<'de> for Bloom {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Bloom::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "「{}」不是 Bloom 認知層次的選項（remember、understand、apply、analyze、evaluate、create）。",
                clip_chars(&s, 40)
            ))
        })
    }
}

// ---------------------------------------------------------------- what to generate

/// What a worksheet generation makes: the full worksheet (the existing pipeline), reading
/// comprehension questions, or a 差異化學習單 (`tiered`, formerly 分層練習).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Output {
    #[default]
    Worksheet,
    Comprehension,
    Tiered,
    /// 單字學習單 (#642): fixed steps that teach exactly the teacher's words.
    Vocabulary,
    /// 句型學習單 (#642): fixed steps that teach one sentence pattern.
    Pattern,
}

impl Output {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Worksheet => "worksheet",
            Self::Comprehension => "comprehension",
            Self::Tiered => "tiered",
            Self::Vocabulary => "vocabulary",
            Self::Pattern => "pattern",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::Worksheet,
            Self::Comprehension,
            Self::Tiered,
            Self::Vocabulary,
            Self::Pattern,
        ]
        .into_iter()
        .find(|o| o.as_str() == s.trim())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Worksheet => "學習單",
            Self::Comprehension => "閱讀理解題",
            Self::Tiered => "差異化學習單",
            Self::Vocabulary => "單字學習單",
            Self::Pattern => "句型學習單",
        }
    }

    /// Generated per Bloom level (`worksheet::ai::levels`).
    pub fn by_bloom(self) -> bool {
        matches!(self, Self::Comprehension | Self::Tiered)
    }

    pub const fn shows_objectives(self) -> bool {
        matches!(self, Self::Tiered)
    }

    pub fn default_count(self) -> usize {
        match self {
            Self::Tiered => DEFAULT_TIERED_COUNT,
            _ => DEFAULT_COMPREHENSION_COUNT,
        }
    }

    /// The 產生設定 options this output has nothing to do with: a 閱讀理解題 has no warm-up, no
    /// word bank (字詞表) and no sentence frames. Its settings page does not offer them; they are
    /// only carried over from the worksheet's defaults (or a 完整學習單 chosen before), so the
    /// generation's settings (`content.chosen`) leave them out instead of claiming them.
    pub fn unused_generation(self) -> &'static [&'static str] {
        match self {
            Self::Comprehension => &[GEN_WARMUP, GEN_WORD_LIST, GEN_FRAMES],
            _ => &[],
        }
    }
}

impl<'de> Deserialize<'de> for Output {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Output::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "「{}」不是「要做什麼」的選項（worksheet、comprehension、tiered、vocabulary、pattern）。",
                clip_chars(&s, 40)
            ))
        })
    }
}

pub const DEFAULT_COMPREHENSION_COUNT: usize = 8;
/// Every question of a 差異化學習單 is in all three versions (T2), so one per level by default
/// (before the redesign the 12 questions were spread over the versions).
pub const DEFAULT_TIERED_COUNT: usize = 6;
pub const QUESTION_COUNT_RANGE: std::ops::RangeInclusive<i32> = 3..=30;
/// Most questions of one level in `bloom_counts`.
pub const MAX_LEVEL_COUNT: i32 = 12;

/// Keeps the levels in Bloom order, without duplicates.
pub fn normalise_bloom_levels(levels: &[Bloom]) -> Vec<Bloom> {
    Bloom::ALL
        .into_iter()
        .filter(|b| levels.contains(b))
        .collect()
}

/// Checks `bloom_counts`: every count 0–12 and 3–30 in all.
pub fn check_counts(counts: &BTreeMap<Bloom, i32>) -> Result<(), String> {
    let total: i32 = counts.values().sum();
    if counts.values().any(|n| !(0..=MAX_LEVEL_COUNT).contains(n))
        || !QUESTION_COUNT_RANGE.contains(&total)
    {
        return Err(format!(
            "每個 Bloom 層次的題數需為 0 到 {MAX_LEVEL_COUNT} 題，合計 {} 到 {} 題。",
            QUESTION_COUNT_RANGE.start(),
            QUESTION_COUNT_RANGE.end()
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------- support forms (T3)

/// The support printed under a question, from least to most (T3: 預填較多字的克漏字 → 只給字庫 →
/// 句型框架 → 句首 → 不給支持). The order of the variants is the amount of support.
#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum SupportKind {
    #[default]
    None,
    SentenceStarter,
    SentenceFrame,
    WordBank,
    Cloze,
}

impl SupportKind {
    pub const ALL: [SupportKind; 5] = [
        SupportKind::None,
        SupportKind::SentenceStarter,
        SupportKind::SentenceFrame,
        SupportKind::WordBank,
        SupportKind::Cloze,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::SentenceStarter => "sentence_starter",
            Self::SentenceFrame => "sentence_frame",
            Self::WordBank => "word_bank",
            Self::Cloze => "cloze",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s.trim())
    }

    /// The teacher's name of the form.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "不給支持",
            Self::SentenceStarter => "句首",
            Self::SentenceFrame => "句型框架",
            Self::WordBank => "字庫",
            Self::Cloze => "預填克漏字",
        }
    }

    /// The English heading printed above the support on the sheet.
    pub fn heading(self) -> &'static str {
        match self {
            Self::None => "",
            Self::SentenceStarter => "Start like this",
            Self::SentenceFrame => "Sentence frame",
            Self::WordBank => "Word bank",
            Self::Cloze => "Fill in the blanks",
        }
    }
}

/// One version of a question of a 差異化學習單: the same question, with this version's support
/// and the answer this version expects (T3–T6).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ItemTier {
    pub level: Level,
    #[serde(default)]
    pub support_kind: SupportKind,
    /// The complete sentence a cloze or sentence frame is cut from (T4). Teacher version only.
    #[serde(default)]
    pub model_sentence: String,
    /// What this version prints under the question, one line each; blanks are 「___」.
    #[serde(default)]
    pub support: Vec<String>,
    /// Words printed as a word bank: for a cloze or frame, the words it took out.
    #[serde(default)]
    pub word_bank: Vec<String>,
    /// The answer expected in this version (基礎版 accepts a phrase). Teacher version only.
    #[serde(default)]
    pub answer: String,
    /// How to score the answer in this version (評分說明, Chinese). Teacher version only.
    #[serde(default)]
    pub scoring: String,
    /// This version's own wording of the question; empty: the question's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prompt: String,
    /// This version's wording of the choices, same count and order; empty: the question's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// 怎麼開始: guiding questions, one per line (基礎版 2–3; 進階版 none).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub start: Vec<String>,
    /// 怎麼分享: the share frame (opening, blanks, thank-you).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub share: String,
}

// ---------------------------------------------------------------- the types

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerKind {
    #[default]
    TChart,
    Venn,
    Sequence,
    CauseEffect,
    ProblemSolution,
    StoryMap,
    Kwl,
    MindMap,
    /// Two ideas joined by a linking phrase, one pair a section: the label is the left idea,
    /// the first cell the phrase and the second the right idea (#687).
    ConceptMap,
}

/// How a type is laid out on paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Headed columns with rows of cells (T-chart, KWL).
    Columns,
    /// Boxes joined by arrows (sequence, cause → effect, problem → solution).
    Chain,
    /// Two overlapping circles: only A, both, only B.
    Venn,
    /// A centre with branches around it (mind map).
    Web,
    /// Labelled rows (story map).
    Rows,
    /// Two boxes joined by an arrow with a phrase on it (concept map).
    Relations,
}

impl OrganizerKind {
    pub const ALL: [OrganizerKind; 9] = [
        OrganizerKind::TChart,
        OrganizerKind::Venn,
        OrganizerKind::Sequence,
        OrganizerKind::CauseEffect,
        OrganizerKind::ProblemSolution,
        OrganizerKind::StoryMap,
        OrganizerKind::Kwl,
        OrganizerKind::MindMap,
        OrganizerKind::ConceptMap,
    ];

    /// The types a model may choose for a question: the eight its prompts describe. A concept
    /// map is made by the 單字學習單, or chosen by the teacher.
    pub const FOR_MODEL: [OrganizerKind; 8] = [
        OrganizerKind::TChart,
        OrganizerKind::Venn,
        OrganizerKind::Sequence,
        OrganizerKind::CauseEffect,
        OrganizerKind::ProblemSolution,
        OrganizerKind::StoryMap,
        OrganizerKind::Kwl,
        OrganizerKind::MindMap,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TChart => "t_chart",
            Self::Venn => "venn",
            Self::Sequence => "sequence",
            Self::CauseEffect => "cause_effect",
            Self::ProblemSolution => "problem_solution",
            Self::StoryMap => "story_map",
            Self::Kwl => "kwl",
            Self::MindMap => "mind_map",
            Self::ConceptMap => "concept_map",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// The teacher's name of the type.
    pub fn label(self) -> &'static str {
        match self {
            Self::TChart => "T 字表",
            Self::Venn => "文氏圖",
            Self::Sequence => "順序鏈",
            Self::CauseEffect => "因果鏈",
            Self::ProblemSolution => "問題與解決",
            Self::StoryMap => "故事地圖",
            Self::Kwl => "KWL 表",
            Self::MindMap => "心智圖",
            Self::ConceptMap => "概念圖",
        }
    }

    /// The English name (accessibility text, never a heading on paper).
    pub fn english(self) -> &'static str {
        match self {
            Self::TChart => "T-chart",
            Self::Venn => "Venn diagram",
            Self::Sequence => "Sequence chain",
            Self::CauseEffect => "Cause and effect chain",
            Self::ProblemSolution => "Problem and solution",
            Self::StoryMap => "Story map",
            Self::Kwl => "KWL chart",
            Self::MindMap => "Mind map",
            Self::ConceptMap => "Concept map",
        }
    }

    pub fn family(self) -> Family {
        match self {
            Self::TChart | Self::Kwl => Family::Columns,
            Self::Sequence | Self::CauseEffect | Self::ProblemSolution => Family::Chain,
            Self::Venn => Family::Venn,
            Self::MindMap => Family::Web,
            Self::ConceptMap => Family::Relations,
            Self::StoryMap => Family::Rows,
        }
    }

    /// Fewest and most sections.
    pub fn sections(self) -> (usize, usize) {
        match self {
            Self::TChart => (2, 2),
            Self::Venn | Self::Kwl => (3, 3),
            Self::Sequence | Self::MindMap | Self::ConceptMap => (3, 6),
            Self::CauseEffect => (2, 6),
            Self::ProblemSolution => (2, 4),
            Self::StoryMap => (5, 5),
        }
    }

    /// Most cells in one section.
    pub fn max_cells(self) -> usize {
        match self.family() {
            Family::Columns => MAX_CELLS,
            Family::Venn => 5,
            Family::Rows => 4,
            Family::Web => 3,
            Family::Chain | Family::Relations => 2,
        }
    }

    /// How many cells a section of a new organizer of this type has.
    pub(in crate::worksheet) fn new_cells(self, index: usize) -> usize {
        match self {
            Self::TChart | Self::Kwl | Self::Venn => 3,
            Self::StoryMap if index == 3 => 3,
            Self::MindMap | Self::ConceptMap => 2,
            _ => 1,
        }
    }

    /// The label a section at `index` of `count` gets when it has none.
    pub fn default_label(self, index: usize, count: usize) -> String {
        let pick = |list: &[&str]| list.get(index).copied().unwrap_or("").to_string();
        match self {
            Self::TChart => pick(&["Topic A", "Topic B"]),
            Self::Venn => pick(&["Topic A", "Both", "Topic B"]),
            Self::Kwl => pick(&["What I Know", "What I Want to Know", "What I Learned"]),
            Self::StoryMap => pick(&["Setting", "Characters", "Problem", "Events", "Solution"]),
            Self::Sequence if index == 0 => "First".to_string(),
            Self::Sequence if index + 1 == count => "Finally".to_string(),
            Self::Sequence => pick(&["", "Next", "Then", "After that", "Later"]),
            Self::CauseEffect if index == 0 => "Cause".to_string(),
            Self::CauseEffect => "Effect".to_string(),
            Self::ProblemSolution if index == 0 => "Problem".to_string(),
            Self::ProblemSolution if index + 1 == count && count >= 3 => "Result".to_string(),
            Self::ProblemSolution => "Solution".to_string(),
            Self::MindMap => format!("Idea {}", index + 1),
            Self::ConceptMap => format!("Word {}", index + 1),
        }
    }
}

/// Most cells of one section (rows of a column).
pub const MAX_CELLS: usize = 6;
