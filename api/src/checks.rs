//! Automatic checks run on every AI output before it is shown (spec §5.2).
//!
//! All functions are pure; the pipeline records the full report in
//! `ai_interactions.check_results`.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};

use crate::ai::schemas::CoreAssistOutput;
use crate::text::contains_cjk;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CheckResult {
    pub name: &'static str,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl CheckResult {
    pub fn pass(name: &'static str) -> Self {
        Self::new(name, true, None)
    }

    pub fn fail(name: &'static str, detail: impl Into<String>) -> Self {
        Self::new(name, false, Some(detail.into()))
    }

    /// Passed when `ok`; otherwise failed with the detail `detail` writes (only then).
    pub fn check(name: &'static str, ok: bool, detail: impl FnOnce() -> String) -> Self {
        if ok {
            Self::pass(name)
        } else {
            Self::fail(name, detail())
        }
    }

    /// Passed when nothing is listed; otherwise failed with the problems joined by 「；」.
    pub fn from_problems(name: &'static str, problems: &[String]) -> Self {
        Self::check(name, problems.is_empty(), || problems.join("；"))
    }

    /// Passed because the code fixed what was wrong; `detail` says what it changed.
    pub fn repaired(name: &'static str, detail: impl Into<String>) -> Self {
        Self::new(name, true, Some(detail.into()))
    }

    pub(crate) fn new(name: &'static str, passed: bool, detail: Option<String>) -> Self {
        Self {
            name,
            passed,
            item_index: None,
            detail,
        }
    }
    pub(crate) fn at(mut self, i: usize) -> Self {
        self.item_index = Some(i);
        self
    }
}

/// What a validator made of one model output: the output with everything that failed taken
/// out, every check it ran, what to tell the model in the repair call and what the code fixed.
/// Shared by the worksheet steps and the checked calls of `generation`.
pub struct Eval<T> {
    /// The output with everything that failed taken out; `None` when nothing usable is left.
    pub output: Option<T>,
    pub results: Vec<CheckResult>,
    /// What to tell the model in the repair call.
    pub problems: Vec<String>,
    /// What the code changed in `output` (logged in `check_results.repairs`).
    pub repairs: Vec<String>,
}

impl<T> Eval<T> {
    pub fn needs_repair(&self) -> bool {
        self.results.iter().any(|r| !r.passed)
    }
}

pub fn all_passed(results: &[CheckResult]) -> bool {
    results.iter().all(|r| r.passed)
}

pub fn report(results: &[CheckResult]) -> Value {
    json!({ "passed": all_passed(results), "checks": results })
}

// ---------------------------------------------------------------- level mapping

// Heuristic for "級別是否錯換" (spec §5.2): a sentence that mentions a 大考 vocabulary level
// AND a CEFR level or a school grade AND an equating word, without a negation, is treated as
// equating the two systems. Examples flagged: 「大考第三級單字相當於 CEFR B1」,
// 「Level 4 = 高二程度」. Not flagged: 「大考六級與 CEFR 是不同系統，不能直接對應」.
static LEVEL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)level\s*[1-6]|第\s*[1-6一二三四五六]\s*級|[1-6一二三四五六]\s*級\s*(?:字|單字|詞彙|字彙)|大考\s*[1-6一二三四五六]\s*級|大考.{0,6}級別",
    )
    .expect("valid regex")
});
static CEFR_OR_GRADE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)cefr|(?:^|[^A-Za-z0-9])[abc][12](?:$|[^A-Za-z0-9])|高[一二三](?:程度|學生|生)?|國[一二三]|[七八九十]\s*年級|1[0-2]\s*年級|grade\s*(?:[7-9]|1[0-2])|(?:國小|國中|高中|高職)\s*程度",
    )
    .expect("valid regex")
});
static EQUATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[=＝≈]|等於|等同|相當於|相當|對應|對照為|即為|就是|equals?|equivalent|corresponds?|maps?\s+to")
        .expect("valid regex")
});
static NEGATION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)不能|不可|不宜|不應|不等於|不等同|不是|並非|並不|無法直接|不直接|不要|避免|\bnot\b|n't")
        .expect("valid regex")
});

