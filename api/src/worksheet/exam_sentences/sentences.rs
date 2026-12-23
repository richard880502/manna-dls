//! The sentences of a passage or a stem that can stand on a worksheet, and their gaps.

use std::sync::LazyLock;

use regex::Regex;

use crate::text::{collapse_ws, contains_cjk};
use crate::worksheet::ai::whole_sentences;

const MAX_SENTENCE_CHARS: usize = 400;
const FEWEST_WORDS: usize = 4;

/// `____`, `__6__`, `＿＿`.
static BLANK_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[_＿]{2,}|[_＿]\s*\d{1,3}\s*[_＿]").unwrap());
/// A number set apart by runs of spaces or underscores.
static BLANK_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:[_＿]|[ \u{3000}]{2})[ \u{3000}_＿]*\d{1,3}[ \u{3000}_＿]*(?:[_＿]|[ \u{3000}]{2})",
    )
    .unwrap()
});
/// `__6__`.
static LINE_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[_＿]\s*(\d{1,3})\s*[_＿]").unwrap());
static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").unwrap());
static SPEAKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[A-Z][A-Za-z]{0,11}|[A-Z])\s*[:：]\s*").unwrap());

/// Whether a stem has a place students fill.
pub fn has_gap(text: &str) -> bool {
    BLANK_LINE.is_match(text) || BLANK_NUMBER.is_match(text)
}

/// 「6 people」, 「6 years」: a count, not a gap. When unsure it is a gap.
fn counts(word: &str) -> bool {
    matches!(word, "people" | "men" | "women" | "children")
        || word.len() > 3 && word.ends_with('s') && !word.ends_with("ss")
}

/// Whether the number at `from..to` stands by itself in running text: after a word, and before
/// a word it does not count, a punctuation mark or the end.
fn stands_alone(text: &str, from: usize, to: usize) -> bool {
    let before = &text[..from];
    let led = before.is_empty()
        || before.ends_with(char::is_whitespace)
            && before
                .trim_end()
                .ends_with(|c: char| c.is_ascii_alphabetic() || matches!(c, ',' | ';'));
    let after = &text[to..];
    let next = after.trim_start();
    let mark = |s: &str| s.starts_with([',', '.', ';', ':', '!', '?']);
    let followed = if after.is_empty() {
        true
    } else if next.len() < after.len() {
        let word: String = next.chars().take_while(char::is_ascii_alphabetic).collect();
        mark(next) || !word.is_empty() && !counts(&word)
    } else {
        // Not the point of 「3.5」.
        mark(after) && after[1..].chars().next().is_none_or(char::is_whitespace)
    };
    led && followed
}

/// The numbers of the gaps in `raw`, in order: set apart or in a line, and (with a 題組
/// `range`) its numbers standing in the running text.
fn gap_numbers(raw: &str, range: Option<(u32, u32)>) -> Vec<u32> {
    let mut found: Vec<(usize, u32)> = Vec::new();
    for m in BLANK_NUMBER.find_iter(raw) {
        if let Some(d) = DIGITS.find(m.as_str()) {
            found.extend(d.as_str().parse().map(|n| (m.start() + d.start(), n)));
        }
    }
    for c in LINE_NUMBER.captures_iter(raw) {
        if let Some(d) = c.get(1) {
            found.extend(d.as_str().parse().map(|n| (d.start(), n)));
        }
    }
    if let Some((first, last)) = range {
        for d in DIGITS.find_iter(raw) {
            let Ok(n) = d.as_str().parse::<u32>() else {
                continue;
            };
            if d.len() <= 3 && (first..=last).contains(&n) && stands_alone(raw, d.start(), d.end())
            {
                found.push((d.start(), n));
            }
        }
    }
    found.sort_unstable();
    let mut out: Vec<u32> = Vec::new();
    for (_, n) in found {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// The numbered gaps of a passage in order, each with its sentence when that can stand on a
/// worksheet.
pub fn gaps(text: &str, range: Option<(u32, u32)>) -> Vec<(u32, Option<String>)> {
    whole_sentences(text)
        .iter()
        .flat_map(|raw| {
            let sentence = one_sentence(raw);
            gap_numbers(raw, range)
                .into_iter()
                .map(move |n| (n, sentence.clone()))
        })
        .collect()
}

/// `text` without a speaker's name, or half of a pair of quotes a cut left.
fn trimmed(text: &str) -> &str {
    let mut t = SPEAKER.find(text).map_or(text, |m| &text[m.end()..]).trim();
    for (open, close) in [('"', '"'), ('“', '”')] {
        let opens = t.matches(open).count();
        let closes = t.matches(close).count();
        let lone = if open == close {
            opens % 2 == 1
        } else {
            opens != closes
        };
        if lone && t.starts_with(open) {
            t = t[open.len_utf8()..].trim_start();
        } else if lone && t.ends_with(close) {
            t = t[..t.len() - close.len_utf8()].trim_end();
        }
    }
    t
}

/// Whether `text` is one whole English sentence.
fn usable(text: &str) -> bool {
    let starts = |c: char| c.is_alphanumeric() || matches!(c, '"' | '“' | '\'' | '‘');
    let end = text.trim_end_matches(['"', '”', '\'', '’', ')']);
    !contains_cjk(text)
        && text.chars().count() <= MAX_SENTENCE_CHARS
        && text.split_whitespace().count() >= FEWEST_WORDS
        && text.starts_with(starts)
        && end.ends_with(['.', '!', '?'])
}

/// `text` as it is printed, when all of it is one usable sentence.
pub fn one_sentence(text: &str) -> Option<String> {
    let flat = collapse_ws(text);
    let text = trimmed(&flat);
    usable(text).then(|| text.to_string())
}

/// The usable sentences of `text`, each with whether it has a gap.
pub fn sentences(text: &str, range: Option<(u32, u32)>) -> Vec<(String, bool)> {
    whole_sentences(text)
        .iter()
        .filter_map(|raw| {
            let text = one_sentence(raw)?;
            // The raw text too: a gap may be nothing but spaces.
            let blank = has_gap(raw) || has_gap(&text) || !gap_numbers(raw, range).is_empty();
            Some((text, blank))
        })
        .collect()
}
