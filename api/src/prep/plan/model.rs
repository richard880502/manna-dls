//! The activity plan's caps, stored types and the raw shapes the model writes.

use serde::{Deserialize, Serialize};

use crate::worksheet::Bloom;

/// The three phases of a lesson plan (fixed labels).
pub const PHASE_WARMUP: &str = "引起動機";
pub const PHASE_DEVELOP: &str = "發展活動";
pub const PHASE_WRAP_UP: &str = "統整與評量";
pub const PHASES: [&str; 3] = [PHASE_WARMUP, PHASE_DEVELOP, PHASE_WRAP_UP];
/// The 引起動機 options, as the page and the kit name them.
pub const OPTION_NAMES_ZH: [&str; 3] = ["選項一", "選項二", "選項三"];

/// How the students work in a step (SIOP A2: at least two of them in a lesson; fixed labels).
pub const GROUP_CLASS: &str = "全班";
pub const GROUP_PAIR: &str = "兩人一組";
pub const GROUP_SMALL: &str = "小組";
pub const GROUP_SOLO: &str = "個人";
pub const GROUPINGS: [&str; 4] = [GROUP_CLASS, GROUP_PAIR, GROUP_SMALL, GROUP_SOLO];
/// A group of three or more lists at least this many member roles (主持、記錄、計時、報告…).
pub const SMALL_GROUP_ROLES_MIN: usize = 3;

/// The language skills a step uses (SIOP A3: all four in a lesson), in this order.
pub const SKILLS: [&str; 4] = ["聽", "說", "讀", "寫"];
pub const SKILL_SPEAKING: &str = "說";
/// The Bloom levels a 高層次問題 may be tagged with.
pub const HIGHER_ORDER: [Bloom; 3] = [Bloom::Analyze, Bloom::Evaluate, Bloom::Create];

// ---------------------------------------------------------------- caps

pub const PLAN_TITLE_CHARS: usize = 100;
/// 設計理由: one sentence.
pub const DESIGN_REASON_CHARS: usize = 80;
/// Goals of each group (內容目標, 語言目標): 1–2 each (SIOP R1: one as a rule, at most two;
/// `prep_activity` version 4; version 3 asked for 1–3).
pub const GOAL_GROUP_MIN: usize = 1;
pub const GOAL_GROUP_MAX: usize = 2;
/// A goal the teacher gave or adopted is kept as written, up to the length of the objective
/// field (`Settings.objective`).
pub const TEACHER_GOAL_CHARS: usize = 300;
/// 「學生要用［語言目標］，才能［內容目標］」: one sentence.
pub const RELATION_CHARS: usize = 200;
pub const KEY_WORDS_MAX: usize = 8;
pub const KEY_WORD_CHARS: usize = 40;
pub const KEY_WORD_ZH_CHARS: usize = 80;
pub const MATERIALS_MAX: usize = 5;
pub const MATERIAL_CHARS: usize = 60;
pub const QUESTIONS_MAX: usize = 4;
pub const QUESTION_CHARS: usize = 200;
pub const BACKGROUND_CHARS: usize = 200;
pub const REVIEW_CHARS: usize = 200;
pub const ROLES_MAX: usize = 6;
pub const ROLE_CHARS: usize = 20;
pub const ROLE_TASK_CHARS: usize = 100;
pub const MONITORING_CHARS: usize = 150;
pub const SCAFFOLDING_CHARS: usize = 150;
/// A goal in Chinese, for the teacher: one sentence.
pub const GOAL_ZH_CHARS: usize = 150;
/// The same goal in English, for the students: one sentence.
pub const GOAL_EN_CHARS: usize = 200;
pub const GOAL_CODES_MAX: usize = 3;
pub const CODE_CHARS: usize = 60;
pub const STEPS_MIN: usize = 3;
pub const STEPS_MAX: usize = 6;
pub const STEP_TITLE_CHARS: usize = 60;
pub const IDEA_CHARS: usize = 300;
pub const OPTIONS_MAX: usize = 3;
pub const OPTION_SCRIPT_LINES: usize = 4;
pub const STEP_SCRIPT_LINES: usize = 6;
pub const SCRIPT_LINE_CHARS: usize = 200;
pub const STUCK_TIP_CHARS: usize = 200;
/// Bloom levels of one step.
pub const STEP_BLOOM_MAX: usize = 3;
pub const MINUTES_MIN: i64 = 1;
pub const MINUTES_MAX: i64 = 50;

pub const ANSWER_CHARS: usize = 2500;
pub const ANSWER_PARAGRAPHS: usize = 10;
pub const ANSWER_PARAGRAPH_CHARS: usize = 400;
pub const FOLLOW_UPS_MAX: usize = 3;
pub const FOLLOW_UP_CHARS: usize = 40;

/// Items of one revised block (the `item_count` its changes are checked against).
pub const CHANGE_ITEMS_MAX: usize = 12;

/// Curriculum candidates put in front of the model (activity) and listed (resources).
pub const CURRICULUM_TOP: usize = 8;
/// The teacher's own materials listed by 找教學資源.
pub const MATERIALS_TOP: usize = 5;

