//! A paper's stored paragraphs read as its questions and passages. PDF papers are already
//! rebuilt ([`crate::materials::exam`]); Word papers are one paragraph each, often without
//! question numbers and with the options apart.

use std::ops::RangeInclusive;
use std::sync::LazyLock;

use regex::Regex;

use super::sentences::{gaps, one_sentence, sentences, LINE_NUMBER};
use crate::lesson_text::Paragraph;
use crate::materials::exam::{self, PageLines};
use crate::text::collapse_ws;

/// A question is at most this long; anything longer was read wrongly.
const MAX_QUESTION_CHARS: usize = 1_500;
/// Text this long before options is a passage, not a stem.
const MAX_STEM_CHARS: usize = 400;

/// Up to (L): 篇章結構 and option banks go past (E).
pub(in crate::worksheet) static OPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[(（]\s*([A-L])\s*[)）]").unwrap());
static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\d{1,3}\s*[.．、]\s*").unwrap());
static ANSWERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*[【\[（(]?\s*(?:參考答案|解答)").unwrap());
static ENGLISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:[A-Za-z']{2,}[,;]?\s+){3}[A-Za-z']{2,}").unwrap());

/// What a paper is searched in: its questions, and the sentences of its passages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unit {
    /// Stem and options, without the question number.
    Question { text: String, no: Option<u32> },
    Sentence {
        text: String,
        /// It has a gap students must fill.
        blank: bool,
        /// The numbers of its 題組.
        range: Option<(u32, u32)>,
    },
}

/// A question or a passage as it is read, before the passages are cut into sentences.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    /// Stem and options, without the question number.
    Question { text: String, no: Option<u32> },
    /// `range`: the numbers of its 題組.
    Passage {
        text: String,
        range: Option<(u32, u32)>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Range(u32, u32),
    Section(usize),
}

/// A question up to its first option marker.
pub fn stem_of(text: &str) -> &str {
    OPTION.find(text).map_or(text, |m| &text[..m.start()])
}

/// The options of a bank, each without its letter.
pub fn options_of(text: &str) -> Vec<&str> {
    let marks: Vec<_> = OPTION.find_iter(text).collect();
    marks
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let end = marks.get(i + 1).map_or(text.len(), |next| next.start());
            text[m.end()..end].trim()
        })
        .collect()
}

/// The paper's letters in plain form: a PDF keeps ligatures (「ﬁrst」), soft hyphens and
/// zero-width characters, which no search would find.
fn plain_letters(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{FB00}' => out.push_str("ff"),
            '\u{FB01}' => out.push_str("fi"),
            '\u{FB02}' => out.push_str("fl"),
            '\u{FB03}' => out.push_str("ffi"),
            '\u{FB04}' => out.push_str("ffl"),
            '\u{FB05}' | '\u{FB06}' => out.push_str("st"),
            // And what Word papers have: the 「ˉ」 after each question, symbol-font spaces and
            // arrows.
            '\u{AD}' | '\u{200B}' | '\u{FEFF}' | '\u{2C9}' => {}
            '\u{F020}' => out.push(' '),
            '\u{F0E0}' => out.push('→'),
            _ => out.push(c),
        }
    }
    out
}

