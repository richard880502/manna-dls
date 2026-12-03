//! A PDF draft is read by OCR first (docs/API.md「初稿檢核」): OCR's layout labels decide the
//! reading order and the structure (headings, lists, table rows, pages: [`super::draft_blocks`]),
//! and the PDF's own text layer, read again from the stored file, says which characters are
//! there. The text layer of a worksheet made in Word or Canva often has every character right and
//! the order wrong (text boxes, tables, words glued where lines met), so it never decides the
//! order. The two are compared in code, without a model:
//!
//! * **Corrections** ([`correct`]): only OCR's own confusions of letters that look alike
//!   ([`shape`]: l I 1 i |, O o 0, rn m, cl d, vv w), and only towards a spelling the text layer
//!   has. A link or e-mail address that differs only by them; a number that differs only by them
//!   or its dash; an English word of at least [`MIN_WORD`] letters that differs only by them and
//!   whose neighbour in OCR's text is its neighbour in the text layer too (a word OCR read from a
//!   picture is not in the text layer: 「horse」 never becomes the layer's 「house」). Never another
//!   letter or digit, never a word inside a link. A token the text layer has as it is stays, and
//!   so does one with more than one candidate. Passages of the text layer are never taken: they
//!   are glued and out of order.
//! * **Coverage** ([`coverage`]): how much of the text layer is found in everything OCR read
//!   (page headers and footers too), on letters and digits only. Whitespace, punctuation, bullets
//!   and answer lines (「____」 「……」) are left out, so a word glued across lines ("thepets") is
//!   found in OCR's "the pets"; Chinese and Japanese are counted character by character. Below
//!   [`PARTIAL_BELOW`] the review says something may be missing; below [`FALLBACK_BELOW`] OCR read
//!   something else (a failed page, an answer cut short) and the draft is cut from the text layer
//!   instead, which the review says too. Not when the text layer has lost its lines
//!   (`ocr::unbroken_text`: cut from it, the draft would be one block again) or has its text
//!   twice (shadow text drawn twice: its every word is in OCR's text, only half as often,
//!   [`Coverage::distinct`]): then OCR's reading stays and the review says something may be
//!   missing.
//!
//! A text layer that is missing or whose characters look broken (`ocr::poor_text`, e.g. a
//! scan) is no reference: OCR is used as it is.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use aho_corasick::AhoCorasick;
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::draft_blocks::Piece;
use crate::materials::extract::PdfLayer;
use crate::materials::ocr::html::{OcrPage, SKIPPED_LABELS};
use crate::materials::ocr::job::in_order;

/// Below this percentage of the text layer found in what OCR read, the review says Manna may have
/// missed some text. A born-digital page rendered for OCR is read almost character for character;
/// what corrections leave (a misread short word, a symbol) costs a few percent. Missing more than
/// a tenth means a text box, a passage or a page was not read.
pub const PARTIAL_BELOW: u8 = 90;
/// Below this percentage OCR read something else than the file holds (a page that failed, an
/// answer cut short, a page read as a picture): the draft is cut from the text layer.
pub const FALLBACK_BELOW: u8 = 60;
/// Letters and digits the text layer needs before coverage means anything.
pub const MIN_REFERENCE_CHARS: usize = 100;
/// English words shorter than this are never corrected: a look-alike letter away is too often
/// another real word.
pub const MIN_WORD: usize = 5;

pub const READ_BY_OCR: &str = "ocr";
pub const READ_BY_TEXT: &str = "text";
/// `draft_reviews.read_note`: OCR was used and may have missed some text.
pub const NOTE_PARTIAL: &str = "ocr_partial";
/// `draft_reviews.read_note`: OCR read too little of the file; the text layer was used.
pub const NOTE_FALLBACK: &str = "text_fallback";

/// What the review says for a `read_note`.
pub fn notice(note: &str) -> Option<&'static str> {
    match note {
        NOTE_PARTIAL => Some("Manna 讀這份檔案時可能漏了一些文字，請對照原檔檢查。"),
        NOTE_FALLBACK => Some(
            "文字辨識讀到的內容和檔案裡的文字差很多，這次改用檔案裡的文字分區塊，順序可能和原檔不同，請對照原檔檢查。",
        ),
        _ => None,
    }
}

/// Chinese, Japanese and Korean letters: compared one by one.
fn is_wide(c: char) -> bool {
    crate::text::is_cjk(c)
        || matches!(c as u32, 0x3040..=0x30FF | 0x3100..=0x312F | 0xAC00..=0xD7AF)
}

