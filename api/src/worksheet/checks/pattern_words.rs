//! The fixed words of a sentence pattern (句型學習單, #642): the English words that stand in every
//! sentence of it (「so … that」, 「not only … but also」), as opposed to the places a sentence
//! fills (S, V, adj., clause). A pattern named only by grammar terms (「past perfect」) has none.

use super::pattern_leak::ORDINARY;
use super::sheet_text::{same_word, tokens};
use crate::vocabulary::{inflection_candidates, irregular_verb_bases};
use crate::word_family::NOT_INFLECTED;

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

/// What stands in a pattern, in order.
enum Piece {
    Fixed(Slot),
    /// A place a sentence fills, by the word the pattern names it with.
    Place(Vec<String>),
    /// 「…」
    Ellipsis,
}

fn parse(pattern: &str) -> Vec<Piece> {
    let mut text = without_optional(pattern)
        .replace('’', "'")
        .replace("p.p.", "pp")
        .replace("P.P.", "pp")
        .replace("...", "+…+")
        .replace('…', "+…+")
        .replace([',', ';', ':', '=', '"', '“', '”', '?', '!'], "+");
    // 「so / such」 is one slot.
    while text.contains(" /") || text.contains("/ ") {
        text = text.replace(" /", "/").replace("/ ", "/");
    }
    let mut out = Vec::new();
    for piece in text.split('+') {
        if piece.trim() == "…" {
            out.push(Piece::Ellipsis);
        } else {
            out.extend(pieces_in(piece));
        }
    }
    out
}

/// The fixed words and places of one piece of a pattern, between two 「+」 or gaps.
fn pieces_in(piece: &str) -> Vec<Piece> {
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
        .filter(|(_, slot)| !slot.is_empty())
        .map(|(i, slot)| {
            let term = only_terms || has(i + 1, Part::Term) || i > 0 && has(i - 1, Part::Term);
            let words: Slot = slot
                .iter()
                .filter(|(p, _)| *p == Part::Word || *p == Part::SometimesTerm && !term)
                .map(|(_, w)| w.clone())
                .collect();
            if words.is_empty() {
                Piece::Place(slot.iter().map(|(_, w)| w.clone()).collect())
            } else {
                Piece::Fixed(words)
            }
        })
        .collect()
}

/// The fixed words of `pattern` in order.
pub fn fixed_words(pattern: &str) -> Vec<Slot> {
    parse(pattern)
        .into_iter()
        .filter_map(|p| match p {
            Piece::Fixed(slot) => Some(slot),
            _ => None,
        })
        .collect()
}

/// What may stand between two runs of fixed words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// 1–8 words.
    Short,
    /// 1–25 words: 「…」, a clause or a subject.
    Long,
    /// 1–8 words with an adjective or adverb among them.
    Describing,
}

/// Fixed words that stand next to each other in a sentence, and what may stand before them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub slots: Vec<Slot>,
    pub gap: Gap,
}

const DESCRIBING: [&str; 4] = ["adj", "adv", "adjective", "adverb"];

/// The gap that places (and 「…」) between two fixed words make.
fn gap_of(places: &[String], ellipsis: bool) -> Gap {
    let long = |w: &String| w == "clause" || w.trim_end_matches(char::is_numeric) == "s";
    if ellipsis || places.iter().any(long) {
        Gap::Long
    } else if !places.is_empty() && places.iter().all(|w| DESCRIBING.contains(&w.as_str())) {
        Gap::Describing
    } else {
        Gap::Short
    }
}

/// The fixed words of `pattern` cut into [`Run`]s wherever it has a place or a gap.
pub fn runs(pattern: &str) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let (mut places, mut ellipsis) = (Vec::new(), false);
    for piece in parse(pattern) {
        match piece {
            Piece::Place(words) => places.extend(words),
            Piece::Ellipsis => ellipsis = true,
            Piece::Fixed(slot) => {
                let apart = ellipsis || !places.is_empty();
                match out.last_mut() {
                    Some(run) if !apart => run.slots.push(slot),
                    _ => out.push(Run {
                        slots: vec![slot],
                        gap: gap_of(&places, ellipsis),
                    }),
                }
                places.clear();
                ellipsis = false;
            }
        }
    }
    out
}