fn parse_range(key: &str) -> Option<(u32, u32)> {
    let (a, b) = key.split_once('-')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

struct Para {
    text: String,
    range: Option<(u32, u32)>,
    front: bool,
}

/// The paragraphs, rebuilt as an exam first when an older upload has no structure.
fn structured(paragraphs: &[Paragraph]) -> Vec<Para> {
    let plain = paragraphs.iter().all(|p| p.group.is_none() && !p.front);
    let rebuilt = plain
        .then(|| {
            let mut pages: Vec<PageLines> = Vec::new();
            for p in paragraphs {
                let page = p.page.unwrap_or(1);
                if pages.last().is_none_or(|l| l.page != page) {
                    pages.push(PageLines {
                        page,
                        lines: Vec::new(),
                    });
                }
                if let Some(last) = pages.last_mut() {
                    last.lines
                        .extend(plain_letters(&p.text).lines().map(str::to_string));
                }
            }
            exam::rebuild(&pages, true)
        })
        .flatten();
    let para = |text: &str, group: Option<&str>, front| Para {
        text: plain_letters(text).replace(['\n', '\r', '\t'], "  "),
        range: group.and_then(parse_range),
        front,
    };
    match rebuilt {
        Some(blocks) => blocks
            .iter()
            .map(|b| para(&b.text, b.group.as_deref(), b.front))
            .collect(),
        None => paragraphs
            .iter()
            .map(|p| para(&p.text, p.group.as_deref(), p.front))
            .collect(),
    }
}

fn starts_with_option(text: &str) -> bool {
    OPTION.find(text).is_some_and(|m| m.start() == 0)
}

fn has_letter(text: &str, letter: &str) -> bool {
    OPTION.captures_iter(text).any(|c| &c[1] == letter)
}

/// Whether the option paragraphs from `run` on belong to the one text before them: not when
/// they are several whole sets (the questions of a cloze passage) or a bank past (D).
fn one_set(run: &[Para]) -> bool {
    let texts: Vec<String> = run
        .iter()
        .map(|p| collapse_ws(&p.text))
        .filter(|t| !t.is_empty())
        .take_while(|t| starts_with_option(t))
        .collect();
    let whole = texts
        .iter()
        .filter(|t| has_letter(t, "A") && has_letter(t, "D"))
        .count();
    let bank = texts
        .iter()
        .any(|t| OPTION.captures_iter(t).any(|c| &c[1] > "D"));
    whole < 2 && !bank
}

/// Whether a passage has gaps: kept lines, or its 題組's numbers standing alone.
fn has_numbered_gaps(text: &str, range: Option<(u32, u32)>) -> bool {
    !gaps(text).is_empty()
        || range.is_some_and(|(a, b)| {
            b.saturating_sub(a) <= 50 && !gap_spots(&[text], a..=b).is_empty()
        })
}

/// Whether `text` is one set of exactly (A)–(D) with nothing before it.
fn bare_set(text: &str) -> bool {
    stem_of(text).trim().is_empty()
        && OPTION
            .captures_iter(text)
            .map(|c| c.get(1).map_or("", |m| m.as_str()))
            .eq(["A", "B", "C", "D"])
}

/// 「6 people」, 「6 years」: probably a count, not a gap.
fn counts(word: &str) -> bool {
    matches!(word, "people" | "men" | "women" | "children")
        || word.len() > 3 && word.ends_with('s') && !word.ends_with("ss")
}

/// Whether the digits at `from..to` can be a gap whose line was lost: a number by itself, not
/// part of 「6:30」, 「3.5」, 「12th」, 「$30」 or 「30%」.
fn stands_alone(text: &str, from: usize, to: usize) -> bool {
    let led = text[..from]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || "\"“'‘(（[".contains(c));
    let mut after = text[to..].chars();
    let followed = match after.next() {
        None => true,
        Some(c) if c.is_whitespace() => true,
        Some(c) => {
            ",.;:!?)）]\"”'’".contains(c) && !after.next().is_some_and(|d| d.is_ascii_digit())
        }
    };
    led && followed
}

/// A place in the passages of one 題組: which passage, and the bytes it covers.
#[derive(Debug, Clone, Copy)]
struct Spot {
    passage: usize,
    from: usize,
    to: usize,
}

impl Spot {
    fn at(&self) -> (usize, usize) {
        (self.passage, self.from)
    }
}

/// Where each gap of a cloze 題組 stands, in order: its `__n__` when the file kept the line,
/// else a bare number, so chosen that they come in ascending order. The bare ones count only
/// when at least half of the numbers are found.
fn gap_spots(passages: &[&str], numbers: RangeInclusive<u32>) -> Vec<(u32, Spot)> {
    let mut lines: Vec<(u32, Spot)> = Vec::new();
    let mut bare: Vec<(u32, Spot, bool)> = Vec::new();
    for (passage, text) in passages.iter().enumerate() {
        for c in LINE_NUMBER.captures_iter(text) {
            let (Some(all), Some(Ok(n))) = (c.get(0), c.get(1).map(|d| d.as_str().parse())) else {
                continue;
            };
            let spot = Spot {
                passage,
                from: all.start(),
                to: all.end(),
            };
            lines.push((n, spot));
        }
        for d in DIGITS.find_iter(text) {
            let Ok(n) = d.as_str().parse() else {
                continue;
            };
            if stands_alone(text, d.start(), d.end()) {
                let next = text[d.end()..].split_whitespace().next();
                let counted = next.is_some_and(|w| {
                    counts(w.trim_end_matches(|c: char| !c.is_ascii_alphabetic()))
                });
                let spot = Spot {
                    passage,
                    from: d.start(),
                    to: d.end(),
                };
                bare.push((n, spot, counted));
            }
        }
    }
    let line_of = |n| lines.iter().find(|l| l.0 == n).map(|l| l.1);
    let bare_of = |n| bare.iter().filter(move |b| b.0 == n);
    // From the last number back: the latest place each can take and leave room for the rest.
    let mut latest = Vec::new();
    let mut bound = (usize::MAX, 0);
    for n in numbers.clone().rev() {
        let spot = line_of(n).or_else(|| bare_of(n).rev().map(|b| b.1).find(|s| s.at() < bound));
        bound = spot.map_or(bound, |s| s.at());
        latest.push(spot);
    }
    let mut out = Vec::new();
    let mut from = (0, 0);
    for (n, latest) in numbers.clone().zip(latest.into_iter().rev()) {
        let Some(latest) = latest else {
            continue;
        };
        let spot = line_of(n).unwrap_or_else(|| {
            let fits = |b: &&(u32, Spot, bool)| b.1.at() >= from && b.1.at() <= latest.at();
            bare_of(n)
                .filter(fits)
                .find(|b| !b.2)
                .or_else(|| bare_of(n).find(fits))
                .map_or(latest, |b| b.1)
        });
        from = (spot.passage, spot.to);
        out.push((n, spot));
    }
    let count = numbers.count();
    if out.len() < count.div_ceil(2).max(2).min(count) {
        out.retain(|(n, _)| line_of(*n).is_some());
    }
    out
}

