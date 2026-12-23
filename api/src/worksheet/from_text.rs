//! The questions written in one block of plain text. A worksheet converted from a teacher's
//! draft has each task as text only, and 「差異化學習單」 needs questions to work on. No model
//! is called, and the reading is conservative: what is not clearly a question stays in the
//! instructions, and no word the teacher wrote is lost (only question numbers, choice letters
//! and empty answer space go, because the sheet prints its own).

use std::sync::LazyLock;

use regex::Regex;

use super::{FMT_BLANK, FMT_CHOICE, FMT_SHORT, FMT_TRUE_FALSE, MAX_ITEMS};

mod parts;
mod steps;

pub use parts::split;

/// One task without question numbers is one question only when it is this short.
const ONE_QUESTION_CHARS: usize = 300;
/// A numbered paragraph this long that asks nothing is a passage's, not a question.
const PASSAGE_CHARS: usize = 200;
/// A task without question numbers that runs over more lines is not one question.
const ONE_QUESTION_LINES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub prompt: String,
    pub options: Vec<String>,
    /// One of the fixed 作答方式 labels.
    pub format: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FromText {
    pub instructions: String,
    pub questions: Vec<Question>,
}

/// Circled and dingbat numbers: first, last, style, the number of the first. Parenthesized ⑴
/// and full-stop ⒈ numbers are left out, like 「(1)」 and 「1.」: they number questions.
const CIRCLED: [(char, char, u8, u8); 9] = [
    ('①', '⑳', 0, 1),
    ('㉑', '㉟', 0, 21),
    ('㊱', '㊿', 0, 36),
    ('❶', '❿', 1, 1),
    ('⓫', '⓴', 1, 11),
    ('⓵', '⓾', 2, 1),
    ('➀', '➉', 3, 1),
    ('➊', '➓', 4, 1),
    ('㊀', '㊉', 5, 1),
];

/// A circled number as (style, number).
fn circled(c: char) -> Option<(u8, u8)> {
    CIRCLED
        .iter()
        .find(|(first, last, ..)| (*first..=*last).contains(&c))
        .map(|&(first, _, style, n)| (style, n + (c as u32 - first as u32) as u8))
}

/// The circled number a paragraph starts with, unless another of the same style follows in it:
/// 「① apple ② pear」 is a line of options.
pub(crate) fn leading_circled(text: &str) -> Option<(u8, u8)> {
    let mut chars = text.trim_start().chars();
    let (style, n) = circled(chars.next()?)?;
    chars
        .all(|c| circled(c).is_none_or(|(other, _)| other != style))
        .then_some((style, n))
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("valid regex")
}