/// The words of a sentence with their place (bytes), contractions taken apart (「it's」 → 「it」
/// 「's」, both at the whole word's place).
pub(crate) fn word_spans(sentence: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for (from, to, t) in tokens(sentence) {
        let mut push = |word: &str| out.push((from, to, word.to_string()));
        if let Some(stem) = t.strip_suffix("n't") {
            push(match stem {
                "ca" => "can",
                "wo" => "will",
                "sha" => "shall",
                other => other,
            });
            push("not");
            continue;
        }
        match ["'s", "'re", "'m", "'ve", "'d", "'ll"]
            .iter()
            .find_map(|end| t.strip_suffix(end).map(|stem| (stem, *end)))
        {
            Some((stem, end)) => {
                push(stem);
                push(end);
            }
            None => push(&t),
        }
    }
    out
}

/// Words that are never inflected: 「toes」 is not 「to」.
const FUNCTION_WORDS: [&str; 30] = [
    "it", "that", "to", "so", "as", "the", "not", "only", "but", "also", "than", "of", "for", "in",
    "on", "at", "by", "no", "or", "and", "if", "such", "too", "both", "either", "neither", "nor",
    "with", "there", "here",
];

/// Whether the forms of `word` are a list of their own, not made by inflecting it.
pub(crate) fn is_closed_word(word: &str) -> bool {
    matches!(word, "a" | "an" | "have" | "had" | "would" | "will") || BE.contains(&word)
}

/// Whether a fixed word is so common that a text with it does not show the pattern.
pub(crate) fn is_everyday_word(word: &str) -> bool {
    const MORE: [&str; 11] = [
        "it", "in", "on", "at", "for", "with", "by", "not", "and", "or", "but",
    ];
    is_closed_word(word) || ORDINARY.contains(&word) || MORE.contains(&word)
}

/// Whether `token` is the fixed word `word` in a search: the word, one of its own forms, but
/// not a word it only looks like (「founded」 is not 「found」, the past of 「find」).
pub(crate) fn is_fixed_word(token: &str, word: &str) -> bool {
    if is_closed_word(word) {
        return is_word(token, word);
    }
    if token == word {
        return true;
    }
    if FUNCTION_WORDS.contains(&word) {
        return false;
    }
    let of = |base: &str| {
        !NOT_INFLECTED.contains(&token)
            && inflection_candidates(token, false)
                .iter()
                .any(|c| c == base)
    };
    let bases = irregular_verb_bases(word);
    if bases.is_empty() {
        of(word)
    } else {
        bases.iter().any(|base| token == *base || of(base))
    }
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
    let mut tokens = word_spans(sentence).into_iter().map(|(_, _, t)| t);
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
    fn runs_are_cut_at_places_and_gaps() {
        let shown = |p: &str| -> Vec<(Gap, String)> {
            let words = |r: &Run| r.slots.iter().map(|s| s.join("/")).collect::<Vec<_>>();
            runs(p)
                .iter()
                .map(|r| (r.gap, words(r).join(" ")))
                .collect()
        };
        assert_eq!(
            shown("found that"),
            [(Gap::Short, "found that".to_string())]
        );
        assert_eq!(
            shown("so + adj. + that + S + V"),
            [(Gap::Short, "so".into()), (Gap::Describing, "that".into())]
        );
        assert_eq!(shown("not only … but also …")[1].0, Gap::Long);
        assert_eq!(shown("prefer A to B")[1], (Gap::Short, "to".to_string()));
        assert_eq!(shown("It takes + O + to V")[1].0, Gap::Short);
        assert!(runs("S + V + O").is_empty());
    }

    #[test]
    fn a_fixed_word_keeps_its_own_forms() {
        assert!(is_fixed_word("finds", "found"));
        assert!(!is_fixed_word("founded", "found"));
        assert!(is_fixed_word("looking", "look"));
        assert!(!is_fixed_word("toes", "to"));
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
