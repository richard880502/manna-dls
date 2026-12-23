//! The fixed words of a sentence pattern (句型學習單, #642): the English words that stand in every
//! sentence of it (「so … that」, 「not only … but also」), as opposed to the places a sentence
//! fills (S, V, adj., clause). A pattern named only by grammar terms (「past perfect」) has none.

use super::sheet_text::{same_word, tokens};

/// Words of a pattern that stand for something else or name a piece of grammar.
const TERMS: [&str; 66] = [
    "adj",
    "adv",
    "adjective",
    "adverb",
    "noun",
    "verb",
    "clause",
    "phrase",
    "pronoun",
    "preposition",
    "prep",
    "determiner",
    "conj",
    "conjunction",
    "aux",
    "auxiliary",
    "modal",
    "np",
    "vp",
    "sb",
    "sth",
    "sb's",
    "sth's",
    "someone",
    "somebody",
    "something",
    "somewhere",
    "one's",
    "oneself",
    "ving",
    "v-ing",
    "ved",
    "v-ed",
    "ven",
    "v-en",
    "pp",
    "p-p",
    "vpp",
    "to-v",
    "vr",
    "complement",
    "infinitive",
    "gerund",
    "participle",
    "possessive",
    "comparative",
    "superlative",
    "perfect",
    "continuous",
    "progressive",
    "tense",
    "passive",
    "conditional",
    "relative",
    "subjunctive",
    "inversion",
    "causative",
    "emphatic",
    "cleft",
    "plural",
    "singular",
    "countable",
    "uncountable",
    "wh-word",
    "reported",
    "indirect",
];

/// Grammar words that are everyday words too: fixed in 「by the time」 and 「as a result of」, a
/// term in 「past perfect」 and 「base form」.
const SOMETIMES_TERMS: [&str; 33] = [
    "article",
    "person",
    "thing",
    "place",
    "time",
    "name",
    "number",
    "base",
    "form",
    "subject",
    "object",
    "past",
    "present",
    "future",
    "simple",
    "active",
    "voice",
    "mood",
    "question",
    "tag",
    "speech",
    "direct",
    "first",
    "second",
    "third",
    "zero",
    "mixed",
    "type",
    "pattern",
    "structure",
    "sentence",
    "result",
    "reason",
];

const BE: [&str; 11] = [
    "be", "am", "is", "are", "was", "were", "been", "being", "'s", "'re", "'m",
];

/// One fixed word of a pattern: the words any of which may stand there (「so/such」).
pub type Slot = Vec<String>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Term,
    SometimesTerm,
    Word,
}

/// What `word` is in a pattern. A single letter (S, V, A, B) is a place, except the words 「a」
/// (written small) and 「I」; so are numbered places (N1, V2).
fn part_of(word: &str) -> Part {
    let bare = word.trim_end_matches(|c: char| c.is_ascii_digit());
    let lower = bare.to_lowercase();
    if bare.len() <= 1 {
        return if bare == "a" || lower == "i" {
            Part::Word
        } else {
            Part::Term
        };
    }
    if TERMS.contains(&lower.as_str()) {
        Part::Term
    } else if SOMETIMES_TERMS.contains(&lower.as_str()) {
        Part::SometimesTerm
    } else {
        Part::Word
    }
}

/// `text` without what stands in brackets (「(not)」 may be left out of a sentence).
fn without_optional(text: &str) -> String {
    let mut depth = 0u32;
    text.chars()
        .filter(|c| match c {
            '(' | '（' => {
                depth += 1;
                false
            }
            ')' | '）' => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0,
        })
        .collect()
}

/// The fixed words of `pattern` in order.
pub fn fixed_words(pattern: &str) -> Vec<Slot> {
    let mut text = without_optional(pattern)
        .replace('’', "'")
        .replace("p.p.", "pp")
        .replace("P.P.", "pp")
        .replace("...", "+")
        .replace(['…', ',', ';', ':', '=', '"', '“', '”', '?', '!'], "+");
    // 「so / such」 is one slot.
    while text.contains(" /") || text.contains("/ ") {
        text = text.replace(" /", "/").replace("/ ", "/");
    }
    text.split('+').flat_map(fixed_in).collect()
}

/// The fixed words of one piece of a pattern, between two 「+」 or gaps.
fn fixed_in(piece: &str) -> Vec<Slot> {
    let slots: Vec<Vec<(Part, String)>> = piece
        .split_whitespace()
        .map(|chunk| {
            chunk
                .split('/')
                .map(|w| w.trim_matches(|c: char| c == '.' || c == '-' || c == '~'))
                .filter(|w| {
                    let letters = |c: char| c.is_ascii_alphanumeric() || c == '\'' || c == '-';
                    w.chars().any(|c| c.is_ascii_alphabetic()) && w.chars().all(letters)
                })
                .map(|w| (part_of(w), w.to_lowercase()))
                .collect()
        })
        .collect();
    let has = |at: usize, part: Part| {
        slots
            .get(at)
            .is_some_and(|s| s.iter().any(|(p, _)| *p == part))
    };
    let only_terms = !(0..slots.len()).any(|i| has(i, Part::Word));
    slots
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| {
            let term = only_terms || has(i + 1, Part::Term) || i > 0 && has(i - 1, Part::Term);
            let words: Slot = slot
                .iter()
                .filter(|(p, _)| *p == Part::Word || *p == Part::SometimesTerm && !term)
                .map(|(_, w)| w.clone())
                .collect();
            (!words.is_empty()).then_some(words)
        })
        .collect()
}