/// The room before a question number on an exam paper: 「(   ) 1.」, 「____ 1.」.
static ANSWER_ROOM: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(?:[(（][\s　]*[)）]|_{2,}|＿{2,})[\s　]*"));
/// 「Q1.」, 「1.」 「1、」 「1)」, 「(1)」.
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:[QqＱ][\s　]*([0-9０-９]{1,3})[\s　]*[.．:：、)）]|([0-9０-９]{1,3})[\s　]*([.．、)）])|[(（][\s　]*([0-9０-９]{1,3})[\s　]*[)）])",
    )
});
static CHOICE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"[(（][\s　]*([A-Ha-h])[\s　]*[)）]|([A-Ha-h])([.．)）])"));
static UNDERSCORES: LazyLock<Regex> = LazyLock::new(|| regex(r"_{2,}|＿{2,}"));
static BLANK: LazyLock<Regex> = LazyLock::new(|| regex(r"__|＿＿|[(（][\s　]*[)）]"));
/// Underscores after a question mark at the end: room to answer.
static ROOM_AFTER_QUESTION: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"([?？]["'”’」』)）]?)(?:[\s　]*(?:_{2,}|＿{2,}))+[\s　]*$"#));
static ROOM_AT_END: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?:[\s　]*(?:_{2,}|＿{2,}))+[\s　]*$"));
/// Blanks that are fields to fill in or places to answer, not part of a sentence.
static NOT_A_BLANK: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)(?:(?:\b(?:name|class|date|number|no\.|seat|group|answer|ans)|姓名|班級|座號|日期|組別|答案|答)[\s　]*[:：]|[?？])[\s　]*(?:_{2,}|＿{2,}|[(（][\s　]*[)）])",
    )
});
static TRUE_FALSE: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)\btrue[\s　]*(?:or|/|／)[\s　]*false\b|\bT[\s　]*(?:/|／|\bor\b)[\s　]*F\b|是非題")
});
/// What may stand before the task word of a one-line task: 「C.」, 「三、」, 「Task 2:」.
static TASK_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:[A-H][.．、]|[(（]?[一二三四五六七八九十]{1,3}[)）、.．]|(?i:task|activity|step|part)[\s　]*[0-9A-Za-z]{1,2}[\s　]*[:：.])[\s　]*",
    )
});
static TASK_EN: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)^(?:please\s+)?(?:write|explain|describe|compare|list|discuss|summari[sz]e|retell|draw)\b",
    )
});
static TASK_ZH: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:請(?:寫|說|描述|比較|討論|解釋|列|畫|想|回答)|寫(?:出|下|一|兩|二|三|四|五|幾)|說明|描述|比較|討論|解釋|列出|畫出)",
    )
});
/// Who says a line of a dialogue: 「A:」, 「Tom:」, 「Mrs. Lin:」, 「甲：」.
static SPEAKER: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"^(?:(?:(?:Mr|Mrs|Ms|Miss|Dr)\.?\s*)?[A-Z][A-Za-z]{0,11}|\p{Han}{1,4})[\s　]*[:：]")
});
static OBJECTIVES: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)^.{0,20}?(?:objectives?\b|learning\s+(?:goals?|targets?)|success\s+criteria|學習目標|學習重點|內容目標|語言目標)",
    )
});
static WORD_LIST: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?i)^.{0,20}?(?:word\s*(?:bank|list)|vocabulary|key\s*words|字彙|單字|詞彙)")
});
static OBJECTIVE_LINE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)^(?:i\s+can\b|i\s+will\b|students?\s+(?:will|can)\b|能)"));

fn is_table_row(line: &str) -> bool {
    line.contains(['|', '｜'])
}

/// A number written in ASCII or full-width digits.
fn digits(text: &str) -> Option<u32> {
    text.chars().try_fold(0u32, |n, c| {
        let d = match c {
            '０'..='９' => c as u32 - '０' as u32,
            _ => c.to_digit(10)?,
        };
        Some(n * 10 + d)
    })
}

/// The question number a line starts with.
#[derive(Debug, Clone, Copy)]
struct Number<'a> {
    style: u8,
    n: u32,
    rest: &'a str,
}

fn numbered(line: &str) -> Option<Number<'_>> {
    let line = line.trim();
    let line = ANSWER_ROOM.find(line).map_or(line, |m| &line[m.end()..]);
    let first = line.chars().next()?;
    let after_first = line[first.len_utf8()..].trim_start();
    if let Some((style, n)) = leading_circled(line) {
        return Some(Number {
            style: 10 + style,
            n: n.into(),
            rest: after_first,
        });
    }
    // ⑴ … ⒇ and ⒈ … ⒛.
    for (from, to, style) in [('⑴', '⒇', 30), ('⒈', '⒛', 31)] {
        if (from..=to).contains(&first) {
            return Some(Number {
                style,
                n: first as u32 - from as u32 + 1,
                rest: after_first,
            });
        }
    }
    let c = NUMBER.captures(line)?;
    let end = c.get(0)?.end();
    let (style, number) = if let Some(n) = c.get(1) {
        (0, n)
    } else if let Some(n) = c.get(2) {
        let style = match &c[3] {
            "." | "．" => 1,
            "、" => 2,
            _ => 3,
        };
        // 「3.5 million」 is a decimal, not question 3.
        if style == 1 && line[end..].starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        (style, n)
    } else {
        (4, c.get(4)?)
    };
    Some(Number {
        style,
        n: digits(number.as_str())?,
        rest: line[end..].trim_start(),
    })
}

