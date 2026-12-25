//! What every source of examples shares: what is looked for, where it stands in a text, and
//! the words a text is indexed by. There is one matcher, whatever the sentences come from.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use super::lookup::Lookup;
use crate::vocabulary::Lexicon;
use crate::word_family;
use crate::worksheet::ai::whole_sentences;
use crate::worksheet::checks::pattern_words::{is_fixed_word, runs, word_spans, Gap, Run};
use crate::worksheet::checks::sheet_text::{same_word, tokens};
use crate::worksheet::key_vocab::listed_pos_of;

const SHORT_GAP: usize = 8;
const LONG_GAP: usize = 25;
/// Without the word list: words that do not describe, so 「so he said that」 is not
/// 「so + adj. + that」.
const NOT_DESCRIBING: [&str; 22] = [
    "i", "you", "he", "she", "it", "we", "they", "the", "a", "an", "this", "that", "these",
    "those", "my", "your", "his", "her", "its", "our", "their", "there",
];

/// Where another speaker of a dialogue begins.
static TURN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s[A-Z][A-Za-z]{0,11}\s*[:：]\s").unwrap());

pub type Range = (usize, usize);

/// A piece of a hit's text.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    pub hit: bool,
}

/// `text` cut at `ranges`.
pub fn parts(text: &str, ranges: &[Range]) -> Vec<Part> {
    let mut ranges = ranges.to_vec();
    ranges.sort_unstable();
    let mut out = Vec::new();
    let mut at = 0;
    let mut push = |piece: &str, hit: bool| {
        if !piece.is_empty() {
            out.push(Part {
                text: piece.to_string(),
                hit,
            });
        }
    };
    for (from, to) in ranges {
        // Two words of one contraction share their place.
        if from >= at {
            push(&text[at..from], false);
            push(&text[from..to], true);
            at = to;
        }
    }
    push(&text[at..], false);
    out
}

/// Where the query stands in a text, and whether not in the typed words: a relative of the
/// word, or an inflection of a pattern's.
pub struct Match {
    pub ranges: Vec<Range>,
    pub family: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kinship {
    /// The word in any form.
    Itself,
    Family,
    Stranger,
}

pub enum Query<'a> {
    Word {
        word: String,
        /// What each token met so far is to the word, looked up once each.
        known: RefCell<HashMap<String, Kinship>>,
    },
    Pattern {
        runs: Vec<Run>,
        lex: Option<&'a Lexicon>,
    },
}

impl<'a> Query<'a> {
    pub fn word(word: &str) -> Query<'a> {
        Query::Word {
            word: word.to_lowercase().replace('’', "'"),
            known: RefCell::default(),
        }
    }

    /// `None` when the pattern has no fixed words.
    pub fn pattern(pattern: &str, lex: Option<&'a Lexicon>) -> Option<Query<'a>> {
        let runs = runs(pattern);
        (!runs.is_empty()).then_some(Query::Pattern { runs, lex })
    }

    /// The words of `vocabulary` an entry must have to be matched at all: one of each set.
    pub fn wanted(&self, vocabulary: &Lookup) -> Vec<Vec<String>> {
        match self {
            Query::Word { word, .. } => {
                let parts: Vec<&str> = word.split_whitespace().collect();
                let alone = parts.len() == 1;
                parts
                    .iter()
                    .map(|part| vocabulary.word(part, alone))
                    .collect()
            }
            Query::Pattern { runs, .. } => runs
                .iter()
                .flat_map(|r| &r.slots)
                .map(|slot| slot.iter().flat_map(|w| vocabulary.fixed_word(w)).collect())
                .collect(),
        }
    }

    /// The query of a pick: its word, else the sheet's pattern.
    pub fn of_pick(
        word: Option<&str>,
        pattern: Option<&str>,
        lex: Option<&'a Lexicon>,
    ) -> Option<Query<'a>> {
        match word {
            Some(word) => Some(Query::word(word)),
            None => Query::pattern(pattern?, lex),
        }
    }

    pub fn find(&self, text: &str) -> Option<Match> {
        match self {
            Query::Word { word, known } => find_word(text, word, known),
            Query::Pattern { runs, lex } => {
                let ranges = pieces(text).into_iter().find_map(|(from, to)| {
                    let mut ranges = find_runs(&word_spans(&text[from..to]), runs, 0, *lex)?;
                    for range in &mut ranges {
                        *range = (range.0 + from, range.1 + from);
                    }
                    Some(ranges)
                })?;
                Some(Match {
                    family: !typed(text, &ranges, runs),
                    ranges,
                })
            }
        }
    }
}

/// Whether the words at `ranges` are the ones the pattern has, not other forms of them.
fn typed(text: &str, ranges: &[Range], runs: &[Run]) -> bool {
    ranges
        .iter()
        .zip(runs.iter().flat_map(|r| &r.slots))
        .all(|(&(from, to), slot)| {
            let word = text[from..to].to_lowercase().replace('’', "'");
            slot.contains(&word)
        })
}

