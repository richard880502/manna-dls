//! The rule of a 句型學習單 as full sentences (#690): what the model writes is held to them, and a
//! use given as a phrase (an older sheet's, or the teacher's own words) is made one.

use crate::text::{collapse_ws, contains_cjk, tokenize};

const WE_USE: &str = "We use this pattern";

/// How a sentence about a pattern begins when it is not a bare phrase (「say how …」).
const SENTENCE_STARTS: [&str; 18] = [
    "we", "you", "i", "it", "this", "that", "these", "they", "the", "a", "an", "people", "there",
    "in", "at", "with", "by", "how",
];

/// Verbs that end in 「ing」 themselves (「bring in a new idea」).
const NOT_GERUNDS: [&str; 3] = ["bring", "sing", "ring"];

/// Shared content words, of the longer field's, that make two fields say the same.
const COPY_PERCENT: usize = 60;

fn first_letter(text: &str) -> Option<(usize, char)> {
    text.char_indices().find(|(_, c)| c.is_alphanumeric())
}

fn ends_closed(text: &str) -> bool {
    text.trim_end_matches(['"', '”', '\'', '’', ')'])
        .ends_with(['.', '!', '?'])
}

fn is_sentence(text: &str) -> bool {
    first_letter(text).is_some_and(|(_, c)| !c.is_lowercase()) && ends_closed(text)
}

/// `text` with a capital at its start and a full stop at its end.
pub fn as_sentence(text: &str) -> String {
    let mut t = text.trim().to_string();
    if let Some((at, c)) = first_letter(&t).filter(|(_, c)| c.is_lowercase()) {
        t.replace_range(at..at + c.len_utf8(), &c.to_uppercase().to_string());
    }
    // 「not only … but also …」 ends as it is written.
    if !t.is_empty() && !ends_closed(&t) && !t.ends_with('…') {
        t = format!("{}.", t.trim_end_matches([',', ';', ':', ' ']));
    }
    t
}

/// Whether `words` already say what the pattern is used for (「use it to」, 「is used when」).
fn says_use(words: &[&str]) -> bool {
    words.windows(2).any(|w| {
        matches!(w[0], "use" | "uses") && matches!(w[1], "it" | "this" | "them" | "these")
            || matches!(w[0], "is" | "are") && w[1] == "used"
    })
}

/// When the pattern is used, as a sentence: 「say why」 and 「to say why」 become 「We use this
/// pattern to say why.」, 「if …」 becomes 「We use this pattern when ….」. Chinese stays as typed.
pub fn use_sentence(text: &str) -> String {
    let t = collapse_ws(text);
    if t.is_empty() || contains_cjk(&t) {
        return t;
    }
    let lower = t.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    let (first, rest) = t.split_once(' ').unwrap_or((&t, ""));
    let sentence = match words[0] {
        _ if says_use(&words) => t,
        start @ ("to" | "for" | "when") => format!("{WE_USE} {start} {rest}"),
        "if" => format!("{WE_USE} when {rest}"),
        "used" => format!("This pattern is used {rest}"),
        start if start.ends_with("ing") && !NOT_GERUNDS.contains(&start) => {
            format!("{WE_USE} for {start} {rest}")
        }
        start if SENTENCE_STARTS.contains(&start) => t,
        start => {
            // 「Say what …」 reads on after 「to」; names in capitals stay.
            let start = if first.chars().skip(1).all(char::is_lowercase) {
                start
            } else {
                first
            };
            format!("{WE_USE} to {start} {rest}")
        }
    };
    as_sentence(&sentence)
}

/// Whether two fields say the same: most of their content words are shared.
fn near_copies(a: &str, b: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let mut words = tokenize(text);
        words.retain(|w| w != "pattern");
        words
    };
    let (a, b) = (words(a), words(b));
    let shared = a.iter().filter(|w| b.contains(w)).count();
    shared >= 2 && shared * 100 >= a.len().max(b.len()) * COPY_PERCENT
}

/// What to ask the model to write again.
pub fn rule_problems(form: &str, meaning: &str, function: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, text) in [("form", form), ("meaning", meaning), ("function", function)] {
        if !is_sentence(text) {
            problems.push(format!("{name} 要是完整的英文句子：開頭大寫，句尾有句號。"));
        }
    }
    if !function.starts_with("We use") {
        problems.push(
            "function 要用「We use this pattern to …」或「We use this pattern when …」開頭。"
                .to_string(),
        );
    }
    if near_copies(meaning, function) {
        problems.push(
            "meaning 和 function 說了同一件事：meaning 說句子的意思，function 說什麼時候用。"
                .to_string(),
        );
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_becomes_a_sentence_and_a_sentence_stays() {
        for (given, printed) in [
            (
                "say how two things differ",
                "We use this pattern to say how two things differ.",
            ),
            (
                "To say what happens.",
                "We use this pattern to say what happens.",
            ),
            (
                "Say what happens",
                "We use this pattern to say what happens.",
            ),
            ("when we are sure", "We use this pattern when we are sure."),
            ("If we are sure.", "We use this pattern when we are sure."),
            (
                "for comparing two prices",
                "We use this pattern for comparing two prices.",
            ),
            (
                "Comparing two prices",
                "We use this pattern for comparing two prices.",
            ),
            (
                "bring in a new idea",
                "We use this pattern to bring in a new idea.",
            ),
            (
                "used to compare prices",
                "This pattern is used to compare prices.",
            ),
            ("it shows a result", "It shows a result."),
            (
                "When we compare prices, we use this pattern.",
                "When we compare prices, we use this pattern.",
            ),
            (
                "We use this pattern to say why.",
                "We use this pattern to say why.",
            ),
            ("比較兩件事", "比較兩件事"),
            ("", ""),
        ] {
            assert_eq!(use_sentence(given), printed, "{given}");
        }
        assert_eq!(as_sentence("so + adj. + that"), "So + adj. + that.");
        assert_eq!(as_sentence("\"so\" comes first"), "\"So\" comes first.");
        assert_eq!(
            as_sentence("not only … but also …"),
            "Not only … but also …"
        );
    }

    #[test]
    fn the_rule_is_asked_for_again_until_it_is_full_sentences() {
        let form = "Use \"so\" before an adjective, then \"that\" and a full sentence.";
        let meaning = "One thing is so strong that another thing happens.";
        let function =
            "We use this pattern to explain what happens because something is very strong.";
        assert!(rule_problems(form, meaning, function).is_empty());
        let bare = rule_problems("so + adj. + that", meaning, "say what happens");
        assert_eq!(bare.len(), 3, "{bare:?}");
        let copied = rule_problems(
            form,
            "It tells us that two groups are equal in some way.",
            "We use this pattern to say that two groups are equal in some way.",
        );
        assert_eq!(copied.len(), 1, "{copied:?}");
        assert!(copied[0].starts_with("meaning 和 function"));
    }
}
