//! Checks of one question: choices, blanks, true/false, tables and organizers.

use std::borrow::Cow;
use std::collections::HashSet;

use super::{greeting_frame, has_blank_marker, sentence_frame_only, Tally, BLANK, BLANK_MARKER};
use crate::memory::OptionHabits;
use crate::text::clip_chars;
use crate::text::norm;
use crate::worksheet::organizer::{self, Organizer, RawOrganizer};
use crate::worksheet::schemas::RawItem;
use crate::worksheet::table::{self, RawTable};
use crate::worksheet::{FMT_BLANK, FMT_CHOICE, FMT_MATCHING, FMT_SHORT, FMT_TRUE_FALSE};

static OPTION_LETTER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"^\s*(?:\(([A-Ha-h])\)|([A-Ha-h])[.)．、:])\s*(.*)$").expect("valid regex")
});

/// Puts a choice item in the form the checks expect, before checking it. The model often writes
/// options as 「A. …」 and the answer as "B" (real-model run: an exit ticket failed this way):
/// letters are stripped when every option carries them in order, and an answer that is a letter,
/// or an option with its letter, or an option in another case, becomes that option exactly.
pub(crate) fn normalize_choice(options: &mut [String], answer: &mut String) {
    let lettered: Vec<Option<(char, String)>> = options
        .iter()
        .map(|o| {
            OPTION_LETTER.captures(o).map(|c| {
                let l = c
                    .get(1)
                    .or(c.get(2))
                    .map_or('?', |m| m.as_str().chars().next().unwrap_or('?'));
                (l.to_ascii_uppercase(), c[3].trim().to_string())
            })
        })
        .collect();
    let in_order = !options.is_empty()
        && lettered.iter().enumerate().all(|(i, l)| {
            l.as_ref()
                .is_some_and(|(c, rest)| *c == (b'A' + i as u8) as char && !rest.is_empty())
        });
    if in_order {
        for (o, l) in options.iter_mut().zip(lettered) {
            if let Some((_, rest)) = l {
                *o = rest;
            }
        }
    }
    let a = answer.trim();
    if options.iter().any(|o| o.trim() == a) {
        return;
    }
    let bare = a.trim_matches(|c: char| c == '(' || c == ')' || c == '.' || c == ' ');
    if bare.len() == 1 {
        if let Some(c) = bare.chars().next().filter(char::is_ascii_alphabetic) {
            let idx = (c.to_ascii_uppercase() as u8).wrapping_sub(b'A') as usize;
            if let Some(o) = options.get(idx) {
                *answer = o.clone();
                return;
            }
        }
    }
    let text = OPTION_LETTER
        .captures(a)
        .map_or(a.to_string(), |c| c[3].trim().to_string());
    let key = |s: &str| norm(s).to_lowercase().trim_end_matches('.').to_string();
    if let Some(o) = options.iter().find(|o| key(o) == key(&text)) {
        *answer = o.clone();
    }
}

/// A number the model puts before an answer's parts: 「(1) 」「1. 」「2) 」.
static ANSWER_NUMBER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"^(?:\(\d+\)|\d+[.)])\s*").expect("valid regex")
});

/// The phrases of a reference answer that could be blanked out: the parts between commas,
/// semicolons, slashes or line breaks, without numbering, quotes or end punctuation, three
/// characters or more, longest first (so "vivid image of the scene" goes before "vivid").
fn answer_phrases(answer: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in answer.split([',', ';', '/', '|', '\n', '，', '；', '、']) {
        let part = ANSWER_NUMBER.replace(part.trim(), "");
        let mut phrase = part
            .trim_matches(|c: char| c.is_whitespace() || "\"'“”‘’.!?。:：()（）".contains(c))
            .to_string();
        for lead in ["and ", "or "] {
            if phrase.to_lowercase().starts_with(lead) {
                phrase = phrase[lead.len()..].trim_start().to_string();
            }
        }
        if phrase.chars().count() >= 3 && !out.iter().any(|o| o.eq_ignore_ascii_case(&phrase)) {
            out.push(phrase);
        }
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.chars().count()));
    out
}

/// What the code does with a 填空題 that still has no blank after the repair call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MissingBlank {
    /// The prompt with every phrase of the reference answer it contains (any case, whole words)
    /// replaced by 「______」.
    Blanked(String),
    /// No phrase of the answer is in the prompt (or blanking would leave nothing to read): the
    /// item becomes a 簡答題, which at least prints answer lines.
    ShortAnswer,
}

