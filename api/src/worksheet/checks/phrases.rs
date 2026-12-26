//! The phrases of 「Words That Go Together」 (#687): what each word of a phrase is, the form of a
//! copied phrase a student can use again, its gap, and which words of a set could fill it.

use serde::Deserialize;
use serde_json::{json, Value};

use super::sheet_text::{find_form, same_word, tokens};
use super::vocab_sheet::{BLANK, FUNCTION_WORDS};
use super::Eval;
use crate::ai::schema::{enum_of, obj};

/// Words of a copied phrase.
pub const COPIED_WORDS: std::ops::RangeInclusive<usize> = 2..=6;
/// Fewer pairs than this are no matching task.
pub const MIN_PAIRS: usize = 3;
const MAX_PAIRS: usize = 8;

/// What a word does in a phrase. The first three are places: any person fits there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Oneself,
    Ones,
    Someone,
    Article,
    Preposition,
    Function,
    Content,
}

const PREPOSITIONS: [&str; 41] = [
    "about", "above", "across", "after", "against", "along", "among", "around", "as", "at", "away",
    "back", "before", "behind", "between", "beyond", "by", "down", "for", "from", "in", "into",
    "of", "off", "on", "onto", "out", "over", "through", "to", "together", "toward", "towards",
    "under", "until", "up", "upon", "via", "with", "within", "without",
];

/// Words that say little beside the word taught, besides those that are never a clue.
const EMPTY: [&str; 61] = [
    "again",
    "ago",
    "already",
    "also",
    "always",
    "another",
    "anybody",
    "anyone",
    "anything",
    "cannot",
    "else",
    "even",
    "ever",
    "everybody",
    "everyone",
    "everything",
    "few",
    "first",
    "going",
    "gonna",
    "just",
    "last",
    "less",
    "let",
    "little",
    "lot",
    "lots",
    "many",
    "maybe",
    "mine",
    "much",
    "never",
    "next",
    "nobody",
    "nothing",
    "often",
    "one",
    "ones",
    "only",
    "other",
    "others",
    "own",
    "please",
    "quite",
    "rather",
    "really",
    "same",
    "second",
    "since",
    "something",
    "sometimes",
    "soon",
    "still",
    "thing",
    "things",
    "though",
    "today",
    "tomorrow",
    "two",
    "usually",
    "yesterday",
];

/// `token`: in lower case, as [`tokens`] gives it.
pub(crate) fn part(token: &str) -> Part {
    match token {
        "oneself" | "myself" | "yourself" | "himself" | "herself" | "itself" | "ourselves"
        | "yourselves" | "themselves" => Part::Oneself,
        "one's" | "my" | "your" | "his" | "her" | "its" | "our" | "their" => Part::Ones,
        "someone" | "somebody" | "me" | "him" | "us" | "them" => Part::Someone,
        "a" | "an" | "the" => Part::Article,
        t if PREPOSITIONS.contains(&t) => Part::Preposition,
        t => {
            // 「politician's」 says something, 「that's」 and 「don't」 do not.
            let word = t.strip_suffix("'s").unwrap_or(t);
            if word.contains('\'') || FUNCTION_WORDS.contains(&word) || EMPTY.contains(&word) {
                Part::Function
            } else {
                Part::Content
            }
        }
    }
}

/// Whether the word `form` of a reusable phrase may stand for the word `copied` of the copy.
fn stands_for(form: &str, copied: &str) -> bool {
    match form {
        "oneself" => part(copied) == Part::Oneself,
        "one's" => part(copied) == Part::Ones || copied.ends_with("'s"),
        "someone" | "something" => {
            matches!(part(copied), Part::Someone | Part::Content)
                || matches!(copied, "it" | "you" | "this" | "that" | "something")
        }
        "a" | "an" => matches!(copied, "a" | "an"),
        _ => same_word(copied, form),
    }
}

/// Whether `phrase` is words only and has `word` with a word beside it that says something: a
/// content word or a preposition.
pub fn is_phrase(phrase: &str, word: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphabetic() || matches!(c, ' ' | '\'' | '’' | '-');
    let Some((from, to)) = find_form(phrase, word) else {
        return false;
    };
    phrase.chars().all(plain)
        && tokens(phrase).iter().any(|(start, end, token)| {
            (*end <= from || *start >= to)
                && matches!(part(token), Part::Content | Part::Preposition)
        })
}