/// Writes the gaps of each cloze 題組 (its questions have no stems) into its passages as
/// `__n__`, so a PDF that lost the lines reads like the Word copy. Where the options are
/// sentences (篇章結構) a gap stands for a whole sentence, and goes.
fn mark_gaps(out: &mut [Piece], places: &[Place]) {
    let mut ranges: Vec<(u32, u32)> = places
        .iter()
        .filter_map(|p| match p {
            Place::Range(a, b) => Some((*a, *b)),
            Place::Section(_) => None,
        })
        .collect();
    ranges.dedup();
    for (first, last) in ranges {
        let here: Vec<usize> = (0..out.len())
            .filter(|&i| places[i] == Place::Range(first, last))
            .collect();
        let questions: Vec<&str> = here
            .iter()
            .filter_map(|&i| match &out[i] {
                Piece::Question { text, .. } => Some(text.as_str()),
                Piece::Passage { .. } => None,
            })
            .collect();
        let has_stem = |t: &&str| !stem_of(t).trim().is_empty();
        if questions.is_empty() || questions.iter().any(has_stem) || last - first > 50 {
            continue;
        }
        let options: Vec<&str> = questions.iter().flat_map(|t| options_of(t)).collect();
        let sentences = options.iter().filter(|o| one_sentence(o).is_some()).count();
        let whole_sentences = sentences * 2 >= options.len();
        let passages: Vec<(usize, &str)> = here
            .iter()
            .filter_map(|&i| match &out[i] {
                Piece::Passage { text, .. } => Some((i, text.as_str())),
                Piece::Question { .. } => None,
            })
            .collect();
        let texts: Vec<&str> = passages.iter().map(|p| p.1).collect();
        let edits: Vec<(usize, u32, Spot)> = gap_spots(&texts, first..=last)
            .into_iter()
            .map(|(n, spot)| (passages[spot.passage].0, n, spot))
            .collect();
        for (i, n, spot) in edits.into_iter().rev() {
            if let Piece::Passage { text, .. } = &mut out[i] {
                let gap = if whole_sentences {
                    String::new()
                } else {
                    format!("__{n}__")
                };
                // The space a lost line leaves before a comma or a full stop goes with it.
                let rest = text[spot.to..].trim_start();
                let to = if rest.starts_with([',', '.', ';', ':', '!', '?']) {
                    text.len() - rest.len()
                } else {
                    spot.to
                };
                text.replace_range(spot.from..to, &gap);
            }
        }
    }
}

/// The numbered gaps of the passages just before `end`, in order, each with its sentence.
fn gaps_before(out: &[Piece], places: &[Place], end: usize) -> Vec<(u32, Option<String>)> {
    let first = (0..end)
        .rev()
        .take_while(|&i| places[i] == places[end] && matches!(out[i], Piece::Passage { .. }))
        .last()
        .unwrap_or(end);
    let mut list: Vec<(u32, Option<String>)> = Vec::new();
    for unit in &out[first..end] {
        if let Piece::Passage { text, .. } = unit {
            for gap in gaps(text) {
                if !list.iter().any(|g| g.0 == gap.0) {
                    list.push(gap);
                }
            }
        }
    }
    list
}