/// A line that is only room to write on: underscores, perhaps numbered.
fn is_room(line: &str) -> bool {
    if !UNDERSCORES.is_match(line) {
        return false;
    }
    let mut rest = UNDERSCORES.replace_all(line, " ").trim().to_string();
    if let Some(number) = numbered(&rest) {
        rest = number.rest.to_string();
    }
    rest.is_empty()
}

/// Whether a text is a clear written or spoken task: 「Write three sentences.」「請說明原因。」.
fn is_task(text: &str) -> bool {
    let text = text.trim();
    let text = TASK_NUMBER.find(text).map_or(text, |m| &text[m.end()..]);
    let text = numbered(text).map_or(text, |n| n.rest);
    // A heading such as 「Write」 or 「討論題」 is not one.
    (TASK_EN.is_match(text) && text.split_whitespace().count() >= 3)
        || (TASK_ZH.is_match(text) && text.chars().count() >= 5)
}

/// Whether a sentence in `text` has a blank to fill in.
fn has_blank(text: &str) -> bool {
    text.lines().any(|line| {
        let line = NOT_A_BLANK.replace_all(line.trim(), " ");
        BLANK.is_match(&line)
            && BLANK
                .replace_all(&line, "")
                .chars()
                .any(char::is_alphanumeric)
    })
}

fn asks(text: &str) -> bool {
    text.contains(['?', '？']) || has_blank(text) || is_task(text)
}

/// A choice letter found in a line: where its marker starts and ends.
struct Letter {
    start: usize,
    end: usize,
    style: u8,
    letter: char,
}

fn letters(line: &str) -> Vec<Letter> {
    CHOICE
        .captures_iter(line)
        .filter_map(|c| {
            let whole = c.get(0)?;
            let (style, letter) = if let Some(l) = c.get(1) {
                (0, l.as_str())
            } else {
                // 「U.S.A.」 and 「A.M.」 are words, not choices.
                let before = line[..whole.start()].chars().next_back();
                let after = line[whole.end()..].chars().next();
                if before.is_some_and(|c| !c.is_whitespace())
                    || after.is_some_and(|c| c.is_ascii_alphanumeric())
                {
                    return None;
                }
                let style = if matches!(&c[3], "." | "．") { 1 } else { 2 };
                (style, c.get(2)?.as_str())
            };
            let letter = letter.chars().next()?;
            Some(Letter {
                start: whole.start(),
                end: whole.end(),
                // Small letters are a list of their own.
                style: style + if letter.is_ascii_lowercase() { 3 } else { 0 },
                letter,
            })
        })
        .collect()
}

/// Whether a list of choices may begin after `before`: at the start of the line or after the
/// end of the question, so 「Match (A) and (B).」 is left alone.
fn may_start_choices(before: &str) -> bool {
    let trimmed = before.trim_end();
    trimmed.is_empty()
        || trimmed.ends_with([
            '?', '？', '.', '。', ':', '：', '!', '！', '_', '＿', ')', '）',
        ])
        || before[trimmed.len()..].chars().count() >= 2
}

