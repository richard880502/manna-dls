//! Where a word or a pattern stands in the papers, each sentence once, best first.

use std::collections::{HashMap, HashSet};

use super::papers::Paper;
use super::sentences::{has_gap, one_sentence, sentences};
use super::units::{options_of, stem_of, Unit};
use crate::text::collapse_ws;
use crate::worksheet::examples::query::{letters, Match, Query, Range};
use crate::worksheet::ExampleKind;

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

fn words_in(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(letters)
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
        if !seen.insert((papers[f.paper].label.as_str(), letters(&f.text))) {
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
        .map(|f| (papers[f.paper].label.as_str(), letters(&f.text)))
        .collect();
    found.retain(|f| {
        let label = papers[f.paper].label.as_str();
        let text = letters(&f.text);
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