/// A cloze question shows only its options: each gets the passage sentence with its gap as its
/// stem. A set without a number takes the gap in the same position, when there are as many
/// sets as gaps. What cannot be decided stays as it is.
fn fill_cloze(out: &mut [Piece], places: &[Place]) {
    let is_set = |u: &Piece| matches!(u, Piece::Question { text, .. } if bare_set(text));
    let mut at = 0;
    while at < out.len() {
        let run = (at..out.len())
            .take_while(|&i| places[i] == places[at] && is_set(&out[i]))
            .count();
        if run == 0 {
            at += 1;
            continue;
        }
        let gaps = gaps_before(out, places, at);
        for (k, unit) in out[at..at + run].iter_mut().enumerate() {
            let Piece::Question { text, no } = unit else {
                continue;
            };
            let gap = match no {
                Some(n) => gaps.iter().find(|g| g.0 == *n),
                None => (run == gaps.len()).then(|| &gaps[k]),
            };
            if let Some((n, Some(sentence))) = gap {
                *text = format!("{sentence} {}", collapse_ws(text));
                *no = Some(*n);
            }
        }
        at += run;
    }
}

/// The questions and sentences in reading order.
pub fn units(paragraphs: &[Paragraph]) -> Vec<Unit> {
    pieces(paragraphs)
        .into_iter()
        .flat_map(|piece| match piece {
            Piece::Question { text, no } if text.chars().count() <= MAX_QUESTION_CHARS => {
                vec![Unit::Question { text, no }]
            }
            Piece::Question { .. } => Vec::new(),
            Piece::Passage { text, range } => sentences(&text)
                .into_iter()
                .map(|(text, blank)| Unit::Sentence { text, blank, range })
                .collect(),
        })
        .collect()
}

/// The questions and passages in reading order.
fn pieces(paragraphs: &[Paragraph]) -> Vec<Piece> {
    let paras = structured(paragraphs);
    let mut out: Vec<Piece> = Vec::new();
    let mut mark = None;
    // Where each unit stands: its 題組, else the stretch since the last mark or heading.
    let mut places: Vec<Place> = Vec::new();
    let mut section = 0;
    // Whether the last unit is a question that options may still join.
    let mut open = false;
    for (i, p) in paras.iter().enumerate() {
        let flat = collapse_ws(&p.text);
        if flat.is_empty() || p.front {
            open = false;
            continue;
        }
        if let Some(range) = exam::group_range(&flat) {
            mark = Some(range);
            section += 1;
            open = false;
            continue;
        }
        if exam::is_heading_or_note(&flat) {
            mark = None;
            section += 1;
            open = false;
            continue;
        }
        if ANSWERS.is_match(&flat) {
            if !paras[i + 1..].iter().any(|p| ENGLISH.is_match(&p.text)) {
                break;
            }
            open = false;
            continue;
        }
        let text = p.text.trim().to_string();
        // A question numbered outside the 題組 has left it.
        if exam::question_no(&flat).is_some_and(|n| mark.is_some_and(|(a, b)| n < a || n > b)) {
            mark = None;
        }
        let place = match p.range.or(mark) {
            Some((first, last)) => Place::Range(first, last),
            None => Place::Section(section),
        };
        if starts_with_option(&flat) {
            let finished = |t: &str| has_letter(t, "D") && has_letter(&flat, "A");
            match out.last_mut() {
                Some(Piece::Question { text: q, .. }) if open && !finished(q) => {
                    q.push(' ');
                    q.push_str(&text);
                }
                // The text before a run of options is their stem, number or not.
                // A passage with numbered gaps is left to `fill_cloze`.
                Some(Piece::Passage { text: stem, range })
                    if one_set(&paras[i..])
                        && stem.chars().count() < MAX_STEM_CHARS
                        && !has_numbered_gaps(stem, *range) =>
                {
                    let text = format!("{stem} {text}");
                    out.pop();
                    places.pop();
                    out.push(Piece::Question { text, no: None });
                    open = true;
                }
                _ => {
                    out.push(Piece::Question { text, no: None });
                    open = true;
                }
            }
        } else if let Some(no) = exam::question_no(&flat) {
            out.push(Piece::Question {
                text: NUMBER.replace(&text, "").into_owned(),
                no: Some(no),
            });
            open = true;
        } else if OPTION.is_match(&flat) {
            out.push(Piece::Question { text, no: None });
            open = true;
        } else {
            out.push(Piece::Passage {
                text,
                range: p.range.or(mark),
            });
            open = false;
        }
        // Each pass adds at most one unit; one that joins the last adds none.
        places.resize(out.len(), place);
    }
    mark_gaps(&mut out, &places);
    fill_cloze(&mut out, &places);
    out
}