/// The lines of one question as (its wording, its choices). Choices run from A (or a) in order,
/// at least two; anything else leaves every line in the wording.
fn choices(lines: &[&str]) -> (Vec<String>, Vec<String>) {
    let none = || (lines.iter().map(|l| l.to_string()).collect(), Vec::new());
    let first = lines.iter().enumerate().find_map(|(i, line)| {
        letters(line)
            .into_iter()
            .find(|l| matches!(l.letter, 'A' | 'a') && may_start_choices(&line[..l.start]))
            .map(|l| (i, l.start, l.style, l.letter))
    });
    let Some((from, at, style, mut expected)) = first else {
        return none();
    };
    let mut wording: Vec<String> = lines[..from].iter().map(|l| l.to_string()).collect();
    wording.push(lines[from][..at].trim().to_string());
    let mut options: Vec<String> = Vec::new();
    let mut ended = false;
    for (i, line) in lines.iter().enumerate().skip(from) {
        let begin = if i == from { at } else { 0 };
        let found: Vec<Letter> = letters(line)
            .into_iter()
            .filter(|l| l.style == style && l.start >= begin)
            .collect();
        match found.first().filter(|l| l.start == begin) {
            Some(l) if !ended && l.letter == expected => {}
            // A letter out of order: these are not the choices they look like.
            Some(_) if !ended => return none(),
            _ => {
                // A line without a letter goes on with the choice before it when the next
                // letter is still to come, or when it starts in the middle of a sentence.
                let goes_on = !ended
                    && (line.starts_with(char::is_lowercase)
                        || lines[i..].iter().any(|l| {
                            letters(l)
                                .iter()
                                .any(|l| l.style == style && l.letter == expected)
                        }));
                let Some(last) = options.last_mut().filter(|_| goes_on) else {
                    ended = true;
                    wording.push(line.to_string());
                    continue;
                };
                let end = found
                    .iter()
                    .find(|l| l.letter == expected)
                    .map_or(line.len(), |l| l.start);
                last.push(' ');
                last.push_str(line[..end].trim());
            }
        }
        let mut open: Option<usize> = None;
        for l in found {
            if l.letter != expected {
                continue;
            }
            if let Some(start) = open {
                options.push(line[start..l.start].trim().to_string());
            }
            open = Some(l.end);
            expected = char::from(expected as u8 + 1);
        }
        if let Some(start) = open {
            options.push(line[start..].trim().to_string());
        }
    }
    let options: Vec<String> = options.iter().map(|o| o.trim().to_string()).collect();
    if options.len() < 2 || options.iter().any(String::is_empty) {
        return none();
    }
    (wording, options)
}

/// One question from its lines; `true_false`: the task says its questions are 是非題.
fn question(lines: &[&str], true_false: bool) -> Question {
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !is_room(l))
        .collect();
    let true_false = true_false || lines.iter().any(|l| TRUE_FALSE.is_match(l));
    let (wording, mut options) = choices(&lines);
    let wording: Vec<String> = wording
        .iter()
        .map(|line| {
            let line = ROOM_AFTER_QUESTION.replace(line.trim(), "$1");
            let done = line.trim_end_matches(|c: char| c == '_' || c == '＿' || c.is_whitespace());
            // After a finished task or statement to judge, underscores are room to answer.
            if (true_false && options.is_empty()) || (done.ends_with(['.', '。']) && is_task(done))
            {
                ROOM_AT_END.replace(&line, "").into_owned()
            } else {
                line.into_owned()
            }
        })
        .filter(|l| !l.is_empty())
        .collect();
    // One line: a line break inside a question is lost in the Word file.
    let prompt = wording.join(" ");
    let format = if !options.is_empty() {
        FMT_CHOICE
    } else if true_false {
        options = vec!["True".to_string(), "False".to_string()];
        FMT_TRUE_FALSE
    } else if has_blank(&prompt) {
        FMT_BLANK
    } else {
        FMT_SHORT
    };
    Question {
        prompt,
        options,
        format,
    }
}