// ---------------------------------------------------------------- results

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CurriculumRef {
    pub code: String,
    pub text: String,
}

/// The two groups of an activity plan's goals, as SIOP separates them (the SOP's
/// `sop_objectives` uses the same split).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum GoalKind {
    /// 內容目標: what students will learn or do with the content.
    Content,
    /// 語言目標: the English functions, structures or vocabulary they use to do it.
    Language,
}

impl GoalKind {
    /// In the order they are written and shown.
    pub const ALL: [GoalKind; 2] = [GoalKind::Content, GoalKind::Language];

    pub fn label(self) -> &'static str {
        match self {
            GoalKind::Content => "內容目標",
            GoalKind::Language => "語言目標",
        }
    }
}

/// The four kinds of 語言目標 SIOP lists (academic vocabulary; language skills and functions;
/// language structures or grammar; language learning strategies). Manna drafts a strategy goal
/// first (SIOP R2, a team decision), so the strategy comes first here, in the schema and in a
/// plan's 語言目標.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum LanguageCategory {
    /// 學習策略 (rereading when lost, predicting then checking, previewing headings…).
    Strategy,
    /// 語言功能 (describe, compare, predict, explain causes…).
    Function,
    /// 語言結構或文法.
    Structure,
    /// 學術字彙.
    Vocabulary,
}

impl LanguageCategory {
    /// In the order the model is offered them (the strategy first).
    pub const ALL: [LanguageCategory; 4] = [
        LanguageCategory::Strategy,
        LanguageCategory::Function,
        LanguageCategory::Structure,
        LanguageCategory::Vocabulary,
    ];

    pub fn label(self) -> &'static str {
        let key = match self {
            LanguageCategory::Strategy => "strategy",
            LanguageCategory::Function => "function",
            LanguageCategory::Structure => "structure",
            LanguageCategory::Vocabulary => "vocabulary",
        };
        crate::objectives::category_label(key)
    }

    pub fn from_label(s: &str) -> Option<Self> {
        let label = s.trim();
        if label == "句型文法" {
            return Some(Self::Structure);
        }
        Self::ALL.into_iter().find(|c| c.label() == label)
    }
}

/// A goal of an activity plan. Since version 3 of `prep_activity` every goal has a `kind` and
/// is written twice: `zh` for the teacher, `en` for the students. A plan made with an earlier
/// version has one Chinese line per goal, stored as `text`: it is read into `zh`, without a
/// `kind` and with an empty `en` (the stored JSON itself is never rewritten).
///
/// Since version 4 a 語言目標 also says which kind it is (`category`), which 內容目標 it serves
/// (`supports`, 1-based among the plan's 內容目標) and how, in one sentence (`relation`:
/// 「學生要用［語言目標］，才能［內容目標］」); a goal the teacher gave or adopted is kept word for
/// word and marked `from_teacher`. Plans made before have none of these.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Goal {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<GoalKind>,
    #[serde(alias = "text")]
    pub zh: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub en: String,
    pub curriculum_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<LanguageCategory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports: Option<usize>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub relation: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub from_teacher: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Goal {
    /// A goal of `kind` with its two lines and codes (none of the version 4 additions).
    pub fn new(kind: GoalKind, zh: &str, en: &str, curriculum_codes: Vec<String>) -> Self {
        Goal {
            kind: Some(kind),
            zh: zh.to_string(),
            en: en.to_string(),
            curriculum_codes,
            category: None,
            supports: None,
            relation: String::new(),
            from_teacher: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StepOption {
    pub title: String,
    pub idea: String,
    pub script: Vec<String>,
    pub minutes: i64,
}

/// What one member of a pair or a small group does (「夥伴 A」「主持」…).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Role {
    pub role: String,
    pub task: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Step {
    pub phase: String,
    pub title: String,
    pub minutes: i64,
    pub idea: String,
    pub options: Vec<StepOption>,
    pub script: Vec<String>,
    pub stuck_tip: String,
    /// The Bloom levels the step works on (≤3, in Bloom order). Plans made with version 1 of
    /// `prep_activity` have none.
    #[serde(default)]
    pub bloom: Vec<Bloom>,
    /// Version 4 (SIOP A2, A3, A6); plans made before read as empty. One of [`GROUPINGS`].
    #[serde(default)]
    pub grouping: String,
    /// 兩人一組: what each partner does (2); 小組: the member roles (≥3); otherwise none.
    #[serde(default)]
    pub roles: Vec<Role>,
    /// How the teacher monitors (always written for a 小組).
    #[serde(default)]
    pub monitoring: String,
    /// 聽／說／讀／寫, in that order.
    #[serde(default)]
    pub skills: Vec<String>,
    /// 鷹架方式 (modelling, sentence frames, a graphic organiser…).
    #[serde(default)]
    pub scaffolding: String,
}

/// A 關鍵字彙 of the lesson: the word as in the text, what it means or how it is used.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KeyWord {
    pub word: String,
    pub zh: String,
}

/// A 高層次問題 (English), tagged analyze / evaluate / create.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HigherQuestion {
    pub question: String,
    pub bloom: Bloom,
}

/// 規劃教學活動: what the teacher gets (`result` of an `activity` turn).
///
/// The fields follow the SIOP lesson plan (A6): 目標, 關鍵字彙, 教材, 高層次問題, 背景連結, the
/// steps (each with its 分組方式, 語言技能 and 鷹架), 複習與評量. Everything after `goals` but
/// `steps` and `curriculum` is new in version 4 of `prep_activity`; a plan made before reads
/// them as empty.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ActivityPlan {
    pub title: String,
    /// The 內容目標 first, then the 語言目標 (version 3); one list without kinds before.
    pub goals: Vec<Goal>,
    #[serde(default)]
    pub key_vocabulary: Vec<KeyWord>,
    /// 教材與教具.
    #[serde(default)]
    pub materials: Vec<String>,
    #[serde(default)]
    pub higher_order_questions: Vec<HigherQuestion>,
    /// 背景連結: the students' experience or prior knowledge the warm-up connects to (A1).
    #[serde(default)]
    pub background: String,
    pub steps: Vec<Step>,
    /// 複習: how the key words and concepts are reviewed.
    #[serde(default)]
    pub review: String,
    /// 評量: how the teacher checks every goal.
    #[serde(default)]
    pub assessment: String,
    /// 設計理由: why the lesson is arranged this way for the class, in one sentence (#635); ""
    /// without a class profile, and in plans made before.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub design_reason: String,
    /// The candidates actually cited, text from the knowledge base.
    pub curriculum: Vec<CurriculumRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ResourceItem {
    pub code: String,
    pub text: String,
    pub school_track: Option<String>,
    pub similarity: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MaterialRef {
    pub id: i64,
    pub title: String,
}

/// 找教學資源 (`result` of a `resources` turn).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Resources {
    pub curriculum: Vec<ResourceItem>,
    pub materials: Vec<MaterialRef>,
    pub note: String,
}

/// 直接問 AI (`result` of an `ask` turn, and the model's output).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Answer {
    pub answer: String,
    pub follow_ups: Vec<String>,
}