/// Runs of letters and digits (lower-case, NFKC: full-width forms and ligatures as plain
/// letters), and the wide letters, of a text. Everything else separates runs, and so does a
/// capital after a small letter or a change between letters and digits: where the text layer
/// glued two pieces of the page that are not neighbours in reading order ("p.18~19Learn"), the
/// second one usually starts that way.
fn letters(text: &str) -> (Vec<String>, Vec<char>) {
    let mut runs = Vec::new();
    let mut wide = Vec::new();
    let mut run = String::new();
    let mut last: Option<char> = None;
    for c in text.nfkc() {
        let glued = last.is_some_and(|last| {
            (last.is_lowercase() && c.is_uppercase()) || last.is_numeric() != c.is_numeric()
        });
        if is_wide(c) || !c.is_alphanumeric() || glued {
            if !run.is_empty() {
                runs.push(std::mem::take(&mut run));
            }
            last = None;
        }
        if is_wide(c) {
            wide.extend(c.to_lowercase());
        } else if c.is_alphanumeric() {
            run.extend(c.to_lowercase());
            last = Some(c);
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    (runs, wide)
}

fn counts<T: std::hash::Hash + Eq>(items: impl IntoIterator<Item = T>) -> HashMap<T, usize> {
    let mut out = HashMap::new();
    for item in items {
        *out.entry(item).or_insert(0) += 1;
    }
    out
}

/// A link or an e-mail address.
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:https?://|www\.)[^\s<>"'「」（）]+|[a-z0-9._%+-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)+"#,
    )
    .unwrap()
});
/// A number in the text layer: 40~41, 2026/12/03, 3.5.
static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d[\d.,:/~～\-–—]*\d").unwrap());
/// What OCR may have made of a number: digits with look-alike letters among them.
static NUMBERISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9OolI][0-9OolI.,:/~～\-–—]*").unwrap());
/// A run of ASCII letters and digits: a word, a number or a code, and a word's neighbours.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9]+").unwrap());

/// Whether a token is an English word: letters only (the text layer's words), or as OCR may have
/// read one, mostly letters with 0 for O or 1 for l among them (「0bjective」).
fn wordlike(token: &str, misread: bool) -> bool {
    let letters = token.bytes().filter(u8::is_ascii_alphabetic).count();
    if !misread {
        return letters == token.len();
    }
    token
        .bytes()
        .all(|b| b.is_ascii_alphabetic() || b == b'0' || b == b'1')
        && letters * 2 > token.len()
}

const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', ')', ']', '}', '\'', '"'];
const SEPARATORS: &[char] = &['.', ',', ':', '/', '~', '～', '-', '–', '—'];

/// Text as OCR may have misread it, for comparing: lower case, and each letter or pair of letters
/// that OCR confuses with another by its look as one of them: a stroke (l I 1 i |) as `l`, a ring
/// (O o 0) as `o`, 「rn」 as `m`, 「cl」 as `d`, 「vv」 as `w`. Two spellings with the same shape
/// differ only where OCR may have misread one for the other; any other letter or digit makes
/// another word (「horse」 and 「house」, 「unit13」 and 「unit14」).
fn shape(text: &str) -> String {
    let single: String = text
        .chars()
        .map(|c| match c {
            'l' | 'I' | '1' | 'i' | '|' => 'l',
            'O' | 'o' | '0' => 'o',
            c => c.to_ascii_lowercase(),
        })
        .collect();
    single
        .replace("rn", "m")
        .replace("cl", "d")
        .replace("vv", "w")
}

/// Adds `item` to the list under `key` unless it is there.
fn add_to(map: &mut HashMap<String, Vec<String>>, key: String, item: &str) {
    let list = map.entry(key).or_default();
    if !list.iter().any(|known| known == item) {
        list.push(item.to_string());
    }
}

/// What the text layer says is there.
pub(crate) struct Reference {
    /// NFKC, whitespace removed: a token found here is spelled as in the file.
    compact: String,
    /// Lower-case letters and digits only, run together: a word glued to another is in here.
    stream: String,
    /// Runs of letters and digits ([`letters`], two or more) and how often each occurs.
    runs: HashMap<String, usize>,
    wide: HashMap<char, usize>,
    /// English words of at least [`MIN_WORD`] letters, by their lower-case form, as written.
    words: HashMap<String, Vec<String>>,
    /// Those words' lower-case forms by their [`shape`].
    word_shapes: HashMap<String, Vec<String>>,
    numbers: HashSet<String>,
    /// Links and e-mail addresses by their [`shape`].
    links: HashMap<String, Vec<String>>,
}

