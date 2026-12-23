//! A paper's stored paragraphs read as its questions and passages. PDF papers are already
//! rebuilt ([`crate::materials::exam`]); Word papers are one paragraph each, often without
//! question numbers and with the options apart.

use std::sync::LazyLock;

use regex::Regex;

use super::sentences::gaps;
use crate::lesson_text::Paragraph;
use crate::materials::exam::{self, PageLines};
use crate::text::collapse_ws;

/// A question is at most this long; anything longer was read wrongly.
const MAX_QUESTION_CHARS: usize = 1_500;
/// Text this long before options is a passage, not a stem.
const MAX_STEM_CHARS: usize = 400;

/// Up to (L): 篇章結構 and option banks go past (E).
static OPTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[(（]\s*([A-L])\s*[)）]").unwrap());
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\d{1,3}\s*[.．、]\s*").unwrap());
static ANSWERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*[【\[（(]?\s*(?:參考答案|解答)").unwrap());
static ENGLISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:[A-Za-z']{2,}[,;]?\s+){3}[A-Za-z']{2,}").unwrap());

/// A question or a passage of a paper. Texts keep their runs of spaces: a gap may be one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unit {
    /// Stem and options, without the question number.
    Question {
        text: String,
        no: Option<u32>,
        /// Its stem is a passage sentence with a gap, put there by [`fill_cloze`].
        cloze: bool,
    },
    /// `range`: the numbers of its 題組, whose gaps it may have.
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

impl Unit {
    fn question(text: String, no: Option<u32>) -> Unit {
        Unit::Question {
            text,
            no,
            cloze: false,
        }
    }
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
            '\u{AD}' | '\u{200B}' | '\u{FEFF}' => {}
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

/// Whether `text` is one set of exactly (A)–(D) with nothing before it.
fn bare_set(text: &str) -> bool {
    stem_of(text).trim().is_empty()
        && OPTION
            .captures_iter(text)
            .map(|c| c.get(1).map_or("", |m| m.as_str()))
            .eq(["A", "B", "C", "D"])
}

/// The numbered gaps of the passages just before `end`, in order, each with its sentence.
fn gaps_before(out: &[Unit], places: &[Place], end: usize) -> Vec<(u32, Option<String>)> {
    let first = (0..end)
        .rev()
        .take_while(|&i| places[i] == places[end] && matches!(out[i], Unit::Passage { .. }))
        .last()
        .unwrap_or(end);
    let mut list: Vec<(u32, Option<String>)> = Vec::new();
    for unit in &out[first..end] {
        if let Unit::Passage { text, range } = unit {
            for gap in gaps(text, *range) {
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
fn fill_cloze(out: &mut [Unit], places: &[Place]) {
    let is_set = |u: &Unit| matches!(u, Unit::Question { text, .. } if bare_set(text));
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
            let Unit::Question { text, no, cloze } = unit else {
                continue;
            };
            let gap = match no {
                Some(n) => gaps.iter().find(|g| g.0 == *n),
                None => (run == gaps.len()).then(|| &gaps[k]),
            };
            if let Some((n, Some(sentence))) = gap {
                *text = format!("{sentence} {}", collapse_ws(text));
                *no = Some(*n);
                *cloze = true;
            }
        }
        at += run;
    }
}

/// The questions and passages in reading order.
pub fn units(paragraphs: &[Paragraph]) -> Vec<Unit> {
    let paras = structured(paragraphs);
    let mut out: Vec<Unit> = Vec::new();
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
        let place = match p.range.or(mark) {
            Some((first, last)) => Place::Range(first, last),
            None => Place::Section(section),
        };
        if starts_with_option(&flat) {
            let finished = |t: &str| has_letter(t, "D") && has_letter(&flat, "A");
            match out.last_mut() {
                Some(Unit::Question { text: q, .. }) if open && !finished(q) => {
                    q.push(' ');
                    q.push_str(&text);
                }
                // The text before a run of options is their stem, number or not.
                // A passage with numbered gaps is left to `fill_cloze`.
                Some(Unit::Passage { text: stem, range })
                    if one_set(&paras[i..])
                        && stem.chars().count() < MAX_STEM_CHARS
                        && gaps(stem, *range).is_empty() =>
                {
                    let text = format!("{stem} {text}");
                    out.pop();
                    places.pop();
                    out.push(Unit::question(text, None));
                    open = true;
                }
                _ => {
                    out.push(Unit::question(text, None));
                    open = true;
                }
            }
        } else if let Some(no) = exam::question_no(&flat) {
            out.push(Unit::question(
                NUMBER.replace(&text, "").into_owned(),
                Some(no),
            ));
            open = true;
        } else if OPTION.is_match(&flat) {
            out.push(Unit::question(text, None));
            open = true;
        } else {
            out.push(Unit::Passage {
                text,
                range: p.range.or(mark),
            });
            open = false;
        }
        // Each pass adds at most one unit; one that joins the last adds none.
        places.resize(out.len(), place);
    }
    fill_cloze(&mut out, &places);
    out.retain(|u| match u {
        Unit::Question { text, .. } => text.chars().count() <= MAX_QUESTION_CHARS,
        Unit::Passage { .. } => true,
    });
    out
}