/// What the model writes for `prep_ask`: the answer as separate paragraphs or points. gemma
/// under a JSON schema tends to end a string where it wants a line break ("以下三個活動：" and
/// nothing after it), so every line is its own array item and the server joins them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RawAnswer {
    pub paragraphs: Vec<String>,
    pub follow_ups: Vec<String>,
}

// ---------------------------------------------------------------- what the model writes

/// A goal as the model writes it; its group is the array it is in. A 語言目標 (version 4) also
/// has `supports` (`"C1"` / `"C2"`, the 內容目標 it serves), `category` (a
/// [`LanguageCategory`] label) and `relation`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RawGoal {
    #[serde(default)]
    pub supports: String,
    #[serde(default)]
    pub category: String,
    pub zh: String,
    pub en: String,
    #[serde(default)]
    pub relation: String,
    pub curriculum_codes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawRole {
    pub role: String,
    pub task: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawWord {
    pub word: String,
    pub zh: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawQuestion {
    pub question: String,
    pub bloom: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawOption {
    pub title: String,
    pub idea: String,
    pub script: Vec<String>,
    pub minutes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawStep {
    pub phase: String,
    pub title: String,
    pub minutes: i64,
    pub idea: String,
    /// Version 4 of the prompt (SIOP A2, A3, A6).
    #[serde(default)]
    pub grouping: String,
    #[serde(default)]
    pub roles: Vec<RawRole>,
    #[serde(default)]
    pub monitoring: String,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub scaffolding: String,
    /// Version 2 of the prompt; an id outside the set is dropped by the server.
    #[serde(default)]
    pub bloom: Vec<String>,
    pub options: Vec<RawOption>,
    pub script: Vec<String>,
    pub stuck_tip: String,
}

/// What the model writes for `prep_activity` (version 4): the two goal groups are two arrays,
/// so the schema itself asks for both (1–2 each); the server puts them into `goals` with their
/// `kind`. The A6 fields follow, in the order of the SIOP lesson plan.
#[derive(Debug, Clone, Deserialize)]
pub struct RawPlan {
    pub title: String,
    pub content_goals: Vec<RawGoal>,
    pub language_goals: Vec<RawGoal>,
    #[serde(default)]
    pub key_vocabulary: Vec<RawWord>,
    #[serde(default)]
    pub materials: Vec<String>,
    #[serde(default)]
    pub higher_order_questions: Vec<RawQuestion>,
    #[serde(default)]
    pub background: String,
    pub steps: Vec<RawStep>,
    #[serde(default)]
    pub review: String,
    #[serde(default)]
    pub assessment: String,
    #[serde(default)]
    pub design_reason: String,
}

/// The schema key of a goal group.
pub(super) fn goals_key(kind: GoalKind) -> &'static str {
    match kind {
        GoalKind::Content => "content_goals",
        GoalKind::Language => "language_goals",
    }
}

#[derive(Debug, Clone)]
pub struct RawChange {
    pub title: String,
    pub instructions: String,
    pub items: Vec<crate::worksheet::schemas::RawOutItem>,
}
