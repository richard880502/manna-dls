//! The words and numbers that open a task on a worksheet (「一、」 「Part A」 「(一)」 「Task 1」
//! 「Warm-up」), shared by the draft check's blocks and [`super::from_text`].

use std::sync::LazyLock;

use regex::Regex;

use crate::lesson_text::is_heading_like;

const HAN_DIGITS: &str = "壹貳參肆伍陸柒捌玖拾一二三四五六七八九十";

/// 「一、」, 「第一部分」, 「II. 」, "Part A", "Unit 3", "Lesson Two".
pub(crate) static TASK_MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?:第\s*[{HAN_DIGITS}0-9０-９]{{1,3}}\s*(?:部\s*分|大\s*題|單\s*元|節|課|關|站)|[{HAN_DIGITS}]{{1,3}}\s*[、.．]|(?:I{{1,3}}|IV|VI{{0,3}}|IX|X)(?:\s*[、．]|\.\s)|(?i:(?:part|section|unit|lesson|chapter|module)(?:\s*\d{{1,2}}|\s+(?:[a-h]|[ivx]{{1,4}}|one|two|three|four|five|six|seven|eight|nine|ten))\b))"
    ))
    .unwrap()
});

/// 「(一)」, "Task 2", "Activity B", "Step 1".
pub(crate) static SUBTASK_MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^(?:[(（]\s*[{HAN_DIGITS}]{{1,3}}\s*[)）]|(?i:(?:task|activity|step|stage|exercise|practice|round|station)(?:\s*\d{{1,2}}|\s+(?:[a-h]|one|two|three|four|five|six))\b))"
    ))
    .unwrap()
});

/// Section names a worksheet task often starts with. Longer names first where one starts
/// another.
const NAMES: &[&str] = &[
    "warm-up",
    "warm up",
    "warmup",
    "warmer",
    "lead-in",
    "lead in",
    "pre-reading",
    "while-reading",
    "post-reading",
    "pre-listening",
    "while-listening",
    "post-listening",
    "before you read",
    "while you read",
    "after you read",
    "reading comprehension",
    "comprehension check",
    "comprehension",
    "reading",
    "vocabulary",
    "word bank",
    "key words",
    "keywords",
    "grammar",
    "sentence patterns",
    "listening",
    "speaking",
    "writing",
    "pronunciation",
    "discussion",
    "group work",
    "pair work",
    "role play",
    "role-play",
    "presentation",
    "reflection",
    "self-assessment",
    "self assessment",
    "self-evaluation",
    "peer review",
    "exit ticket",
    "exit slip",
    "exit card",
    "homework",
    "assignment",
    "review",
    "wrap-up",
    "wrap up",
    "extension",
    "challenge",
    "summary",
    "graphic organizer",
    "cloze",
    "translation",
    "learning objectives",
    "learning goals",
    "learning targets",
    "objectives",
    "brainstorming",
    "quiz",
    "answer key",
    "think and share",
];

const NAMES_ZH: &[&str] = &[
    "暖身",
    "引起動機",
    "課前",
    "預習",
    "閱讀理解",
    "閱讀",
    "字彙",
    "單字",
    "詞彙",
    "文法",
    "句型",
    "聽力",
    "口說",
    "寫作",
    "翻譯",
    "小組討論",
    "討論",
    "分組",
    "反思",
    "省思",
    "自我評量",
    "自評",
    "延伸",
    "挑戰",
    "回家作業",
    "作業",
    "課後",
    "出場券",
    "離場券",
    "總結",
    "統整",
    "學習目標",
    "學習重點",
    "心智圖",
    "克漏字",
    "解答",
    "複習",
    "課堂活動",
];

/// Whether a paragraph starts with a section name: 「Warm-up」, 「Vocabulary: match …」,
/// 「字彙練習」, 「暖身（5 分鐘）」. A word list ("review (v.) 複習") and prose ("Reading is …")
/// do not.
pub(crate) fn named(text: &str) -> bool {
    let english = text.starts_with(|c: char| c.is_ascii_uppercase())
        && NAMES.iter().any(|name| {
            let Some(rest) = text
                .get(..name.len())
                .filter(|head| head.eq_ignore_ascii_case(name))
                .map(|_| &text[name.len()..])
            else {
                return false;
            };
            match rest.chars().next() {
                None => true,
                Some(c) if c.is_ascii_alphanumeric() => false,
                Some(':' | '：' | '-' | '–' | '—' | '|' | '｜' | '/' | '（') => true,
                Some(c) if c.is_whitespace() => {
                    !rest.trim_start().starts_with('(') && is_heading_like(text)
                }
                Some(_) => false,
            }
        });
    english
        || NAMES_ZH.iter().any(|name| {
            let Some(rest) = text.strip_prefix(name) else {
                return false;
            };
            match rest.chars().next() {
                None => true,
                Some(
                    ':' | '：' | '、' | '-' | '–' | '—' | '|' | '｜' | '/' | '(' | '（' | ' '
                    | '　',
                ) => true,
                Some(_) => text.chars().count() <= 12 && is_heading_like(text),
            }
        })
}

/// Whether a paragraph opens a task in its own words or numbers (「一、」 「Part A」 「(一)」
/// 「Task 1」 「Warm-up」), not by a heading style or a layout label. 「A.」 is decided with its
/// neighbours.
pub(crate) fn written_marker(text: &str) -> bool {
    let text = text.trim();
    text.chars().count() <= 200
        && (TASK_MARK.is_match(text) || SUBTASK_MARK.is_match(text) || named(text))
}