impl Reference {
    pub(crate) fn new(text: &str) -> Self {
        let normal: String = text.nfkc().collect();
        let (runs, wide) = letters(&normal);
        let mut words = HashMap::new();
        let mut word_shapes = HashMap::new();
        for word in TOKEN
            .find_iter(&normal)
            .map(|m| m.as_str())
            .filter(|w| w.len() >= MIN_WORD && wordlike(w, false))
        {
            let lower = word.to_ascii_lowercase();
            add_to(&mut word_shapes, shape(&lower), &lower);
            add_to(&mut words, lower, word);
        }
        let mut links = HashMap::new();
        for link in LINK.find_iter(&normal) {
            let link = link.as_str().trim_end_matches(TRAILING);
            add_to(&mut links, shape(link), link);
        }
        Self {
            compact: normal.split_whitespace().collect(),
            stream: runs.concat(),
            runs: counts(runs.into_iter().filter(|r| r.chars().count() >= 2)),
            wide: counts(wide),
            words,
            word_shapes,
            numbers: NUMBER
                .find_iter(&normal)
                .map(|m| m.as_str().to_string())
                .collect(),
            links,
        }
    }

    fn weight(&self) -> usize {
        self.runs
            .iter()
            .map(|(run, n)| run.chars().count() * n)
            .sum::<usize>()
            + self.wide.values().sum::<usize>()
    }
}

/// How much of the text layer's letters and digits is found in what OCR read (percentages,
/// floor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Coverage {
    /// Each run of letters (each wide letter) as often as the text layer has it.
    pub percent: u8,
    /// Each one once: a text layer that has its text twice is found here in full.
    pub distinct: u8,
}

/// How much of the text layer's letters and digits is found in `read`; `None` when the text layer
/// has fewer than [`MIN_REFERENCE_CHARS`] of them. Every run of the text layer is counted in one
/// pass over `read`, as `str::matches` would count it (occurrences that do not overlap, from the
/// left).
pub(crate) fn coverage(reference: &Reference, read: &str) -> Option<Coverage> {
    let total = reference.weight();
    if total < MIN_REFERENCE_CHARS {
        return None;
    }
    let (runs, wide) = letters(read);
    let stream = runs.concat();
    let wide = counts(wide);
    let patterns: Vec<(&String, usize)> = reference.runs.iter().map(|(r, n)| (r, *n)).collect();
    // Fails only past the automaton's size limits, far beyond any text layer.
    let automaton = AhoCorasick::new(patterns.iter().map(|(run, _)| run)).ok()?;
    let mut found = vec![0usize; patterns.len()];
    let mut free_from = vec![0usize; patterns.len()];
    for m in automaton.find_overlapping_iter(&stream) {
        let k = m.pattern().as_usize();
        if m.start() >= free_from[k] {
            found[k] += 1;
            free_from[k] = m.end();
        }
    }
    let (mut counted, mut distinct, mut distinct_found) = (0, 0, 0);
    for ((run, n), found) in patterns.iter().zip(found) {
        let len = run.chars().count();
        counted += n.min(&found) * len;
        distinct += len;
        distinct_found += if found > 0 { len } else { 0 };
    }
    for (c, n) in &reference.wide {
        let found = wide.get(c).copied().unwrap_or(0);
        counted += (*n).min(found);
        distinct += 1;
        distinct_found += usize::from(found > 0);
    }
    Some(Coverage {
        percent: (counted * 100 / total) as u8,
        distinct: (distinct_found * 100 / distinct.max(1)) as u8,
    })
}

/// The only candidate, or none.
fn only<'a>(mut candidates: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let first = candidates.next()?;
    candidates.next().is_none().then_some(first)
}

/// A number as OCR may have shaped it: look-alike letters as digits, every dash as one.
fn number_shape(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'O' | 'o' => '0',
            'l' | 'I' => '1',
            '-' | '–' | '—' | '～' => '~',
            c => c,
        })
        .collect()
}