/// Returns the offending sentence if `text` equates 大考 levels with CEFR levels or grades.
pub fn level_mapping_violation(text: &str) -> Option<String> {
    text.split(['。', '！', '？', '!', '?', '\n', '；', ';'])
        .map(str::trim)
        .find(|s| {
            LEVEL_RE.is_match(s)
                && CEFR_OR_GRADE_RE.is_match(s)
                && EQUATE_RE.is_match(s)
                && !NEGATION_RE.is_match(s)
        })
        .map(str::to_string)
}

// ---------------------------------------------------------------- CoRe assist

const ANSWER_PREFIXES: &[&str] = &[
    "答案",
    "參考答案",
    "範例答案",
    "建議答案",
    "標準答案",
    "示範答案",
    "你可以寫",
    "妳可以寫",
    "您可以寫",
    "可以寫成",
    "可以這樣寫",
    "你可以這樣寫",
    "範例：",
    "範例:",
    "例如你可以寫",
    "以下是範例",
    "以下是參考",
    "answer:",
    "sample answer",
    "model answer",
];
const ANSWER_ANYWHERE: &[&str] = &[
    "範例答案",
    "參考答案",
    "建議答案",
    "標準答案",
    "可直接貼上",
    "直接貼上",
    "直接填入",
    "直接複製",
];

/// Heuristic: does the text look like a filled-in answer the teacher could paste?
pub fn looks_like_pasteable_answer(text: &str) -> bool {
    let trimmed = text
        .trim_start_matches(|c: char| c.is_whitespace() || "「『\"'【(（*#-・".contains(c))
        .to_lowercase();
    ANSWER_PREFIXES.iter().any(|p| trimmed.starts_with(p))
        || ANSWER_ANYWHERE.iter().any(|p| text.contains(p))
}

