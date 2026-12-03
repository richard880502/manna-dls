//! A PDF draft is read by OCR first (docs/API.md「初稿檢核」): OCR's layout labels decide the
//! reading order and the structure (headings, lists, table rows, pages: [`super::draft_blocks`]),
//! and the PDF's own text layer, read again from the stored file, says which characters are
//! there. The text layer of a worksheet made in Word or Canva often has every character right and
//! the order wrong (text boxes, tables, words glued where lines met), so it never decides the
//! order. The two are compared in code, without a model:
//!
//! * **Corrections** ([`correct`]): only tokens of a known shape, and only towards a spelling the
//!   text layer has. A link or e-mail address a small edit away; a number that differs only by
//!   OCR's look-alike letters (O for 0, l or I for 1) or its dash; an English word of at least
//!   [`MIN_WORD`] letters one letter away. A token the text layer has as it is stays, and so does
//!   one with more than one candidate. Passages of the text layer are never taken: they are glued
//!   and out of order.
//! * **Coverage** ([`coverage`]): how much of the text layer is found in everything OCR read
//!   (page headers and footers too), on letters and digits only. Whitespace, punctuation, bullets
//!   and answer lines (「____」 「……」) are left out, so a word glued across lines ("thepets") is
//!   found in OCR's "the pets"; Chinese and Japanese are counted character by character. Below
//!   [`PARTIAL_BELOW`] the review says something may be missing; below [`FALLBACK_BELOW`] OCR read
//!   something else (a failed page, an answer cut short) and the draft is cut from the text layer
//!   instead, which the review says too.
//!
//! A text layer that is missing or whose characters look broken (`ocr::poor_text`, e.g. a
//! scan) is no reference: OCR is used as it is.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::draft_blocks::Piece;
use crate::materials::extract::PdfLayer;
use crate::materials::ocr::html::OcrPage;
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
/// English words shorter than this are never corrected: one letter away is another real word.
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
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z]+").unwrap());

const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', ')', ']', '}', '\'', '"'];
const SEPARATORS: &[char] = &['.', ',', ':', '/', '~', '～', '-', '–', '—'];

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
    numbers: HashSet<String>,
    links: HashSet<String>,
}