/// The text layer's spelling of a word for OCR's `found`: the one starting with the same case,
/// else the first with its initial in `found`'s case (「IdeaI」 at a sentence start → 「Ideal」).
/// An initial OCR misread says nothing about its case (「Iives」 is 「lives」): then the first.
fn spelling(found: &str, spellings: &[String]) -> String {
    let word = &spellings[0];
    if !found[..1].eq_ignore_ascii_case(&word[..1]) {
        return word.clone();
    }
    let upper = found.starts_with(|c: char| c.is_ascii_uppercase());
    if let Some(same) = spellings
        .iter()
        .find(|s| s.starts_with(|c: char| c.is_ascii_uppercase()) == upper)
    {
        return same.clone();
    }
    let initial = &word[..1];
    let initial = if upper {
        initial.to_ascii_uppercase()
    } else {
        initial.to_ascii_lowercase()
    };
    format!("{initial}{}", &word[1..])
}

/// Replaces each match of `pattern` in `text` with what `fix` makes of it (`None`: kept).
fn replace(
    text: &str,
    pattern: &Regex,
    mut fix: impl FnMut(&str, usize, usize) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in pattern.find_iter(text) {
        if let Some(fixed) = fix(m.as_str(), m.start(), m.end()) {
            out.push_str(&text[last..m.start()]);
            out.push_str(&fixed);
            last = m.end();
        }
    }
    out.push_str(&text[last..]);
    out
}

/// Where the links and e-mail addresses of a text are.
fn link_spans(text: &str) -> Vec<Range<usize>> {
    LINK.find_iter(text).map(|m| m.range()).collect()
}

fn in_link(spans: &[Range<usize>], start: usize, end: usize) -> bool {
    spans
        .iter()
        .any(|span| start < span.end && span.start < end)
}

/// OCR's text with the conservative corrections of the module documentation.
pub(crate) fn correct(text: &str, reference: &Reference) -> String {
    let linked = replace(text, &LINK, |found, _, _| {
        let core = found.trim_end_matches(TRAILING);
        if core.is_empty() || reference.compact.contains(core) {
            return None;
        }
        let fixed = only(reference.links.get(&shape(core))?.iter())?;
        Some(format!("{fixed}{}", &found[core.len()..]))
    });
    let links = link_spans(&linked);
    let numbered = replace(&linked, &NUMBERISH, |found, start, end| {
        // Inside a word it is letters, not a number; inside a link, part of the link.
        let letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphabetic());
        if letter(linked[..start].chars().next_back())
            || letter(linked[end..].chars().next())
            || in_link(&links, start, end)
        {
            return None;
        }
        let core = found.trim_end_matches(SEPARATORS);
        if core.chars().count() < 2
            || !core.chars().any(|c| c.is_ascii_digit())
            || reference.compact.contains(core)
        {
            return None;
        }
        let shape = number_shape(core);
        let fixed = only(
            reference
                .numbers
                .iter()
                .filter(|number| number_shape(number) == shape),
        )?;
        Some(format!("{fixed}{}", &found[core.len()..]))
    });
    correct_words(&numbered, reference)
}

/// The words of `text` misread by OCR, in the text layer's spelling (module documentation).
fn correct_words(text: &str, reference: &Reference) -> String {
    let links = link_spans(text);
    let tokens: Vec<regex::Match> = TOKEN.find_iter(text).collect();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (k, token) in tokens.iter().enumerate() {
        let found = token.as_str();
        if found.len() < MIN_WORD
            || !wordlike(found, true)
            || in_link(&links, token.start(), token.end())
        {
            continue;
        }
        let lower = found.to_ascii_lowercase();
        if reference.runs.contains_key(&lower) || reference.stream.contains(&lower) {
            continue;
        }
        let Some(fixed) = reference
            .word_shapes
            .get(&shape(&lower))
            .and_then(|candidates| only(candidates.iter()))
        else {
            continue;
        };
        // The word next to it must be next to it in the text layer too (glued there or not).
        let before = k
            .checked_sub(1)
            .map(|j| tokens[j].as_str().to_ascii_lowercase());
        let after = tokens.get(k + 1).map(|t| t.as_str().to_ascii_lowercase());
        let agrees = before.is_some_and(|b| reference.stream.contains(&format!("{b}{fixed}")))
            || after.is_some_and(|a| reference.stream.contains(&format!("{fixed}{a}")));
        if agrees {
            out.push_str(&text[last..token.start()]);
            out.push_str(&spelling(found, &reference.words[fixed]));
            last = token.end();
        }
    }
    out.push_str(&text[last..]);
    out
}