/// Removes text inside 「」『』“” quotes (quoted teacher text may itself contain question marks).
fn strip_quoted(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '「' | '『' | '“' => depth += 1,
            '」' | '』' | '”' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn question_mark_count(text: &str) -> usize {
    strip_quoted(text)
        .chars()
        .filter(|c| matches!(c, '？' | '?'))
        .count()
}

/// Checks for a CoRe assist output at `requested_level`:
/// * level 1 restates the question, level 2 offers thinking dimensions — neither may be an answer;
/// * level 3 asks exactly one concrete follow-up question (ends with ？ / ?, one question mark
///   outside quotes).
pub fn check_core_assist(out: &CoreAssistOutput, requested_level: u8) -> Vec<CheckResult> {
    let text = out.text.trim();
    let mut r = vec![
        CheckResult::new(
            "level_matches",
            out.level == requested_level,
            (out.level != requested_level)
                .then(|| format!("requested {requested_level}, got {}", out.level)),
        ),
        CheckResult::new("non_empty", !text.is_empty(), None),
        CheckResult::new(
            "language_zh",
            contains_cjk(text),
            (!contains_cjk(text)).then(|| "說明需以繁體中文撰寫".to_string()),
        ),
        CheckResult::new(
            "not_pasteable_answer",
            !looks_like_pasteable_answer(text),
            looks_like_pasteable_answer(text).then(|| "輸出看起來像可直接貼上的答案".to_string()),
        ),
    ];
    let mapping = level_mapping_violation(text);
    r.push(CheckResult::new(
        "level_mapping",
        mapping.is_none(),
        mapping,
    ));
    if requested_level == 3 {
        let ends = text.ends_with('？') || text.ends_with('?');
        let n = question_mark_count(text);
        r.push(CheckResult::new(
            "single_question",
            ends && n == 1,
            (!(ends && n == 1)).then(|| format!("ends_with_question={ends}, question_marks={n}")),
        ));
    }
    r
}

/// Whitespace-insensitive form used to compare excerpts with the material: every whitespace
/// character is removed, so line breaks or doubled spaces in either text do not matter.
pub fn normalize_ws(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_writes_its_detail_only_when_it_fails() {
        assert_eq!(
            CheckResult::check("x", true, || unreachable!()),
            CheckResult::pass("x")
        );
        assert_eq!(
            CheckResult::check("x", false, || "why".into()),
            CheckResult::fail("x", "why")
        );
        assert_eq!(CheckResult::from_problems("y", &[]), CheckResult::pass("y"));
        assert_eq!(
            CheckResult::from_problems("y", &["P1".into(), "P3".into()]),
            CheckResult::fail("y", "P1；P3")
        );
    }

    fn core(level: u8, text: &str) -> CoreAssistOutput {
        CoreAssistOutput {
            level,
            text: text.into(),
        }
    }

    fn failed(r: &[CheckResult]) -> Vec<&'static str> {
        r.iter().filter(|c| !c.passed).map(|c| c.name).collect()
    }

    #[test]
    fn level_mapping_flags_equating() {
        assert!(level_mapping_violation("大考第三級單字相當於 CEFR B1。").is_some());
        assert!(level_mapping_violation("Level 4 = 高二程度").is_some());
        assert!(level_mapping_violation("這些是第五級詞彙，對應B2").is_some());
        assert!(level_mapping_violation("4級單字就是高中程度的字").is_some());
    }

    #[test]
    fn level_mapping_allows_disclaimers_and_unrelated_text() {
        assert!(level_mapping_violation("大考六級與 CEFR 是不同系統，不能直接對應。").is_none());
        assert!(level_mapping_violation("本課重點是 B1 常見的句型。").is_none());
        assert!(level_mapping_violation("請挑出第四級單字讓學生練習。").is_none());
        assert!(level_mapping_violation("學生的 L1 是中文，可以對照母語").is_none());
        assert!(level_mapping_violation("").is_none());
    }

    #[test]
    fn pasteable_answer_heuristic() {
        assert!(looks_like_pasteable_answer("答案：學生要學會倒裝句。"));
        assert!(looks_like_pasteable_answer(
            "「你可以寫：學生能用 Not only 造句」"
        ));
        assert!(looks_like_pasteable_answer("範例答案如下……"));
        assert!(looks_like_pasteable_answer(
            "Sample answer: students will..."
        ));
        assert!(!looks_like_pasteable_answer(
            "這一題想了解你希望學生最後真正學會什麼。"
        ));
        assert!(!looks_like_pasteable_answer("可以從學生的先備經驗想想。"));
    }

    #[test]
    fn core_level1_and_2_pass_with_chinese_explanation() {
        assert!(all_passed(&check_core_assist(
            &core(1, "這一題想了解的是學生最後要真正學會什麼。"),
            1
        )));
        assert!(all_passed(&check_core_assist(
            &core(2, "・學生的先備經驗？\n・真實溝通情境"),
            2
        )));
    }

    #[test]
    fn core_rejects_wrong_level_english_empty_and_answers() {
        assert_eq!(
            failed(&check_core_assist(&core(2, "這題在問什麼。"), 1)),
            vec!["level_matches"]
        );
        assert_eq!(
            failed(&check_core_assist(
                &core(1, "This question asks what students learn."),
                1
            )),
            vec!["language_zh"]
        );
        assert!(failed(&check_core_assist(&core(1, "   "), 1)).contains(&"non_empty"));
        assert_eq!(
            failed(&check_core_assist(&core(1, "答案：學生要會倒裝句。"), 1)),
            vec!["not_pasteable_answer"]
        );
    }

    #[test]
    fn core_level3_requires_exactly_one_question() {
        let ok = core(
            3,
            "你提到「學生會搞混？」，你會用哪個課堂情境讓學生用到它？",
        );
        assert!(
            all_passed(&check_core_assist(&ok, 3)),
            "{:?}",
            check_core_assist(&ok, 3)
        );
        let two = core(3, "你為什麼這樣安排？學生會怎麼回應？");
        assert_eq!(failed(&check_core_assist(&two, 3)), vec!["single_question"]);
        let statement = core(3, "你可以再想想學生的反應。");
        assert_eq!(
            failed(&check_core_assist(&statement, 3)),
            vec!["single_question"]
        );
    }

    #[test]
    fn report_shape() {
        let r = check_core_assist(&core(1, "說明題意。"), 1);
        let v = report(&r);
        assert_eq!(v["passed"], json!(true));
        assert!(v["checks"].as_array().unwrap().len() >= 4);
    }
}