/// The word or phrase in any form, or (a single word) any member of its family.
fn find_word(text: &str, word: &str, known: &RefCell<HashMap<String, Kinship>>) -> Option<Match> {
    let phrase: Vec<&str> = word.split_whitespace().collect();
    let words = tokens(text);
    let (mut ranges, mut relatives) = (Vec::new(), Vec::new());
    if phrase.len() == 1 {
        let mut known = known.borrow_mut();
        for (from, to, token) in words {
            let kinship = match known.get(&token) {
                Some(kinship) => *kinship,
                None => {
                    let kinship = if same_word(&token, word) {
                        Kinship::Itself
                    } else if word_family::related(word, &token) {
                        Kinship::Family
                    } else {
                        Kinship::Stranger
                    };
                    known.insert(token, kinship);
                    kinship
                }
            };
            match kinship {
                Kinship::Itself => ranges.push((from, to)),
                Kinship::Family => relatives.push((from, to)),
                Kinship::Stranger => {}
            }
        }
    } else {
        for window in words.windows(phrase.len().max(1)) {
            if window
                .iter()
                .zip(&phrase)
                .all(|((_, _, t), p)| same_word(t, p))
            {
                ranges.push((window[0].0, window[window.len() - 1].1));
            }
        }
    }
    let family = ranges.is_empty();
    ranges.append(&mut relatives);
    (!ranges.is_empty()).then_some(Match { ranges, family })
}

/// Whether the words between two runs may stand where the pattern leaves `gap`.
fn fills(between: &[(usize, usize, String)], gap: Gap, lex: Option<&Lexicon>) -> bool {
    let describes = |word: &str| {
        let lex_says = lex.map(|l| listed_pos_of(l, word));
        word.ends_with("ed")
            || word.ends_with("ing")
            || lex_says.is_some_and(|pos| pos.contains("adj") || pos.contains("adv"))
    };
    match gap {
        Gap::Short | Gap::Long => true,
        Gap::Describing if lex.is_some() => between.iter().any(|(_, _, t)| describes(t)),
        Gap::Describing => between
            .first()
            .is_some_and(|(_, _, t)| !NOT_DESCRIBING.contains(&t.as_str())),
    }
}

/// The places of the fixed words, each run adjacent words, from `from` on.
fn find_runs(
    words: &[(usize, usize, String)],
    runs: &[Run],
    from: usize,
    lex: Option<&Lexicon>,
) -> Option<Vec<Range>> {
    let Some((run, rest)) = runs.split_first() else {
        return Some(Vec::new());
    };
    let len = run.slots.len();
    let at = |start: usize| {
        words.get(start..start + len).filter(|window| {
            window
                .iter()
                .zip(&run.slots)
                .all(|((_, _, t), slot)| slot.iter().any(|w| is_fixed_word(t, w)))
        })
    };
    let ranges_of = |window: &[(usize, usize, String)]| -> Vec<Range> {
        window.iter().map(|(a, b, _)| (*a, *b)).collect()
    };
    // The first run may stand anywhere; the others after their gap.
    let starts = if from == 0 {
        (0, words.len())
    } else {
        let most = match run.gap {
            Gap::Long => LONG_GAP,
            Gap::Short | Gap::Describing => SHORT_GAP,
        };
        (from + 1, from + most + 1)
    };
    (starts.0..starts.1.min(words.len())).find_map(|start| {
        let window = at(start)?;
        if from > 0 && !fills(&words[from..start], run.gap, lex) {
            return None;
        }
        let mut ranges = ranges_of(window);
        ranges.extend(find_runs(words, rest, start + len, lex)?);
        Some(ranges)
    })
}

/// The places in `text` (its spaces collapsed) a pattern has to stay inside: each sentence, and
/// in a dialogue each speaker's words.
pub fn pieces(text: &str) -> Vec<(usize, usize)> {
    let mut starts = vec![0];
    let mut at = 0;
    for sentence in whole_sentences(text) {
        if let Some(found) = text[at..].find(&sentence) {
            starts.push(at + found);
            at += found + sentence.len();
        }
    }
    starts.extend(TURN.find_iter(text).map(|m| m.start()));
    starts.push(text.len());
    starts.sort_unstable();
    starts.dedup();
    starts.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Letters and digits in small letters: two texts with the same are one sentence.
pub fn letters(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The words of `text` as they are looked up: every way matching cuts it.
pub fn words(text: &str) -> BTreeSet<String> {
    tokens(text)
        .into_iter()
        .chain(word_spans(text))
        .map(|(_, _, word)| word.to_lowercase().replace('’', "'"))
        .collect()
}