/// The deterministic fallback for a 填空題 without a blank (see [`MissingBlank`]).
pub(crate) fn missing_blank(prompt: &str, answer: &str) -> MissingBlank {
    let mut text = prompt.to_string();
    let mut blanked = false;
    for phrase in answer_phrases(answer) {
        let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let body = phrase
            .split_whitespace()
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join(r"\s+");
        let pattern = format!(
            "(?i){}{body}{}",
            if word(phrase.chars().next()) {
                r"\b"
            } else {
                ""
            },
            if word(phrase.chars().last()) {
                r"\b"
            } else {
                ""
            },
        );
        let Ok(re) = regex::Regex::new(&pattern) else {
            continue;
        };
        if re.is_match(&text) {
            text = re.replace_all(&text, BLANK).into_owned();
            blanked = true;
        }
    }
    let left = BLANK_MARKER
        .replace_all(&text, "")
        .chars()
        .filter(|c| c.is_alphabetic())
        .count();
    if blanked && left >= 3 {
        MissingBlank::Blanked(text)
    } else {
        MissingBlank::ShortAnswer
    }
}

/// A 填空題 must show a blank to write in. One without fails `items_wellformed` (the repair call
/// is told why) and is fixed in code: the reference answer's phrases are blanked out of the
/// prompt, or, with none to blank, the item becomes a 簡答題. `field` is the prompt's name in the
/// schema (prompt_en / prompt).
pub(super) fn blank_check(
    format: &mut String,
    prompt: &mut String,
    answer: &str,
    iname: &str,
    field: &str,
    t: &mut Tally,
) {
    if format != FMT_BLANK || has_blank_marker(prompt) {
        return;
    }
    let problem = format!(
        "{iname} 是填空題，但 {field} 裡沒有空格，學生沒有地方寫答案：要把答案原本的位置換成 ______，答案的字詞不可以留在 {field} 裡（不要把完整的句子抄進題目、再另外列出答案）。"
    );
    match missing_blank(prompt, answer) {
        MissingBlank::Blanked(text) => {
            t.fail(
                "items_wellformed",
                problem,
                "把題目裡參考答案的字詞換成 ______",
            );
            *prompt = text;
        }
        MissingBlank::ShortAnswer => {
            t.fail(
                "items_wellformed",
                problem,
                "題目裡沒有參考答案的字詞可以挖空，改成簡答題（印作答線）",
            );
            *format = FMT_SHORT.to_string();
        }
    }
}

/// A question that is only a sentence frame fails `items_wellformed`: the repair call is told to
/// write what the student does. The question is kept here; when it is still only a frame, the
/// block is assembled with the frame in its 「Sentence frames」 box, not numbered
/// ([`crate::worksheet::assemble::lift_frames`]). A greeting-led frame wrapped in a task
/// (「Write … using the frame: Hi! …」) counts as a frame too ([`greeting_frame`]).
pub(super) fn frame_check(prompt: &str, passage: &str, iname: &str, field: &str, t: &mut Tally) {
    if !sentence_frame_only(prompt, passage) && greeting_frame(prompt, passage).is_none() {
        return;
    }
    t.fail(
        "items_wellformed",
        format!(
            "{iname} 只有句型框架（「{}」），沒有題目：句型框架是語言鷹架，不是一題。{field} 要換成一題針對課文內容的題目，寫出要學生做什麼（完整的題目或指示，例如 \"Explain one feature of narrative writing in paragraph 3.\"）；{FRAME_PREFIX_NOTE}；也不要用 Hi!、Hello! 這類招呼語開頭。",
            clip_chars(prompt, 80)
        ),
        "句型框架移出題號，印在這一區的 Sentence frames 方框（不編號）",
    );
}

/// What the repair call of a question that is only a sentence frame is told about a lead such as
/// 「Complete the statement:」: a frame with a lead is still a frame (a copied objective with one
/// is refused by [`objective_check`]).
pub(super) const FRAME_PREFIX_NOTE: &str = "只在句型框架前面加上「Complete the statement:」「Complete the self-assessment statement:」這類開頭，它還是句型框架，不是題目";

// ---------------------------------------------------------------- 是非題: a statement to judge

/// A question for the student's view: 「Do you think …」「In your opinion …」「Do you agree …」.
static OPINION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)\b(?:do|would|did|does)\s+you\s+(?:think|believe|agree|feel)\b|\bin\s+your\s+(?:opinion|view)\b|\bwhat\s+do\s+you\s+think\b",
    )
    .expect("valid regex")
});

/// 「Do you think X?」「Do you agree that X?」「Is it true that X?」: X is the statement to judge.
static TF_STATEMENT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)^\s*(?:(?:do|would)\s+you\s+(?:think|believe|feel)\s+(?:that\s+)?|(?:do|would)\s+you\s+agree\s+that\s+|is\s+it\s+true\s+that\s+)([^?？]+?)\s*[?？]\s*$",
    )
    .expect("valid regex")
});