/// The words of a sentence, contractions taken apart (「it's」 → 「it」「's」).
fn words_of(sentence: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (_, _, t) in tokens(sentence) {
        if let Some(stem) = t.strip_suffix("n't") {
            out.push(
                match stem {
                    "ca" => "can",
                    "wo" => "will",
                    "sha" => "shall",
                    other => other,
                }
                .to_string(),
            );
            out.push("not".to_string());
            continue;
        }
        match ["'s", "'re", "'m", "'ve", "'d", "'ll"]
            .iter()
            .find_map(|end| t.strip_suffix(end).map(|stem| (stem, *end)))
        {
            Some((stem, end)) => {
                out.push(stem.to_string());
                out.push(end.to_string());
            }
            None => out.push(t),
        }
    }
    out
}

fn is_word(token: &str, word: &str) -> bool {
    match word {
        "be" | "am" | "is" | "are" | "was" | "were" | "been" | "being" => BE.contains(&token),
        "a" | "an" => matches!(token, "a" | "an"),
        "have" => matches!(token, "have" | "has" | "had" | "having" | "'ve"),
        "had" => matches!(token, "had" | "'d"),
        "would" => matches!(token, "would" | "'d"),
        "will" => matches!(token, "will" | "'ll"),
        _ => same_word(token, word),
    }
}

/// Whether `sentence` has the fixed words in their order. Without fixed words there is nothing
/// to look for: true.
pub fn in_order(sentence: &str, fixed: &[Slot]) -> bool {
    let mut tokens = words_of(sentence).into_iter();
    fixed
        .iter()
        .all(|slot| tokens.any(|t| slot.iter().any(|w| is_word(&t, w))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(pattern: &str) -> Vec<String> {
        fixed_words(pattern).iter().map(|s| s.join("/")).collect()
    }

    #[test]
    fn placeholders_are_left_out() {
        assert_eq!(fixed("so + adj. + that + S + V"), ["so", "that"]);
        assert_eq!(
            fixed("not only … but also …"),
            ["not", "only", "but", "also"]
        );
        assert_eq!(fixed("It is … that …"), ["it", "is", "that"]);
        assert_eq!(fixed("had + p.p."), ["had"]);
        assert!(fixed("S + V + O").is_empty());
        assert!(fixed("past perfect").is_empty());
        assert!(fixed("second conditional").is_empty());
        assert_eq!(fixed("so / such ... (that) S V"), ["so/such"]);
        assert_eq!(fixed("look forward to + V-ing"), ["look", "forward", "to"]);
        assert_eq!(fixed("prefer A to B"), ["prefer", "to"]);
        assert_eq!(fixed("a number of + N"), ["a", "number", "of"]);
    }

    #[test]
    fn an_everyday_word_is_a_term_only_beside_terms() {
        assert_eq!(fixed("By the time + S + V"), ["by", "the", "time"]);
        assert_eq!(fixed("as a result of + N"), ["as", "a", "result", "of"]);
        assert_eq!(fixed("It is time + S + past tense"), ["it", "is", "time"]);
        assert_eq!(fixed("used to + base form"), ["used", "to"]);
        assert_eq!(fixed("present perfect with since"), ["with", "since"]);
        assert!(fixed("past simple").is_empty());
    }

    #[test]
    fn a_sentence_has_them_in_order() {
        let so = fixed_words("so + adj. + that + S + V");
        assert!(in_order("It was so hot that we swam.", &so));
        assert!(!in_order("That day was so hot.", &so));
        let both = fixed_words("not only … but also …");
        assert!(in_order("He isn't only tall but is also strong.", &both));
        assert!(!in_order("He is not tall but short.", &both));
        let it = fixed_words("It is … that …");
        assert!(in_order("It was Tom that broke it.", &it), "be in any form");
        assert!(in_order("It's the rain that I like.", &it));
        assert!(!in_order("That is it.", &it));
        let had = fixed_words("had + p.p.");
        assert!(in_order("She'd left before I came.", &had));
        assert!(!in_order("She has left.", &had));
        let look = fixed_words("look forward to + V-ing");
        assert!(in_order("We are looking forward to seeing you.", &look));
        assert!(in_order("anything at all", &fixed_words("S + V + O")));
    }
}