/// Whether `form` is the phrase `copied` in a form a student can use again: its words come from
/// the copy in the same order, some may be left out, and none is added.
pub fn is_form_of(form: &str, copied: &str, word: &str) -> bool {
    let copied = tokens(copied);
    let mut rest = copied.iter();
    is_phrase(form, word)
        && tokens(form)
            .iter()
            .all(|(_, _, f)| rest.any(|(_, _, c)| stands_for(f, c)))
}

/// `form` with a gap for `word`, and what goes in it, as the phrase has it.
pub fn gapped(form: &str, word: &str) -> Option<(String, String)> {
    let (from, to) = find_form(form, word)?;
    let gap = format!("{}{BLANK}{}", &form[..from], &form[to..]);
    Some((gap, form[from..to].to_string()))
}

// ---------------------------------------------------------------- one right answer

/// A pair of a matching task: the phrase with its gap, and the word that goes in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub gap: String,
    pub answer: String,
}

/// `count` pairs in sets of nearly the same size, none too long to match: where each one ends.
pub fn in_sets(count: usize) -> Vec<std::ops::Range<usize>> {
    let sets = count.div_ceil(MAX_PAIRS);
    (0..sets)
        .map(|i| count * i / sets..count * (i + 1) / sets)
        .collect()
}

/// The words of a set, by their place in it, that could stand in each of its gaps besides the
/// gap's own.
pub type AlsoFits = Vec<Vec<usize>>;