/// Whether a 是非題 is not a statement to judge: it asks a question (「Is the second sentence the
/// topic sentence?」) or the student's opinion (「Do you think this sentence serves as a topic
/// sentence?」), which True / False cannot answer.
pub(crate) fn true_false_question(prompt: &str) -> bool {
    prompt.contains(['?', '？']) || OPINION.is_match(prompt)
}

/// What the code makes of a 是非題 that asks a question, when the repair call wrote one again.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TrueFalseFix {
    /// 「Do you think X?」 → the statement 「X.」 (still a 是非題, the same answer).
    Statement(String),
    /// Anything else: a 簡答題 asking Yes or No with a reason ([`YES_NO_REASON`]).
    YesNo(String),
}

/// What a 是非題 that asked a question asks once it is a 簡答題.
pub const YES_NO_REASON: &str = "Answer Yes or No, and give one reason from the text.";

pub(crate) fn true_false_fix(prompt: &str) -> TrueFalseFix {
    if let Some(c) = TF_STATEMENT.captures(prompt.trim()) {
        let clause = c[1].trim();
        if clause.split_whitespace().count() >= 3 && !OPINION.is_match(clause) {
            let mut chars = clause.chars();
            let first: String = chars
                .next()
                .map(|f| f.to_uppercase().collect())
                .unwrap_or_default();
            return TrueFalseFix::Statement(format!(
                "{first}{}.",
                chars.as_str().trim_end_matches(['.', '。'])
            ));
        }
    }
    TrueFalseFix::YesNo(format!("{} {YES_NO_REASON}", prompt.trim()))
}

/// A 是非題 must be a statement students judge from the text (「The second sentence of Paragraph 1
/// is the topic sentence.」), not a question or a question for their opinion. One that is fails
/// `items_wellformed` (the repair call is told how to write it) and is fixed in code
/// ([`true_false_fix`]): the statement in 「Do you think X?」 is judged instead, otherwise the item
/// becomes a 簡答題 asking Yes or No with a reason (options go; True / False answers become Yes /
/// No). `field` is the prompt's name in the schema.
pub(super) fn true_false_check(
    format: &mut String,
    prompt: &mut String,
    options: &mut Vec<String>,
    answer: Option<&mut String>,
    (iname, field): (&str, &str),
    t: &mut Tally,
) {
    if format != FMT_TRUE_FALSE || !true_false_question(prompt) {
        return;
    }
    let problem = format!(
        "{iname} 是是非題，但 {field} 是問句或問學生的意見（「{}」），學生無法用 True／False 回答：是非題要寫成一句可以依課文判斷對錯的直述句（例如 \"The second sentence of Paragraph 1 is the topic sentence.\"）；要問學生的看法時改成簡答題，請學生回答 Yes 或 No 並說明理由。",
        clip_chars(prompt, 80)
    );
    match true_false_fix(prompt) {
        TrueFalseFix::Statement(s) => {
            t.fail("items_wellformed", problem, "把問句改成要判斷對錯的直述句");
            *prompt = s;
        }
        TrueFalseFix::YesNo(s) => {
            t.fail(
                "items_wellformed",
                problem,
                "改成簡答題：回答 Yes 或 No 並說明理由",
            );
            *prompt = s;
            *format = FMT_SHORT.to_string();
            options.clear();
            if let Some(answer) = answer {
                match answer.trim() {
                    "True" => *answer = "Yes.".to_string(),
                    "False" => *answer = "No.".to_string(),
                    _ => {}
                }
            }
        }
    }
}

/// How many options a choice item may have.
#[derive(Clone, Copy)]
pub(super) enum ChoiceRule<'a> {
    /// 4, or one of the teacher's habit counts as well.
    Exactly(&'a [usize]),
    AtLeast(usize),
}

/// What is wrong with a choice item; each caller words it for its own step.
pub(super) enum ChoiceFault {
    Options,
    Answer,
}

/// Distinct options in the allowed number, and (when there is an answer to check) an answer that
/// is one of them.
pub(super) fn choice_rule(
    options: &[String],
    answer: Option<&str>,
    rule: ChoiceRule,
) -> Result<(), ChoiceFault> {
    let distinct: HashSet<&str> = options.iter().map(|o| o.trim()).collect();
    let counted = match rule {
        ChoiceRule::Exactly(habits) => options.len() == 4 || habits.contains(&options.len()),
        ChoiceRule::AtLeast(n) => options.len() >= n,
    };
    if !counted || distinct.len() != options.len() {
        Err(ChoiceFault::Options)
    } else if answer.is_some_and(|a| !options.iter().any(|o| o.trim() == a.trim())) {
        Err(ChoiceFault::Answer)
    } else {
        Ok(())
    }
}

/// A matching item needs at least `min` options.
pub(super) fn matching_rule(options: &[String], min: usize) -> bool {
    options.len() >= min
}

