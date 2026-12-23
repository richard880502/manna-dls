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
/// `__6__`: a numbered gap.
pub static LINE_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[_＿]+\s*(\d{1,3})\s*[_＿]+").unwrap());
static SPEAKER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:[A-Z][A-Za-z]{0,11}|[A-Z])\s*[:：]\s*").unwrap());
/// Where another speaker of a dialogue begins.
static TURN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s[A-Z][A-Za-z]{0,11}\s*[:：]\s").unwrap());

/// Whether a stem has a place students fill.
pub fn has_gap(text: &str) -> bool {
    BLANK_LINE.is_match(text)
}

/// The numbered gaps of a passage in order, each with its sentence when that can stand on a
/// worksheet.
pub fn gaps(text: &str) -> Vec<(u32, Option<String>)> {
    whole_sentences(text)
        .iter()
        .flat_map(|raw| {
            let sentence = one_sentence(raw);
            LINE_NUMBER
                .captures_iter(raw)
                .filter_map(|c| c[1].parse().ok())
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
    // A sentence may begin with its gap.
    let starts = |c: char| c.is_alphanumeric() || matches!(c, '"' | '“' | '\'' | '‘' | '_' | '＿');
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
pub fn sentences(text: &str) -> Vec<(String, bool)> {
    whole_sentences(text)
        .iter()
        .filter_map(|raw| {
            let text = one_sentence(raw)?;
            let blank = has_gap(&text);
            Some((text, blank))
        })
        .collect()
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