impl Reference {
    pub(crate) fn new(text: &str) -> Self {
        let normal: String = text.nfkc().collect();
        let (runs, wide) = letters(&normal);
        Self {
            compact: normal.split_whitespace().collect(),
            stream: runs.concat(),
            runs: counts(runs.into_iter().filter(|r| r.chars().count() >= 2)),
            wide: counts(wide),
            words: WORD
                .find_iter(&normal)
                .map(|m| m.as_str())
                .filter(|w| w.len() >= MIN_WORD)
                .fold(HashMap::new(), |mut words, word| {
                    let spellings: &mut Vec<String> =
                        words.entry(word.to_ascii_lowercase()).or_default();
                    if !spellings.iter().any(|s| s == word) {
                        spellings.push(word.to_string());
                    }
                    words
                }),
            numbers: NUMBER
                .find_iter(&normal)
                .map(|m| m.as_str().to_string())
                .collect(),
            links: LINK
                .find_iter(&normal)
                .map(|m| m.as_str().trim_end_matches(TRAILING).to_string())
                .collect(),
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

/// The percentage of the text layer's letters and digits found in `read` (floor). `None` when
/// the text layer has fewer than [`MIN_REFERENCE_CHARS`] of them.
pub(crate) fn coverage(reference: &Reference, read: &str) -> Option<u8> {
    let total = reference.weight();
    if total < MIN_REFERENCE_CHARS {
        return None;
    }
    let (runs, wide) = letters(read);
    let stream = runs.concat();
    let wide = counts(wide);
    let found_runs: usize = reference
        .runs
        .iter()
        .map(|(run, n)| (*n).min(stream.matches(run.as_str()).count()) * run.chars().count())
        .sum();
    let found_wide: usize = reference
        .wide
        .iter()
        .map(|(c, n)| (*n).min(wide.get(c).copied().unwrap_or(0)))
        .sum();
    Some(((found_runs + found_wide) * 100 / total) as u8)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (diagonal + usize::from(ca != *cb))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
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
/// else the first with its initial in `found`'s case (「Ideol」 at a sentence start → 「Ideal」).
fn spelling(found: &str, spellings: &[String]) -> String {
    let upper = found.starts_with(|c: char| c.is_ascii_uppercase());
    if let Some(same) = spellings
        .iter()
        .find(|s| s.starts_with(|c: char| c.is_ascii_uppercase()) == upper)
    {
        return same.clone();
    }
    let word = &spellings[0];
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

/// OCR's text with the conservative corrections of the module documentation.
pub(crate) fn correct(text: &str, reference: &Reference) -> String {
    let linked = replace(text, &LINK, |found, _, _| {
        let core = found.trim_end_matches(TRAILING);
        if core.is_empty() || reference.compact.contains(core) {
            return None;
        }
        let limit = if core.chars().count() >= 12 { 2 } else { 1 };
        let fixed = only(
            reference
                .links
                .iter()
                .filter(|link| levenshtein(core, link) <= limit),
        )?;
        Some(format!("{fixed}{}", &found[core.len()..]))
    });
    let numbered = replace(&linked, &NUMBERISH, |found, start, end| {
        // Inside a word it is letters, not a number.
        let letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphabetic());
        if letter(linked[..start].chars().next_back()) || letter(linked[end..].chars().next()) {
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
    replace(&numbered, &WORD, |found, _, _| {
        let lower = found.to_ascii_lowercase();
        if found.len() < MIN_WORD || reference.stream.contains(&lower) {
            return None;
        }
        let one_away = |word: &&String| {
            word.len() == lower.len()
                && word
                    .bytes()
                    .zip(lower.bytes())
                    .filter(|(a, b)| a != b)
                    .count()
                    == 1
        };
        let fixed = only(reference.words.keys().filter(one_away))?;
        Some(spelling(found, &reference.words[fixed]))
    })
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
    let read: Vec<String> = in_order(pages)
        .into_iter()
        .filter(|page| page.error.is_none())
        .flat_map(|page| &page.blocks)
        .map(|block| correct(&block.text, &reference))
        .collect();
    let coverage = coverage(&reference, &read.join("\n"));
    let pieces: Vec<Piece> = pieces
        .into_iter()
        .map(|piece| Piece {
            text: correct(&piece.text, &reference),
            ..piece
        })
        .collect();
    match coverage {
        Some(percent) if percent < FALLBACK_BELOW => DraftRead {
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
        assert_eq!(coverage(&reference, &READ.join("\n")), Some(100));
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
        assert_eq!(coverage(&reference, &READ[..12].join("\n")), Some(78));
        // Only the title and the objective: OCR read something else.
        assert_eq!(coverage(&reference, &READ[..4].join("\n")), Some(33));
        assert_eq!(coverage(&reference, ""), Some(0));
        // A repeated word counts as often as the text layer has it.
        let twice = Reference::new(&"Neighbors brought umbrellas back. ".repeat(6));
        let once = coverage(&twice, "Neighbors brought umbrellas back.").unwrap();
        assert!(once < 20, "{once}");
        // Too little text layer to say anything.
        assert_eq!(coverage(&Reference::new("Name: ____ p. 2"), "Name"), None);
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
        assert_eq!(coverage(&reference, &read), Some(100));
        let half = read.lines().take(5).collect::<Vec<_>>().join("\n");
        assert!(coverage(&reference, &half).unwrap() < FALLBACK_BELOW);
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
            // A long word one letter away, its initial in OCR's case.
            ("get up earIy?", "get up early?"),
            ("Objectlve:", "Objective:"),
            ("Ideol big", "Ideal big"),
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
            // A word two letters away, and one with two candidates (ideal / ideals is not one).
            "Ideals Idael",
            "https://other.example.net/page",
            "第 2 頁：學習單",
        ];
        for read in kept {
            assert_eq!(correct(read, &reference), read, "{read}");
        }
        let two = Reference::new("They watch the lines and the lanes every morning.");
        assert_eq!(correct("the lones", &two), "the lones");
        assert_eq!(levenshtein("kitten", "sitting"), 3);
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

    fn layer(text: &str) -> PdfLayer {
        PdfLayer {
            pages: vec![text.to_string()],
            extracted: Extracted::from_blocks(
                vec![Block {
                    text: text.to_string(),
                    page: Some(1),
                    ..Default::default()
                }],
                Some(1),
            ),
        }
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

        let little = check(
            pieces(&READ[..4]),
            &[page(&read[..4])],
            Some(&layer(&glued())),
        );
        assert_eq!(little.read_by, READ_BY_TEXT);
        assert_eq!(little.note, Some(NOTE_FALLBACK));
        assert!(little.coverage.unwrap() < FALLBACK_BELOW);
        assert_eq!(
            little.pieces,
            [Piece {
                text: glued(),
                page: Some(1),
                ..Piece::default()
            }]
        );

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