/// The default rules: 選擇題 exactly 4 distinct options, 配對題 at least 3. A teacher's confirmed
/// option-count habit (only while the PI switch is on, [`crate::memory::option_habits`])
/// additionally allows that count; nothing else changes.
pub(super) fn item_wellformed(
    it: &RawItem,
    habits: &OptionHabits,
) -> Result<(), Cow<'static, str>> {
    match it.answer_format.as_str() {
        f if f == FMT_CHOICE => match choice_rule(
            &it.options,
            Some(&it.answer_en),
            ChoiceRule::Exactly(&habits.choice_options),
        ) {
            Ok(()) => Ok(()),
            Err(ChoiceFault::Options) => {
                let other: Vec<String> = habits
                    .choice_options
                    .iter()
                    .filter(|n| **n != 4)
                    .map(|n| format!("{n} 個"))
                    .collect();
                Err(if other.is_empty() {
                    Cow::Borrowed("選擇題要有 4 個不重複的選項")
                } else {
                    Cow::Owned(format!(
                        "選擇題要有 4 個或 {}（老師確認的習慣）不重複的選項",
                        other.join("、")
                    ))
                })
            }
            Err(ChoiceFault::Answer) => Err(Cow::Borrowed(
                "選擇題的 answer_en 必須與其中一個選項完全相同",
            )),
        },
        f if f == FMT_TRUE_FALSE => {
            if matches!(it.answer_en.trim(), "True" | "False") {
                Ok(())
            } else {
                Err(Cow::Borrowed("是非題的 answer_en 必須是 True 或 False"))
            }
        }
        f if f == FMT_MATCHING => {
            let min = habits.matching_pairs.map_or(3, |n| n.min(3));
            if matching_rule(&it.options, min) {
                Ok(())
            } else if min == 3 {
                Err(Cow::Borrowed("配對題的 options 至少要 3 個"))
            } else {
                Err(Cow::Owned(format!("配對題的 options 至少要 {min} 個")))
            }
        }
        _ => Ok(()),
    }
}

/// 表格整理: a question's table, cleaned ([`table::check`]). A question of another format loses
/// the table it carries. A placeholder heading is repaired from the question's own words without
/// a repair call; headings or row labels the code cannot supply fail `items_wellformed` (one
/// repair call, then the question keeps what it has and the teacher fills in the rest).
/// `asked`: the schema asked for a table (a revision's does not: the stored one stays).
pub(super) fn table_of(
    format: &str,
    raw: Option<&RawTable>,
    prompt: &str,
    iname: &str,
    (english, asked): (bool, bool),
    t: &mut Tally,
) -> Option<RawTable> {
    if format != crate::worksheet::FMT_TABLE {
        if let Some(p) = table::stray(raw, format, iname) {
            t.fixed("items_wellformed", p.text, p.repair);
        }
        return None;
    }
    if !asked {
        return None;
    }
    let checked = table::check(raw, prompt, english, iname);
    for p in checked.problems {
        if p.needs_model {
            t.fail("items_wellformed", p.text, p.repair);
        } else {
            t.fixed("items_wellformed", p.text, p.repair);
        }
    }
    checked.table
}

/// 圖像組織: a question's organizer, cleaned ([`organizer::from_raw`]); `None` for a question of
/// another format (an organizer it carries is dropped) and for an organizer question without
/// one, which prints an empty box as before. Nothing here costs a repair call except Chinese in
/// an organizer where students may only read English (`english`): the organizer is dropped.
/// `asked`: the schema asked for an organizer (a missing one is reported).
pub(super) fn organizer_of(
    format: &str,
    raw: Option<&RawOrganizer>,
    iname: &str,
    (english, asked): (bool, bool),
    t: &mut Tally,
) -> Option<Organizer> {
    if format != crate::worksheet::FMT_ORGANIZER {
        if raw.is_some_and(|r| !r.sections.is_empty()) {
            t.fixed(
                "organizer_wellformed",
                format!("{iname}（{format}）不是圖像組織，organizer 要填 null。"),
                "拿掉 organizer",
            );
        }
        return None;
    }
    let Some(raw) = raw.filter(|r| !r.sections.is_empty()) else {
        if asked {
            t.fixed(
                "organizer_wellformed",
                format!(
                    "{iname}（圖像組織）沒有 organizer；要選一種類型，寫出每一格的標題與參考答案。"
                ),
                "印成空白方框",
            );
        }
        return None;
    };
    let (org, fixes) = organizer::from_raw(raw);
    for (problem, repair) in fixes {
        t.fixed(
            "organizer_wellformed",
            format!("{iname}：{problem}"),
            repair,
        );
    }
    if english && !organizer::english(&org) {
        t.fail(
            "english_only",
            format!("{iname} 的圖像組織含有中文；學生看得到的欄位只能用英文。"),
            "拿掉圖像組織，印成空白方框",
        );
        return None;
    }
    Some(org)
}