/// The lines that start the numbered questions, each with its number: of one style, counting
/// up by one. The first style written wins unless it numbers only one line and another more.
fn question_starts<'a>(lines: &[&'a str]) -> Vec<(usize, Number<'a>)> {
    let found: Vec<(usize, Number<'a>)> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !is_room(line))
        .filter_map(|(i, line)| {
            numbered(line)
                .filter(|n| !n.rest.is_empty())
                .map(|n| (i, n))
        })
        .collect();
    let mut styles: Vec<u8> = Vec::new();
    for (_, number) in &found {
        if !styles.contains(&number.style) {
            styles.push(number.style);
        }
    }
    let mut runs = styles.into_iter().filter_map(|style| {
        let mut run: Vec<(usize, Number<'a>)> = Vec::new();
        for &(i, number) in found.iter().filter(|(_, n)| n.style == style) {
            if run.last().is_none_or(|(_, last)| number.n == last.n + 1) {
                run.push((i, number));
            }
        }
        // One circled number is a title or a bullet.
        (run.len() >= 2 || style < 10).then_some(run)
    });
    let Some(first) = runs.next() else {
        return Vec::new();
    };
    if first.len() >= 2 {
        return first;
    }
    runs.find(|run| run.len() >= 2).unwrap_or(first)
}

/// The numbered questions of a task; `None` when it has none that can safely be taken out.
fn numbered_questions(lines: &[&str]) -> Option<FromText> {
    let starts = question_starts(lines);
    let &(first, _) = starts.first()?;
    // A table's rows cannot be joined into a question's one line.
    if lines[first..].iter().any(|l| is_table_row(l)) || starts.len() > MAX_ITEMS {
        return None;
    }
    let instructions = lines[..first].join("\n").trim().to_string();
    let true_false = TRUE_FALSE.is_match(&instructions);
    let questions: Vec<Question> = starts
        .iter()
        .enumerate()
        .map(|(k, &(i, number))| {
            let end = starts.get(k + 1).map_or(lines.len(), |(next, _)| *next);
            let mut own = vec![number.rest];
            own.extend_from_slice(&lines[i + 1..end]);
            question(&own, true_false)
        })
        .collect();
    let firsts: Vec<&str> = starts.iter().map(|(_, n)| n.rest).collect();
    if !true_false && questions.iter().all(|q| q.format != FMT_CHOICE) && steps::are_steps(&firsts)
    {
        return None;
    }
    let plain = |q: &Question| {
        q.format != FMT_CHOICE && !q.prompt.contains(['?', '？']) && !has_blank(&q.prompt)
    };
    let asked = |q: &Question| !plain(q) || q.format == FMT_TRUE_FALSE || is_task(&q.prompt);
    // A single number with nothing asked is a section's own number.
    if questions.len() == 1 && !asked(&questions[0]) {
        return None;
    }
    let heading = lines.first().map_or("", |l| l.trim());
    let word_list = first > 0 && WORD_LIST.is_match(heading) && !questions.iter().any(asked);
    let objectives = questions.iter().all(|q| OBJECTIVE_LINE.is_match(&q.prompt));
    let passage = questions
        .iter()
        .all(|q| plain(q) && q.prompt.chars().count() > PASSAGE_CHARS);
    (!word_list && !objectives && !passage).then_some(FromText {
        instructions,
        questions,
    })
}

/// A task without numbered questions as one question, when it is short and asks something.
fn one_question(lines: &[&str]) -> Option<FromText> {
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    // The first line is the task's heading unless it asks by itself.
    let skip = usize::from(lines.len() > 1 && !asks(lines[0]));
    let body = &lines[skip..];
    let text = body.join("\n");
    let written = body.iter().filter(|l| !is_room(l)).count();
    let spoken = lines.iter().filter(|l| SPEAKER.is_match(l)).count();
    if text.chars().count() > ONE_QUESTION_CHARS
        || written > ONE_QUESTION_LINES
        || spoken > 1
        || body.iter().any(|l| is_table_row(l))
        || !asks(&text)
        || WORD_LIST.is_match(lines.first()?) && !is_task(&text)
    {
        return None;
    }
    let true_false = TRUE_FALSE.is_match(lines.first()?);
    let question = question(body, true_false);
    (!question.prompt.is_empty()).then(|| FromText {
        instructions: lines[..skip].join("\n"),
        questions: vec![question],
    })
}

/// The instructions and questions in `text`, one task of a worksheet. Without a clear question
/// the whole text stays as the instructions.
pub fn from_text(text: &str) -> FromText {
    let lines: Vec<&str> = text.lines().collect();
    let objectives = lines
        .iter()
        .find(|l| !l.trim().is_empty())
        .is_some_and(|l| OBJECTIVES.is_match(l.trim()));
    let found = if objectives {
        None
    } else if question_starts(&lines).is_empty() {
        one_question(&lines)
    } else {
        numbered_questions(&lines)
    };
    found.unwrap_or_else(|| FromText {
        instructions: text.to_string(),
        questions: Vec::new(),
    })
}

#[cfg(test)]
mod tests;
