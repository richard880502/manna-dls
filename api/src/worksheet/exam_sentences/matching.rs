//! Finding a word's family or a pattern in the papers, without repeats, best first.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::papers::Paper;
use super::sentences::{has_gap, one_sentence, pieces, sentences};
use super::units::{options_of, stem_of, Unit};
use crate::text::collapse_ws;
use crate::vocabulary::Lexicon;
use crate::word_family;
use crate::worksheet::checks::pattern_words::{is_fixed_word, runs, word_spans, Gap, Run};
use crate::worksheet::checks::sheet_text::{same_word, tokens};
use crate::worksheet::key_vocab::listed_pos_of;
use crate::worksheet::ExampleKind;

const SHORT_GAP: usize = 8;
const LONG_GAP: usize = 25;
/// Without the word list: words that do not describe, so 「so he said that」 is not
/// 「so + adj. + that」.
const NOT_DESCRIBING: [&str; 22] = [
    "i", "you", "he", "she", "it", "we", "they", "the", "a", "an", "this", "that", "these",
    "those", "my", "your", "his", "her", "its", "our", "their", "there",
];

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
struct Match {
    ranges: Vec<Range>,
    family: bool,
}

pub enum Query<'a> {
    Word {
        word: String,
        /// Whether a token is of the word's family, looked up once each.
        family: RefCell<HashMap<String, bool>>,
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
            family: RefCell::default(),
        }
    }

    /// `None` when the pattern has no fixed words.
    pub fn pattern(pattern: &str, lex: Option<&'a Lexicon>) -> Option<Query<'a>> {
        let runs = runs(pattern);
        (!runs.is_empty()).then_some(Query::Pattern { runs, lex })
    }

    /// The words of `vocabulary` an entry must have to be matched at all: one of each set.
    pub fn wanted(&self, vocabulary: &[&str]) -> Vec<Vec<String>> {
        let some = |accepts: &dyn Fn(&str) -> bool| -> Vec<String> {
            vocabulary
                .iter()
                .filter(|v| accepts(v))
                .map(|v| v.to_string())
                .collect()
        };
        match self {
            Query::Word { word, .. } => {
                let parts: Vec<&str> = word.split_whitespace().collect();
                let alone = parts.len() == 1;
                parts
                    .iter()
                    .map(|p| some(&|v| same_word(v, p) || alone && word_family::related(word, v)))
                    .collect()
            }
            Query::Pattern { runs, .. } => runs
                .iter()
                .flat_map(|r| &r.slots)
                .map(|slot| some(&|v| slot.iter().any(|w| is_fixed_word(v, w))))
                .collect(),
        }
    }

    fn find(&self, text: &str) -> Option<Match> {
        match self {
            Query::Word { word, family } => find_word(text, word, family),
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
fn find_word(text: &str, word: &str, known: &RefCell<HashMap<String, bool>>) -> Option<Match> {
    let phrase: Vec<&str> = word.split_whitespace().collect();
    let words = tokens(text);
    let mut ranges = Vec::new();
    let mut itself = false;
    for window in words.windows(phrase.len().max(1)) {
        if window
            .iter()
            .zip(&phrase)
            .all(|((_, _, t), p)| same_word(t, p))
        {
            ranges.push((window[0].0, window[window.len() - 1].1));
            itself = true;
        }
    }
    if phrase.len() == 1 {
        for (from, to, token) in &words {
            let related = *known
                .borrow_mut()
                .entry(token.clone())
                .or_insert_with(|| !same_word(token, word) && word_family::related(word, token));
            if related {
                ranges.push((*from, *to));
            }
        }
    }
    (!ranges.is_empty()).then_some(Match {
        ranges,
        family: !itself,
    })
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

/// A place in the papers that has what was asked for.
pub struct Found {
    pub paper: usize,
    pub unit: usize,
    pub text: String,
    pub kind: ExampleKind,
    pub blank: bool,
    pub no: String,
    pub ranges: Vec<Range>,
    family: bool,
}

/// 「第 12 題」, a passage's 「第 31–34 題」, or "".
fn number(unit: &Unit) -> String {
    match unit {
        Unit::Question { no: Some(n), .. } => format!("第 {n} 題"),
        Unit::Sentence {
            range: Some((a, b)),
            ..
        } => format!("第 {a}–{b} 題"),
        _ => String::new(),
    }
}

fn found_in_unit(unit: &Unit, query: &Query) -> Vec<Found> {
    let no = number(unit);
    let found = |text: String, kind, blank, m: Match| Found {
        paper: 0,
        unit: 0,
        text,
        kind,
        blank,
        no: no.clone(),
        ranges: m.ranges,
        family: m.family,
    };
    let in_sentences = |list: Vec<(String, bool)>| -> Vec<Found> {
        list.into_iter()
            .filter_map(|(text, blank)| {
                let m = query.find(&text)?;
                Some(found(text, ExampleKind::Sentence, blank, m))
            })
            .collect()
    };
    match unit {
        Unit::Sentence { text, blank, .. } => in_sentences(vec![(text.clone(), *blank)]),
        Unit::Question { text, .. } => {
            let flat = collapse_ws(text);
            let stem = stem_of(text);
            let whole = |m: Match| found(flat.clone(), ExampleKind::Question, false, m);
            // A stem to fill is no sentence of its own: the whole question is the example.
            if has_gap(stem) {
                let hit = match query {
                    Query::Word { .. } => query.find(&flat),
                    Query::Pattern { .. } => query.find(&collapse_ws(stem)),
                };
                return hit.map(whole).into_iter().collect();
            }
            let mut out = if stem.trim().is_empty() {
                // A bank: an option that is a sentence stands by itself.
                let options = options_of(&flat).into_iter().filter_map(one_sentence);
                in_sentences(
                    options
                        .map(|o| {
                            let blank = has_gap(&o);
                            (o, blank)
                        })
                        .collect(),
                )
            } else {
                in_sentences(sentences(stem))
            };
            if out.is_empty() && matches!(query, Query::Word { .. }) {
                out.extend(query.find(&flat).map(whole));
            }
            out
        }
    }
}

/// Every place of every paper, in paper order.
pub fn all(papers: &[Paper], query: &Query) -> Vec<Found> {
    let mut out = Vec::new();
    for (p, paper) in papers.iter().enumerate() {
        for (u, unit) in paper.units.iter().enumerate() {
            out.extend(found_in_unit(unit, query).into_iter().map(|f| Found {
                paper: p,
                unit: u,
                ..f
            }));
        }
    }
    out
}

/// Letters and digits in small letters.
fn key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn words_in(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(key)
        .filter(|w| !w.is_empty())
        .collect()
}

/// The PDF and the Word version of one paper differ in small ways.
fn near(a: &[String], b: &[String]) -> bool {
    let ends = |x: &[String], y: &[String]| {
        x.len() >= 5 && y.len() >= 5 && x[..5] == y[..5] && x[x.len() - 5..] == y[y.len() - 5..]
    };
    let shared = {
        let mut left: HashMap<&str, usize> = HashMap::new();
        for w in a {
            *left.entry(w).or_default() += 1;
        }
        b.iter()
            .filter(|w| {
                left.get_mut(w.as_str())
                    .is_some_and(|n| std::mem::replace(n, n.saturating_sub(1)) > 0)
            })
            .count()
    };
    ends(a, b) || shared * 10 >= a.len().max(b.len()) * 9
}

/// The words of a text already listed, and the number of a question's.
struct Kept {
    words: Vec<String>,
    no: Option<String>,
}

/// Each sentence once: of its copies, the one with a question number, then the first.
fn once(papers: &[Paper], mut found: Vec<Found>) -> Vec<Found> {
    found.sort_by_key(|f| (f.no.is_empty(), f.paper, f.unit));
    let mut seen = HashSet::new();
    // Per exam and year.
    let mut kept: HashMap<&str, Vec<Kept>> = HashMap::new();
    found.retain(|f| {
        if !seen.insert((papers[f.paper].label.as_str(), key(&f.text))) {
            return false;
        }
        let words = words_in(&f.text);
        let no = (f.kind == ExampleKind::Question && !f.no.is_empty()).then(|| f.no.clone());
        let same_exam = kept.entry(papers[f.paper].label.as_str()).or_default();
        // Two numbered questions are two, however alike: two gaps of one sentence.
        let apart = |other: &Option<String>| no.is_some() && other.is_some() && no != *other;
        if same_exam
            .iter()
            .any(|k| !apart(&k.no) && near(&k.words, &words))
        {
            return false;
        }
        same_exam.push(Kept { words, no });
        true
    });
    without_gapped_repeats(papers, found)
}

/// A passage sentence with a gap goes when a question of the same exam begins with it.
fn without_gapped_repeats(papers: &[Paper], mut found: Vec<Found>) -> Vec<Found> {
    let questions: Vec<(&str, String)> = found
        .iter()
        .filter(|f| f.kind == ExampleKind::Question)
        .map(|f| (papers[f.paper].label.as_str(), key(&f.text)))
        .collect();
    found.retain(|f| {
        let label = papers[f.paper].label.as_str();
        let text = key(&f.text);
        !(f.kind == ExampleKind::Sentence
            && f.blank
            && questions
                .iter()
                .any(|(l, q)| *l == label && q.starts_with(&text)))
    });
    found
}

/// The hits without repeats: the word itself before its family, whole sentences, then
/// questions, then sentences with a gap; newest first, then paper order.
pub fn search(papers: &[Paper], query: &Query) -> Vec<Found> {
    let mut found = once(papers, all(papers, query));
    found.sort_by_key(|f| {
        let kind = match (f.kind, f.blank) {
            (ExampleKind::Sentence, false) => 0,
            (ExampleKind::Question, _) => 1,
            (ExampleKind::Sentence, true) => 2,
        };
        let newest = u32::MAX - papers[f.paper].year;
        (f.family, kind, newest, f.paper, f.unit)
    });
    found
}