/// How a PDF draft was read: its pieces, and what the review and the logs say about it.
#[derive(Debug, PartialEq)]
pub(crate) struct DraftRead {
    pub pieces: Vec<Piece>,
    /// [`READ_BY_OCR`] | [`READ_BY_TEXT`]
    pub read_by: &'static str,
    /// The percentage of the text layer found in what OCR read, when it was compared.
    pub coverage: Option<u8>,
    /// [`NOTE_PARTIAL`] | [`NOTE_FALLBACK`]
    pub note: Option<&'static str>,
}

/// A draft OCR read (`pieces` from [`super::draft_blocks::ocr_pieces`] of `pages`), checked
/// against the PDF's text layer when it has a readable one.
pub(crate) fn check(pieces: Vec<Piece>, pages: &[OcrPage], layer: Option<&PdfLayer>) -> DraftRead {
    let as_read = |pieces| DraftRead {
        pieces,
        read_by: READ_BY_OCR,
        coverage: None,
        note: None,
    };
    let Some(layer) = layer.filter(|layer| layer.readable()) else {
        return as_read(pieces);
    };
    let reference = Reference::new(&layer.pages.join("\n"));
    // Every line is corrected once. Everything OCR read is the draft's lines and the blocks a
    // draft leaves out (page headers and footers).
    let pieces: Vec<Piece> = pieces
        .into_iter()
        .map(|piece| Piece {
            text: correct(&piece.text, &reference),
            ..piece
        })
        .collect();
    let left_out: Vec<String> = in_order(pages)
        .into_iter()
        .filter(|page| page.error.is_none())
        .flat_map(|page| &page.blocks)
        .filter(|block| SKIPPED_LABELS.contains(&block.label.as_str()) && !block.text.is_empty())
        .map(|block| correct(&block.text, &reference))
        .collect();
    let read: Vec<&str> = pieces
        .iter()
        .map(|piece| piece.text.as_str())
        .chain(left_out.iter().map(String::as_str))
        .collect();
    let measured = coverage(&reference, &read.join("\n"));
    let coverage = measured.map(|c| c.percent);
    // Cut from a text layer without lines, the draft would be one block again (#235); one with
    // its text twice only looks half read.
    let keep_ocr =
        layer.extracted.unbroken_text || measured.is_some_and(|c| c.distinct >= PARTIAL_BELOW);
    match coverage {
        Some(percent) if percent < FALLBACK_BELOW && !keep_ocr => DraftRead {
            pieces: layer
                .extracted
                .blocks
                .iter()
                .cloned()
                .map(Piece::from)
                .collect(),
            read_by: READ_BY_TEXT,
            coverage,
            note: Some(NOTE_FALLBACK),
        },
        Some(percent) if percent < PARTIAL_BELOW => DraftRead {
            note: Some(NOTE_PARTIAL),
            coverage,
            ..as_read(pieces)
        },
        _ => DraftRead {
            coverage,
            ..as_read(pieces)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::extract::{Block, Extracted};
    use crate::materials::ocr::html::OcrBlock;

    fn percent(reference: &Reference, read: &str) -> Option<u8> {
        coverage(reference, read).map(|c| c.percent)
    }

    /// A made-up worksheet in reading order, as OCR gives it.
    const READ: &[&str] = &[
        "Unit 2 · Owners at Home",
        "My Ideal Pet",
        "Name: ________ Class: ____ No.: ____",
        "Content Objective: I can name five pets and say what owners do at home.",
        "❶ Sentence Check — Find out who feeds the pets.",
        "Q1. Where does Ben live?",
        "Q2. Why does Kim get up early?",
        "❷ Circle, Match & Say!",
        "Pet | Place",
        "1. rabbit | a. cage",
        "2. horse | b. stable",
        "Learn and Write",
        "1. Watch the video at https://example.org/pets-video and look at the pets in it.",
        "2. Write about your ideal pet on p.40~41.",
    ];

    /// The same page as a text layer that lost its lines: drawing order, glued where lines met,
    /// bullets and answer lines as dots.
    fn glued() -> String {
        [
            "1.2.a. cage\u{2022}b. stable\u{2022}rabbit horse Pet Place Q2. Why does Kim get up early?",
            "2. Write about your ideal pet on p.40~41.Name:........Class:....No.:....",
            "Unit 2 Owners at HomeMy Ideal PetLearn and Write Sentence Check - Find out who feeds ",
            "the pets.Q1. Where does Ben live?Circle, Match & Say!\u{2022}\u{2022}\u{2022}Content ",
            "Objective: I can name five pets and say what owners do at home.1. Watch the video at ",
            "https://example.org/pets-video and look at thepets in it.",
        ]
        .concat()
    }

    #[test]
    fn a_glued_text_layer_is_all_found_in_the_text_read_in_order() {
        let reference = Reference::new(&glued());
        assert_eq!(percent(&reference, &READ.join("\n")), Some(100));
        // Letters glued across pieces that are not neighbours are cut at the capital or digit.
        let (runs, _) = letters("p.18~19Learn HomeMy thepets ﬁve ＱＵＩＺ");
        assert_eq!(
            runs,
            ["p", "18", "19", "learn", "home", "my", "thepets", "five", "quiz"]
        );
    }

    #[test]
    fn coverage_falls_with_what_ocr_left_out() {
        let reference = Reference::new(&glued());
        // The last task not read: about a fifth of the letters.
        assert_eq!(percent(&reference, &READ[..12].join("\n")), Some(78));
        // Only the title and the objective: OCR read something else.
        assert_eq!(percent(&reference, &READ[..4].join("\n")), Some(33));
        assert_eq!(percent(&reference, ""), Some(0));
        // A repeated word counts as often as the text layer has it.
        let twice = Reference::new(&"Neighbors brought umbrellas back. ".repeat(6));
        let once = percent(&twice, "Neighbors brought umbrellas back.").unwrap();
        assert!(once < 20, "{once}");
        // Too little text layer to say anything.
        assert_eq!(percent(&Reference::new("Name: ____ p. 2"), "Name"), None);
    }

    #[test]
    fn distinct_coverage_counts_each_run_once() {
        // The text layer has every line twice (shadow text): half as often, all of it once.
        let twice = Reference::new(&format!("{}\n{}", READ.join("\n"), READ.join("\n")));
        let read = coverage(&twice, &READ.join("\n")).unwrap();
        assert_eq!(read.distinct, 100);
        assert!(read.percent < FALLBACK_BELOW, "{read:?}");
        // Something else read: low both ways.
        let other = coverage(&Reference::new(&glued()), &READ[..4].join("\n")).unwrap();
        assert!(other.distinct < PARTIAL_BELOW, "{other:?}");
    }

    #[test]
    fn coverage_counts_like_str_matches() {
        let naive = |reference: &Reference, read: &str| {
            let (runs, wide) = letters(read);
            let stream = runs.concat();
            let wide = counts(wide);
            let runs: usize = reference
                .runs
                .iter()
                .map(|(run, n)| {
                    (*n).min(stream.matches(run.as_str()).count()) * run.chars().count()
                })
                .sum();
            let wide: usize = reference
                .wide
                .iter()
                .map(|(c, n)| (*n).min(wide.get(c).copied().unwrap_or(0)))
                .sum();
            ((runs + wide) * 100 / reference.weight()) as u8
        };
        let layers = [
            glued(),
            format!("{} aaaa aa aaa aaaaa 寵物寵物", glued()),
            "aa ".repeat(60) + &"寵".repeat(10),
        ];
        let reads = [
            READ.join("\n"),
            READ[..5].join(" "),
            "aaaaaaa aaa thepets 寵物".to_string(),
            "a".repeat(41),
        ];
        for layer in &layers {
            let reference = Reference::new(layer);
            for read in &reads {
                assert_eq!(
                    percent(&reference, read),
                    Some(naive(&reference, read)),
                    "{layer} / {read}"
                );
            }
        }
    }

    #[test]
    fn chinese_is_compared_character_by_character_and_punctuation_is_left_out() {
        let layer = "學習目標：我能說出五種寵物。姓名：＿＿＿＿座號：＿＿\
            一、閱讀對話，回答問題。二、聽音檔，連連看。三、寫下你的理想寵物和原因。"
            .repeat(3);
        let reference = Reference::new(&layer);
        // The same characters in another order, with other punctuation and spacing.
        let read = "姓名 ____ 座號 ____\n學習目標 我能說出五種寵物\n一 閱讀對話 回答問題\n\
            二 聽音檔 連連看\n三 寫下你的理想寵物和原因\n"
            .repeat(3);
        assert_eq!(percent(&reference, &read), Some(100));
        let half = read.lines().take(5).collect::<Vec<_>>().join("\n");
        assert!(percent(&reference, &half).unwrap() < FALLBACK_BELOW);
    }

    #[test]
    fn links_numbers_and_long_words_take_the_text_layers_spelling() {
        let reference = Reference::new(&format!(
            "{} Mail kim.lin@school.example.tw. Room 2026 Ideal about ideals. Price 3,500.",
            glued()
        ));
        let fixes = [
            // A link or an e-mail address a small edit away (trailing punctuation kept).
            (
                "Watch https://example.org/pets-vide0.",
                "Watch https://example.org/pets-video.",
            ),
            (
                "(https://exarnple.org/pets-video)",
                "(https://example.org/pets-video)",
            ),
            (
                "Mail kim.lin@schooI.example.tw",
                "Mail kim.lin@school.example.tw",
            ),
            // Look-alike letters in a number, and its dash.
            ("on p.4O~41.", "on p.40~41."),
            ("on p.40-41.", "on p.40~41."),
            ("Room 2O26", "Room 2026"),
            ("Price 3,5OO", "Price 3,500"),
            // A long word with a look-alike letter, next to the word it has in the text layer
            // (before or after it), its initial in OCR's case.
            ("get up earIy?", "get up early?"),
            ("Content Objectlve:", "Content Objective:"),
            ("Content 0bjective:", "Content Objective:"),
            ("my IdeaI pet", "my Ideal pet"),
            ("feeds the pets.", "feeds the pets."),
            ("who feecls the", "who feeds the"),
        ];
        for (read, fixed) in fixes {
            assert_eq!(correct(read, &reference), fixed, "{read}");
        }
        let kept = [
            // In the text layer as it is, also glued to another word.
            "look at the pets",
            "Q1. Where does Ben live?",
            // Short words, numbers of one digit, letters inside words, numbers it does not have.
            "Tim wark 1 Ql. COOL Hello2",
            "on p.42~43.",
            "Room 2O27",
            // Another letter than a look-alike, letters swapped, a word in the text layer.
            "Ideals Idael Ideol",
            // A look-alike away, but not next to the same word as in the text layer.
            "We eat earIy today.",
            // Words and numbers inside a link are the link's.
            "See https://example.org/Objectlve now",
            "https://other.example.net/page",
            "第 2 頁：學習單",
        ];
        for read in kept {
            assert_eq!(correct(read, &reference), read, "{read}");
        }
        let two = Reference::new("They watch the lines and the lanes every morning.");
        assert_eq!(correct("the lones", &two), "the lones");
        // Both sides are shaped alike, so 「class」 meets 「c1ass」 (and 「dass」) as 「dass」.
        assert_eq!(shape("Exarnple c1ass VVORD"), "example dass word");
        assert_eq!(shape("class"), shape("c1ass"));
    }

    #[test]
    fn words_ocr_read_from_pictures_keep_their_spelling() {
        // Real words a letter away from the text layer's words, which a picture held: never
        // "corrected" into the layer's words.
        let layer =
            "Ben lives in a small house with his family. Every morning he feeds the rabbit \
            and walks to school with his sister. Watch https://example.org/unit13 now.";
        let reference = Reference::new(layer);
        for read in [
            "The horse runs fast.",
            "A mouse in the barn.",
            "He likes apples.",
            "Beach day",
            "Then watch https://example.org/unit14 too",
            "Ben lives in a small hovse.",
        ] {
            assert_eq!(correct(read, &reference), read, "{read}");
        }
        // The same words misread by their look are still put right.
        assert_eq!(
            correct(
                "Ben Iives in a small house. Watch https://exarnple.org/unitl3 now.",
                &reference
            ),
            "Ben lives in a small house. Watch https://example.org/unit13 now."
        );
    }

    fn page(texts: &[(&str, &str)]) -> OcrPage {
        OcrPage {
            page: 1,
            blocks: texts
                .iter()
                .map(|(label, text)| OcrBlock {
                    label: label.to_string(),
                    text: text.to_string(),
                    bbox: None,
                })
                .collect(),
            pictures: 0,
            error: None,
        }
    }

    /// A one-page text layer as `extract::pdf_layer` gives it, the whole page one paragraph.
    fn layer(text: &str) -> PdfLayer {
        let mut extracted = Extracted::from_blocks(
            vec![Block {
                text: text.to_string(),
                page: Some(1),
                ..Default::default()
            }],
            Some(1),
        );
        extracted.unbroken_text = crate::materials::ocr::unbroken_text(&[text]);
        PdfLayer {
            pages: vec![text.to_string()],
            extracted,
        }
    }

    /// A longer glued text layer, with a line OCR does not read: long enough to count as one
    /// that lost its lines (`ocr::unbroken_text`).
    fn long_glued() -> String {
        format!(
            "{} Language Objective: I can say which pet I want and tell my partner why I like it.",
            glued()
        )
    }

    /// The same with its line breaks back (still in drawing order).
    fn lined() -> String {
        long_glued().replace('?', "?\n").replace('!', "!\n")
    }

    fn pieces(lines: &[&str]) -> Vec<Piece> {
        lines
            .iter()
            .map(|text| Piece {
                text: text.to_string(),
                page: Some(1),
                ..Piece::default()
            })
            .collect()
    }

    #[test]
    fn a_draft_is_kept_as_read_noted_or_cut_from_the_text_layer() {
        let read: Vec<(&str, &str)> = READ.iter().map(|text| ("Text", *text)).collect();
        let mut typo = READ.to_vec();
        typo[6] = "Q2. Why does Kim get up earIy?";
        let full = check(pieces(&typo), &[page(&read)], Some(&layer(&glued())));
        assert_eq!(full.read_by, READ_BY_OCR);
        assert_eq!(full.coverage, Some(100));
        assert_eq!(full.note, None);
        assert_eq!(full.pieces[6].text, "Q2. Why does Kim get up early?");
        assert_eq!(full.pieces[6].page, Some(1));

        let some = &read[..12];
        let partial = check(pieces(&READ[..12]), &[page(some)], Some(&layer(&glued())));
        assert_eq!(partial.read_by, READ_BY_OCR);
        assert_eq!(partial.note, Some(NOTE_PARTIAL));
        assert_eq!(partial.pieces.len(), 12);

        assert!(layer(&long_glued()).extracted.unbroken_text);
        assert!(!layer(&lined()).extracted.unbroken_text);
        let little = check(
            pieces(&READ[..4]),
            &[page(&read[..4])],
            Some(&layer(&lined())),
        );
        assert_eq!(little.read_by, READ_BY_TEXT);
        assert_eq!(little.note, Some(NOTE_FALLBACK));
        assert!(little.coverage.unwrap() < FALLBACK_BELOW);
        assert_eq!(
            little.pieces,
            [Piece {
                text: lined(),
                page: Some(1),
                ..Piece::default()
            }]
        );
        // The same, from a text layer without lines: cut from it, the draft would be one block.
        // OCR's reading stays, with the note that something may be missing.
        let unbroken = check(
            pieces(&READ[..4]),
            &[page(&read[..4])],
            Some(&layer(&long_glued())),
        );
        assert_eq!(
            (unbroken.read_by, unbroken.coverage, unbroken.note),
            (READ_BY_OCR, little.coverage, Some(NOTE_PARTIAL))
        );
        assert_eq!(unbroken.pieces, pieces(&READ[..4]));
        // A text layer with its text twice (shadow text): all of it read, half as often.
        let twice = layer(&format!("{}\n{}", READ.join("\n"), READ.join("\n")));
        let doubled = check(pieces(READ), &[page(&read)], Some(&twice));
        assert_eq!(
            (doubled.read_by, doubled.note),
            (READ_BY_OCR, Some(NOTE_PARTIAL))
        );
        assert!(doubled.coverage.unwrap() < FALLBACK_BELOW);

        // No text layer, or one whose characters are broken: OCR as it read.
        let scan = check(pieces(&READ[..4]), &[page(&read[..4])], None);
        assert_eq!(
            (scan.read_by, scan.coverage, scan.note),
            (READ_BY_OCR, None, None)
        );
        let broken = layer(&"\u{200B}x".repeat(200));
        let as_read = check(pieces(&READ[..4]), &[page(&read[..4])], Some(&broken));
        assert_eq!(as_read.coverage, None);
        assert_eq!(as_read.pieces, pieces(&READ[..4]));
        assert!(notice(NOTE_PARTIAL).unwrap().contains("可能漏了一些文字"));
        assert!(notice(NOTE_FALLBACK).unwrap().contains("檔案裡的文字"));
        assert_eq!(notice("other"), None);
    }
}