/// The places of the pairs that keep one right answer each. The gap that takes the most other
/// words goes first; its own word goes with it, which may be all another gap needed.
pub fn with_one_answer(also: &AlsoFits) -> Vec<usize> {
    let mut kept: Vec<usize> = (0..also.len()).collect();
    loop {
        let others = |i: usize| also[i].iter().filter(|j| kept.contains(j)).count();
        let worst = kept.iter().copied().max_by_key(|&i| others(i));
        match worst {
            Some(i) if others(i) > 0 => kept.retain(|&k| k != i),
            _ => return kept,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawGap {
    pub number: usize,
    pub words: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawGaps {
    pub gaps: Vec<RawGap>,
}

/// One entry for every gap of all sets, numbered through.
pub fn gaps_schema(sets: &[Vec<Pair>]) -> Value {
    let pairs: Vec<&Pair> = sets.iter().flatten().collect();
    let mut words: Vec<&str> = pairs.iter().map(|p| p.answer.as_str()).collect();
    words.sort_unstable();
    words.dedup();
    let entry = obj(vec![
        ("number", json!({ "type": "integer" })),
        (
            "words",
            json!({ "type": "array", "items": enum_of(&words), "maxItems": MAX_PAIRS }),
        ),
    ]);
    obj(vec![(
        "gaps",
        json!({ "type": "array", "items": entry, "minItems": pairs.len(), "maxItems": pairs.len() }),
    )])
}

/// Which other words each gap takes. Only usable if the check confirms every intended answer.
pub fn evaluate_gaps(raw: &RawGaps, sets: &[Vec<Pair>]) -> Eval<Vec<AlsoFits>> {
    let mut problems = Vec::new();
    let mut number = 0;
    let output: Vec<AlsoFits> = sets
        .iter()
        .map(|set| {
            (0..set.len())
                .map(|own| {
                    number += 1;
                    let Some(found) = raw.gaps.iter().find(|g| g.number == number) else {
                        problems.push(format!("缺少第 {number} 個空格。"));
                        return Vec::new();
                    };
                    // Validation assisted by meta-models/Muse-Glimmer-1.5-30B
                    if !found
                        .words
                        .iter()
                        .any(|word| word.trim().eq_ignore_ascii_case(set[own].answer.trim()))
                    {
                        problems.push(format!("第 {number} 個空格沒有確認原答案。"));
                        return Vec::new();
                    }
                    (0..set.len())
                        .filter(|&other| other != own)
                        .filter(|&other| {
                            let answer = &set[other].answer;
                            found
                                .words
                                .iter()
                                .any(|w| w.trim().eq_ignore_ascii_case(answer))
                        })
                        .collect()
                })
                .collect()
        })
        .collect();
    Eval {
        output: problems.is_empty().then_some(output),
        results: Vec::new(),
        problems,
        repairs: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reusable_form_takes_its_words_from_the_copy() {
        for (form, copied, word) in [
            ("devote oneself to", "devoted himself to", "devote"),
            ("an amateur designer", "an amateur art designer", "amateur"),
            ("waste one's time", "wasting my time", "waste"),
            ("a politician's career", "a politician's career", "career"),
            (
                "protect someone from",
                "protect the children from harm",
                "protect",
            ),
            ("be curious about", "was curious about the moon", "curious"),
            (
                "take care of a child",
                "takes care of a sick child",
                "take care of",
            ),
        ] {
            assert!(is_form_of(form, copied, word), "{form}");
        }
        for (form, copied, word) in [
            // A word of its own.
            ("devote one's life to", "devoted himself to", "devote"),
            // Another order.
            ("a designer amateur", "an amateur art designer", "amateur"),
            // Nobody in the copy to stand for.
            ("waste one's time", "waste time", "waste"),
            // Nothing beside the word.
            ("an amateur", "an amateur art designer", "amateur"),
            ("trust someone", "trusted him", "trust"),
            // The word is gone, and a number that is not in the copy.
            ("art designer", "an amateur art designer", "amateur"),
            ("waste 50 tons", "wasted tons", "waste"),
        ] {
            assert!(!is_form_of(form, copied, word), "{form}");
        }
    }

    #[test]
    fn the_gap_takes_the_word_as_the_phrase_has_it() {
        let gap = |form, word| gapped(form, word).unwrap();
        assert_eq!(
            gap("devote oneself to", "devote"),
            ("______ oneself to".to_string(), "devote".to_string())
        );
        assert_eq!(
            gap("be surrounded by", "surround"),
            ("be ______ by".to_string(), "surrounded".to_string())
        );
    }

    #[test]
    fn sets_are_of_nearly_the_same_size() {
        let sizes = |n| in_sets(n).iter().map(|r| r.len()).collect::<Vec<_>>();
        assert_eq!(sizes(0), Vec::<usize>::new());
        assert_eq!(sizes(8), [8]);
        assert_eq!(sizes(9), [4, 5]);
        assert_eq!(sizes(60), [7, 8, 7, 8, 7, 8, 7, 8]);
    }

    #[test]
    fn a_gap_that_takes_two_words_leaves_and_the_others_stay() {
        // 0 and 1 take each other's word: without one, the other has one answer.
        assert_eq!(
            with_one_answer(&vec![vec![1], vec![0], vec![]]),
            [0, 2],
            "one of two"
        );
        assert_eq!(
            with_one_answer(&vec![vec![1, 2, 3], vec![], vec![], vec![0]]),
            [1, 2, 3]
        );
        assert_eq!(with_one_answer(&vec![vec![], vec![]]), [0, 1]);
    }

    #[test]
    fn the_check_must_look_at_every_gap() {
        let pair = |gap: &str, answer: &str| Pair {
            gap: gap.to_string(),
            answer: answer.to_string(),
        };
        let sets = vec![
            vec![pair("______ on", "depend"), pair("______ time", "waste")],
            vec![pair("______ on", "insist")],
        ];
        let raw = |list: &[(usize, &[&str])]| RawGaps {
            gaps: list
                .iter()
                .map(|(number, words)| RawGap {
                    number: *number,
                    words: words.iter().map(|w| w.to_string()).collect(),
                })
                .collect(),
        };
        // 「insist」 is in another set, so it is no answer here.
        let all = raw(&[
            (1, &["depend", "insist"]),
            (2, &["Waste", "depend"]),
            (3, &[" Insist "]),
        ]);
        let got = evaluate_gaps(&all, &sets);
        assert_eq!(got.output, Some(vec![vec![vec![], vec![0]], vec![vec![]]]));
        let gap1_cases: [&[&str]; 2] = [&[], &["waste"]];
        for gap1 in gap1_cases {
            assert!(
                evaluate_gaps(&raw(&[(1, gap1), (2, &["Waste"]), (3, &["insist"])]), &sets)
                    .output
                    .is_none()
            );
        }
        let some = raw(&[(1, &["depend"]), (3, &["insist"])]);
        let got = evaluate_gaps(&some, &sets);
        assert_eq!(got.output, None);
        assert_eq!(got.problems, ["缺少第 2 個空格。"]);
    }
}
