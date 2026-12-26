//! Printed headings, option labels and answers.

use crate::worksheet::{FMT_CHOICE, KIND_EXAMPLE, KIND_FRAMES, KIND_GUIDING, KIND_WORD_LIST};

/// The printed heading of each scaffold kind; any other kind prints under [`SUPPORT_FALLBACK`].
pub const SUPPORT_HEADINGS: [(&str, &str); 12] = [
    (KIND_GUIDING, "Guiding questions"),
    (KIND_WORD_LIST, "Word bank"),
    (KIND_FRAMES, "Sentence frames"),
    (KIND_EXAMPLE, "Example"),
    ("改述或重述", "In other words"),
    ("思考放聲", "Think aloud"),
    ("提示與追問", "Hints"),
    ("透過上下文解釋詞義", "Words in context"),
    ("圖像組織", "Organizer"),
    ("部分完成的大綱或內容", "Outline"),
    ("調整文本", "Simplified text"),
    ("標示關鍵概念或字彙", "Key words"),
];
pub const SUPPORT_FALLBACK: &str = "Support";

pub fn support_heading(kind: &str) -> &'static str {
    SUPPORT_HEADINGS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(SUPPORT_FALLBACK, |(_, heading)| heading)
}

/// A support's text without a leading copy of the heading it is printed under. The model often
/// starts a word bank with 「Word bank:」, which under the heading 「Word bank」 reads twice
/// (「Word bank: Word Bank: reason, …」). The heading goes, in any case, when a colon follows it
/// or it stands alone on the first line; a heading word that begins a sentence stays
/// ("Example (a different question): …", "Outline the main idea …").
pub fn without_heading<'a>(content: &'a str, heading: &str) -> &'a str {
    let content = content.trim();
    let starts_with_heading = content
        .get(..heading.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(heading));
    if !starts_with_heading {
        return content;
    }
    let after = content[heading.len()..].trim_start_matches([' ', '\t']);
    if let Some(rest) = after.strip_prefix([':', '：']) {
        rest.trim()
    } else if after.is_empty() || after.starts_with(['\n', '\r']) {
        after.trim()
    } else {
        content
    }
}

/// The label printed before the `index`-th choice of a question: 「(A)」「(B)」… (the sheet's
/// convention: DOCX, PDF, the editor and the preview all print it; options are stored without it).
pub fn option_label(index: usize) -> String {
    format!("({})", label_char(index))
}

/// The capital letter of the `index`-th choice, wrapping after Z.
fn label_char(index: usize) -> char {
    (b'A' + (index % 26) as u8) as char
}

/// A letter label at the start of a choice the model (or a teacher) wrote: 「(A) …」「（A）…」,
/// 「A. …」「A) …」「A: …」 (a space after these) or 「A．…」「A、…」「A：…」. The web uses the same
/// pattern (`OPTION_LABEL` in web/src/lib/worksheet/formats.ts).
static OPTION_LABEL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"^[ \t]*(?:[(（][ \t]*([A-Za-z])[ \t]*[)）][ \t]*|([A-Za-z])(?:[.):][ \t]+|[．、：][ \t]*))([^ \t][\s\S]*)$",
    )
    .expect("valid regex")
});

/// The letter and the text of a choice that starts with a letter label, if it does.
fn split_option_label(text: &str) -> Option<(char, &str)> {
    let c = OPTION_LABEL.captures(text)?;
    let letter = c.get(1).or(c.get(2))?.as_str().chars().next()?;
    Some((letter.to_ascii_uppercase(), c.get(3)?.as_str()))
}

/// The `index`-th choice without a letter label of its own (「A. Paris」 as the first choice is
/// 「Paris」), so that it is not lettered twice. Only the label of its own position goes: 「B. 1066」
/// as the first choice, or 「A.D. 1066」 (no space after the dot), stays as it is.
pub fn without_option_label(text: &str, index: usize) -> &str {
    let own = label_char(index);
    match split_option_label(text) {
        Some((letter, rest)) if letter == own => rest,
        _ => text,
    }
}

/// The `index`-th choice as printed: 「(A) Paris」.
pub fn printed_option(text: &str, index: usize) -> String {
    format!(
        "{} {}",
        option_label(index),
        without_option_label(text, index)
    )
}

/// Which choice an answer is. Answers are stored as the choice's text (checks.rs); one written
/// with a label of its own, in another case, or without the full stop its choice prints with
/// (`with_full_stops`), is still recognised.
pub fn choice_of(answer: &str, options: &[String]) -> Option<usize> {
    let plain = |text: &str| text.trim().trim_end_matches('.').to_lowercase();
    let bare = plain(split_option_label(answer).map_or(answer, |(_, rest)| rest));
    options.iter().enumerate().position(|(i, o)| {
        let o = without_option_label(o, i).trim();
        !o.is_empty() && plain(o) == bare
    })
}

/// The answer of a 選擇題 as the teacher version prints it: with the label of the choice it is
/// (「(B) London」), so the key matches the letters on the sheet. Any other answer, and the
/// answer of every other format, prints as it is.
pub fn printed_answer(format: Option<&str>, answer: &str, options: &[String]) -> String {
    match choice_of(answer, options).filter(|_| format == Some(FMT_CHOICE)) {
        Some(i) => format!(
            "{} {}",
            option_label(i),
            without_option_label(&options[i], i).trim()
        ),
        None => answer.to_string(),
    }
}

pub(crate) fn letter(index: usize) -> String {
    let c = label_char(index);
    if index < 26 {
        c.to_string()
    } else {
        format!("{c}{}", index / 26 + 1)
    }
}
