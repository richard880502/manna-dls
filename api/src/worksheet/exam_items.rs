//! The vocabulary questions of an exam paper in a material (#687): finding them, what the AI is
//! asked, and the paper read with the right answers in the gaps. Papers come as PDF or Word files
//! or pasted, so the options may stand behind the stem, below it, or two to a line.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ai::schema::{enum_of, obj};
use crate::generation::Checked;
use crate::text::{collapse_ws, contains_cjk};
use crate::worksheet::examples::exams::{options_of, stem_of, OPTION};

/// The gap of a question as it is sent and kept.
const GAP: &str = "______";
const MAX_STEM_CHARS: usize = 400;

static GAPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[_＿]{2,}").unwrap());
/// 「2.」 before a question, 「( )」 or a student's 「( C )」 before that; no 「2.5」.
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:[(（]\s*[A-E]?\s*[)）]\s*)?(\d{1,3})\s*[.．、](?:\s+|$|\D)").unwrap()
});

/// One vocabulary question of the material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordQuestion {
    /// Index of its paragraph in the slice given.
    pub paragraph: usize,
    /// The number printed before it, else its place in the list (1-based).
    pub no: u32,
    /// The stem with one gap written `______`, without number and options.
    pub stem: String,
    /// The options without their letters, in order (A), (B), ...
    pub options: Vec<String>,
}

fn gap_count(text: &str) -> usize {
    GAPS.find_iter(text).count()
}

/// A sentence with a gap to fill or the options of a question in it.
pub fn is_unfinished(sentence: &str) -> bool {
    GAPS.is_match(sentence) || OPTION.is_match(sentence)
}

fn english_word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(|c| c.is_ascii_alphabetic()))
        .count()
}

fn is_english_word(word: &str) -> bool {
    let trimmed = word.trim_matches(|c: char| ",;".contains(c));
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphabetic() || matches!(c, '\'' | '-' | '’'))
        && trimmed.chars().any(|c| c.is_ascii_alphabetic())
}

fn valid_option(text: &str) -> bool {
    if text.is_empty() || contains_cjk(text) || text.contains(['_', '＿']) {
        return false;
    }
    if text.ends_with(['.', '!', '?', '。', '！', '？']) {
        return false;
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    (1..=4).contains(&words.len()) && words.iter().all(|w| is_english_word(w))
}

fn option_letters(text: &str) -> Vec<char> {
    OPTION
        .captures_iter(text)
        .filter_map(|c| c.get(1).and_then(|m| m.as_str().chars().next()))
        .collect()
}

/// Validate a stem and an options text; return the normalised question parts.
fn build(stem_raw: &str, options_raw: &str) -> Option<(String, Vec<String>)> {
    let stem = GAPS.replace_all(&collapse_ws(stem_raw), GAP).into_owned();
    if stem.chars().count() > MAX_STEM_CHARS || contains_cjk(&stem) {
        return None;
    }
    if gap_count(&stem) != 1 || english_word_count(&stem) < 4 {
        return None;
    }
    let letters = option_letters(options_raw);
    if !(3..=5).contains(&letters.len()) {
        return None;
    }
    let expected: Vec<char> = (0..letters.len())
        .map(|i| (b'A' + i as u8) as char)
        .collect();
    if letters != expected {
        return None;
    }
    let options: Vec<String> = options_of(options_raw)
        .iter()
        .map(|o| collapse_ws(o))
        .collect();
    if options.len() != letters.len() || !options.iter().all(|o| valid_option(o)) {
        return None;
    }
    Some((stem, options))
}

/// 「(C) amateur (D) elementary」. With a number of its own (「11. (A) flew …」) it belongs to a
/// passage, not to the stem above.
fn is_only_options(text: &str) -> bool {
    numbered(text).0.is_none() && OPTION.is_match(text) && stem_of(text).trim().is_empty()
}

/// The printed number of a question and the text after it.
fn numbered(text: &str) -> (Option<u32>, &str) {
    let Some(no) = NUMBER.captures(text).and_then(|c| c.get(1)) else {
        return (None, text);
    };
    let rest = text[no.end()..].trim_start();
    let rest = rest.strip_prefix(['.', '．', '、']).unwrap_or(rest);
    (no.as_str().parse().ok(), rest.trim_start())
}

/// The questions printed in one paragraph: a number opens the next one only after options
/// (「He is 12. He likes …」 is one stem).
fn segments(text: &str) -> Vec<(Option<u32>, &str)> {
    let mut starts = vec![0];
    for (at, _) in text.match_indices(char::is_whitespace) {
        let from = starts[starts.len() - 1];
        if NUMBER.is_match(&text[at..]) && option_letters(&text[from..at]).len() >= 3 {
            starts.push(at);
        }
    }
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(from, to)| numbered(&text[*from..to]))
        .collect()
}

/// A stem and the options found for it so far.
struct Open {
    paragraph: usize,
    no: Option<u32>,
    stem: String,
    options: String,
}

/// Closes `open` as a question of `out` when it is one.
fn close(open: &mut Option<Open>, out: &mut Vec<WordQuestion>) {
    let Some(open) = open.take() else {
        return;
    };
    if let Some((stem, options)) = build(&open.stem, &open.options) {
        out.push(WordQuestion {
            paragraph: open.paragraph,
            no: open.no.unwrap_or(out.len() as u32 + 1),
            stem,
            options,
        });
    }
}

pub fn questions(paragraphs: &[String]) -> Vec<WordQuestion> {
    let mut out: Vec<WordQuestion> = Vec::new();
    let mut open: Option<Open> = None;
    for (paragraph, text) in paragraphs.iter().enumerate() {
        if is_only_options(text) {
            // The options go on below the stem, or below its first ones; a list of their own
            // (綜合測驗) starts at (A) again.
            let first = option_letters(text)[0];
            let next = |o: &Open| (b'A' + option_letters(&o.options).len() as u8) as char == first;
            match &mut open {
                Some(o) if next(o) => {
                    o.options.push(' ');
                    o.options.push_str(text);
                }
                _ => close(&mut open, &mut out),
            }
            continue;
        }
        for (no, segment) in segments(text) {
            close(&mut open, &mut out);
            let stem = stem_of(segment);
            open = Some(Open {
                paragraph,
                no,
                stem: stem.to_string(),
                options: segment[stem.len()..].to_string(),
            });
        }
    }
    close(&mut open, &mut out);
    out
}

pub fn answers_schema(asked: &[WordQuestion]) -> Value {
    let max_options = asked
        .iter()
        .map(|q| q.options.len())
        .max()
        .unwrap_or(4)
        .clamp(1, 5);
    let letters = &["A", "B", "C", "D", "E"][..max_options];
    let n = asked.len().max(1) as u64;
    obj(vec![(
        "answers",
        json!({
            "type": "array",
            "items": obj(vec![
                ("index", json!({"type": "integer", "minimum": 1, "maximum": n})),
                ("answer", enum_of(letters)),
            ]),
            "minItems": n,
            "maxItems": n,
        }),
    )])
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RawAnswer {
    pub index: u32,
    pub answer: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RawAnswers {
    pub answers: Vec<RawAnswer>,
}

pub fn listed(asked: &[WordQuestion]) -> String {
    asked
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let opts: Vec<String> = q
                .options
                .iter()
                .enumerate()
                .map(|(k, o)| format!("({}) {}", (b'A' + k as u8) as char, o))
                .collect();
            format!("{}. {}\n{}", i + 1, q.stem, opts.join(" "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_letter(raw: &str) -> Option<char> {
    let mut s = raw.trim();
    if s.starts_with('(') || s.starts_with('（') {
        s = s.trim_start_matches(['(', '（']);
    }
    if s.ends_with(')') || s.ends_with('）') {
        s = s.trim_end_matches([')', '）']);
    }
    let s = s.trim().trim_end_matches('.').trim();
    let mut chars = s.chars();
    let first = chars.next()?;
    if chars.next().is_some() || !first.is_ascii_alphabetic() {
        return None;
    }
    Some(first.to_ascii_uppercase())
}

pub fn evaluate(raw: &RawAnswers, asked: &[WordQuestion]) -> Checked<Vec<Option<usize>>> {
    let mut problems: Vec<String> = Vec::new();
    let mut results: Vec<Option<usize>> = Vec::with_capacity(asked.len());
    for (i, q) in asked.iter().enumerate() {
        let place = (i + 1) as u32;
        let Some(found) = raw.answers.iter().find(|a| a.index == place) else {
            problems.push(format!("第 {} 題缺少答案。", place));
            results.push(None);
            continue;
        };
        let letter = parse_letter(&found.answer);
        let idx = letter.and_then(|c| {
            let pos = (c as u8).wrapping_sub(b'A') as usize;
            (pos < q.options.len()).then_some(pos)
        });
        match idx {
            Some(pos) => results.push(Some(pos)),
            None => {
                problems.push(format!(
                    "第 {} 題的答案「{}」不是選項。",
                    place,
                    found.answer.trim()
                ));
                results.push(None);
            }
        }
    }
    let output = if results.iter().any(|r| r.is_some()) {
        Some(results)
    } else {
        None
    };
    Checked { output, problems }
}

/// A paragraph as a vocabulary worksheet reads it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reading {
    /// Same length and order as the paragraphs; "" for one left out.
    pub paragraphs: Vec<String>,
    /// The filled sentences, with the right answer, in order.
    pub solved: Vec<Solved>,
    pub unsolved: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Solved {
    pub paragraph: usize,
    pub answer: String,
    pub sentence: String,
}

/// The stem with the option in its gap; apart from the words the gap touches (「an_____ art」).
fn fill_gap(stem: &str, option: &str) -> String {
    let Some((before, after)) = stem.split_once(GAP) else {
        return tidy(stem);
    };
    let mut out = before.to_string();
    if before.ends_with(char::is_alphanumeric) {
        out.push(' ');
    }
    let mut chars = option.chars();
    match chars.next() {
        Some(first) if before.trim().is_empty() => {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
        _ => out.push_str(option),
    }
    if after.starts_with(char::is_alphanumeric) {
        out.push(' ');
    }
    out.push_str(after);
    tidy(&out)
}

fn tidy(text: &str) -> String {
    let collapsed = collapse_ws(text);
    let mut out = String::with_capacity(collapsed.len());
    let mut chars = collapsed.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ' ' && matches!(chars.peek(), Some(&p) if ".,;:!?".contains(p)) {
            continue;
        }
        out.push(c);
    }
    out
}

/// The text before its option list; `None` when it has none (one 「(A)」 in an article is no list).
fn before_options(text: &str) -> Option<String> {
    let letters = option_letters(text);
    let list = letters.windows(3).position(|w| w == ['A', 'B', 'C'])?;
    let mark = OPTION.find_iter(text).nth(list)?;
    Some(tidy(numbered(&text[..mark.start()]).1))
}

pub fn reading(
    paragraphs: &[String],
    asked: &[WordQuestion],
    answers: &[Option<usize>],
) -> Reading {
    let mut solved: Vec<Solved> = Vec::new();
    let mut unsolved = 0usize;
    let mut by_paragraph: Vec<Vec<String>> = vec![Vec::new(); paragraphs.len()];
    for (i, q) in asked.iter().enumerate() {
        let answer = answers.get(i).copied().flatten();
        match answer.filter(|&idx| idx < q.options.len()) {
            Some(idx) => {
                let sentence = fill_gap(&q.stem, &q.options[idx]);
                if q.paragraph < by_paragraph.len() {
                    by_paragraph[q.paragraph].push(sentence.clone());
                }
                solved.push(Solved {
                    paragraph: q.paragraph,
                    answer: q.options[idx].clone(),
                    sentence,
                });
            }
            None => unsolved += 1,
        }
    }
    let has_question: Vec<bool> = (0..paragraphs.len())
        .map(|p| asked.iter().any(|q| q.paragraph == p))
        .collect();
    let out_paragraphs: Vec<String> = paragraphs
        .iter()
        .enumerate()
        .map(|(i, para)| {
            if !by_paragraph[i].is_empty() {
                return by_paragraph[i].join(" ");
            }
            if has_question[i] {
                return String::new();
            }
            if is_only_options(para) {
                return String::new();
            }
            before_options(para).unwrap_or_else(|| para.clone())
        })
        .collect();
    Reading {
        paragraphs: out_paragraphs,
        solved,
        unsolved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paras(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plain_case() {
        let qs = questions(&paras(&[
            "Jane started as an ______ art designer, but now she has a professional studio of her own. (A) official (B) instant (C) amateur (D) elementary",
        ]));
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0].paragraph, 0);
        assert_eq!(qs[0].no, 1);
        assert_eq!(
            qs[0].stem,
            "Jane started as an ______ art designer, but now she has a professional studio of her own."
        );
        assert_eq!(
            qs[0].options,
            ["official", "instant", "amateur", "elementary"]
        );
    }

    #[test]
    fn options_below_the_stem_two_to_a_line_or_one() {
        for below in [
            &["(A) official (B) instant", "(C) amateur (D) elementary"][..],
            &[
                "(A) official",
                "(B) instant",
                "(C) amateur",
                "(D) elementary",
            ][..],
        ] {
            let mut texts = vec!["2. Jane started as an ______ art designer."];
            texts.extend(below);
            texts.push("3. The river is very ______ here.");
            texts.push("(A) deep (B) loud (C) early (D) ready");
            let input = paras(&texts);
            let qs = questions(&input);
            assert_eq!(qs.len(), 2, "{qs:?}");
            assert_eq!(
                qs[0].options,
                ["official", "instant", "amateur", "elementary"]
            );
            assert_eq!((qs[0].no, qs[1].no), (2, 3));
            let read = reading(&input, &qs, &[Some(2), Some(0)]);
            let left: Vec<_> = read.paragraphs.iter().filter(|p| !p.is_empty()).collect();
            assert_eq!(
                left,
                [
                    "Jane started as an amateur art designer.",
                    "The river is very deep here."
                ]
            );
        }
        // The first two behind the stem, the others below it.
        let qs = questions(&paras(&[
            "Jane started as an ______ art designer. (A) official (B) instant",
            "(C) amateur (D) elementary",
        ]));
        assert_eq!(qs[0].options.len(), 4);
    }

    #[test]
    fn numbers_and_answer_brackets_are_no_part_of_the_stem() {
        for front in ["2.", "2. ", "2．", "( ) 2. ", "( C ) 2. ", "（　）2."] {
            let text = format!(
                "{front}The ______ of the river is very deep. (A) bottom (B) top (C) side (D) end"
            );
            let qs = questions(&[text]);
            assert_eq!(qs.len(), 1, "{front}");
            assert_eq!(qs[0].no, 2);
            assert_eq!(qs[0].stem, "The ______ of the river is very deep.");
        }
        // A number inside a stem opens no question.
        let qs = questions(&paras(&[
            "My brother is 12. He is very ______ at chess. (A) good (B) loud (C) early (D) ready",
        ]));
        assert_eq!(qs[0].stem, "My brother is 12. He is very ______ at chess.");
        assert_eq!(
            numbered("2.5 million people live here."),
            (None, "2.5 million people live here.")
        );
    }

    #[test]
    fn a_gap_that_touches_a_word_is_filled_apart_from_it() {
        assert_eq!(
            fill_gap("She is an______ artist.", "amateur"),
            "She is an amateur artist."
        );
        assert_eq!(fill_gap("She felt ______ .", "proud"), "She felt proud.");
        assert_eq!(
            fill_gap("\"______,\" she said.", "yes"),
            "\"yes,\" she said."
        );
    }

    #[test]
    fn the_options_of_a_passage_are_left_out_and_one_mark_in_an_article_is_not() {
        let input = paras(&[
            "The bird __11__ over the lake and __12__ on a stone.",
            "11. (A) flew (B) swam (C) read (D) wrote",
            "12. (A) sat (B) sang (C) cooked (D) drove",
            "Which bird is in the story? (A) an owl (B) a duck (C) a crow (D) a hen",
            "Vitamin (A) is good for your eyes. Carrots have a lot of it.",
        ]);
        let qs = questions(&input);
        assert!(qs.is_empty(), "{qs:?}");
        let read = reading(&input, &qs, &[]);
        assert_eq!(read.paragraphs[0], input[0]);
        assert_eq!(read.paragraphs[1..3], ["", ""]);
        assert_eq!(read.paragraphs[3], "Which bird is in the story?");
        assert_eq!(read.paragraphs[4], input[4]);
    }

    #[test]
    fn number_in_front() {
        let qs = questions(&paras(&[
            "2. The ______ of the river is very deep. (A) bottom (B) top (C) side (D) middle",
        ]));
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0].no, 2);
        assert_eq!(qs[0].stem, "The ______ of the river is very deep.");
    }

    #[test]
    fn options_in_next_paragraph() {
        let qs = questions(&paras(&[
            "He was ______ to hear the good news.",
            "(A) excited (B) bored (C) tired (D) angry",
        ]));
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0].paragraph, 0);
        assert_eq!(qs[0].options, ["excited", "bored", "tired", "angry"]);
    }

    #[test]
    fn full_width_brackets_and_tabs() {
        let qs = questions(&paras(&[
            "She gave a ______ speech at the meeting.\t（A） short\t（B） long （C） quiet （D） loud",
        ]));
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0].options, ["short", "long", "quiet", "loud"]);
    }

    #[test]
    fn several_questions_in_one_paragraph_with_answer_brackets() {
        let qs = questions(&paras(&[
            "( A ) 1. The cat sat on the ______ mat. (A) red (B) blue (C) green ( D ) 2. He drank \
             a cup of ______ tea. (A) hot (B) cold (C) sweet (D) sour",
        ]));
        assert_eq!(qs.len(), 2, "{qs:?}");
        assert_eq!(qs[0].options, ["red", "blue", "green"]);
        assert_eq!(qs[1].stem, "He drank a cup of ______ tea.");
    }

    #[test]
    fn several_questions_in_one_paragraph() {
        let qs = questions(&paras(&[
            "1. The cat sat on the ______ mat. (A) red (B) blue (C) green (D) black 2. He drank a cup of ______ tea. (A) hot (B) cold (C) sweet (D) sour",
        ]));
        assert_eq!(qs.len(), 2);
        assert_eq!(qs[0].paragraph, 0);
        assert_eq!(qs[1].paragraph, 0);
        assert_eq!(qs[0].no, 1);
        assert_eq!(qs[1].no, 2);
        assert_eq!(qs[1].stem, "He drank a cup of ______ tea.");
    }

    #[test]
    fn passage_with_numbered_gaps_and_no_options_is_not_a_question() {
        let qs = questions(&paras(&[
            "1. The sun rose over the hills. 2. Birds sang in the trees. 3. A river flowed through the valley.",
        ]));
        assert!(qs.is_empty());
    }

    #[test]
    fn two_gaps_is_not_a_question() {
        let qs = questions(&paras(&[
            "The ______ man gave the ______ woman a flower. (A) tall (B) short (C) kind (D) old",
        ]));
        assert!(qs.is_empty());
    }

    #[test]
    fn reading_question_without_gap_is_not_a_question() {
        let qs = questions(&paras(&[
            "Which sentence is true about the story? (A) It is long (B) It is short (C) It is funny (D) It is sad",
        ]));
        assert!(qs.is_empty());
    }

    #[test]
    fn option_bank_of_ten_is_not_a_question() {
        let qs = questions(&paras(&[
            "Choose the right word. (A) apple (B) banana (C) cherry (D) grape (E) lemon (F) mango (G) peach (H) pear (I) plum (J) melon",
        ]));
        assert!(qs.is_empty());
    }

    #[test]
    fn gap_at_start() {
        let qs = questions(&paras(&[
            "______ is the capital of France. (A) Paris (B) London (C) Rome (D) Berlin",
        ]));
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0].stem, "______ is the capital of France.");
        let reading = reading(
            &paras(&["______ is the capital of France. (A) Paris (B) London (C) Rome (D) Berlin"]),
            &qs,
            &[Some(0)],
        );
        assert_eq!(
            reading.solved[0].sentence,
            "Paris is the capital of France."
        );
    }

    #[test]
    fn answer_letter_variants() {
        let qs = questions(&paras(&[
            "Jane started as an ______ art designer. (A) official (B) instant (C) amateur (D) elementary",
            "The ______ of the river is very deep. (A) bottom (B) top (C) side (D) middle",
            "He was ______ to hear the good news. (A) excited (B) bored (C) tired (D) angry",
        ]));
        let raw = RawAnswers {
            answers: vec![
                RawAnswer {
                    index: 1,
                    answer: "(c)".into(),
                },
                RawAnswer {
                    index: 2,
                    answer: "B.".into(),
                },
                RawAnswer {
                    index: 3,
                    answer: " a ".into(),
                },
            ],
        };
        let checked = evaluate(&raw, &qs);
        assert!(checked.problems.is_empty());
        assert_eq!(checked.output, Some(vec![Some(2), Some(1), Some(0)]));
    }

    #[test]
    fn missing_answers() {
        let qs = questions(&paras(&[
            "Jane started as an ______ art designer. (A) official (B) instant (C) amateur (D) elementary",
            "The ______ of the river is very deep. (A) bottom (B) top (C) side (D) middle",
        ]));
        let raw = RawAnswers {
            answers: vec![RawAnswer {
                index: 1,
                answer: "Z".into(),
            }],
        };
        let checked = evaluate(&raw, &qs);
        assert_eq!(checked.output, None);
        assert_eq!(checked.problems.len(), 2);
        assert!(checked.problems[0].contains('第'));
    }

    #[test]
    fn listed_and_schema() {
        let qs = questions(&paras(&[
            "Jane started as an ______ art designer. (A) official (B) instant (C) amateur (D) elementary",
        ]));
        assert_eq!(
            listed(&qs),
            "1. Jane started as an ______ art designer.\n(A) official (B) instant (C) amateur (D) elementary"
        );
        let schema = answers_schema(&qs);
        assert_eq!(
            schema["properties"]["answers"]["items"]["properties"]["index"]["maximum"],
            1
        );
    }

    #[test]
    fn unchanged_ordinary_article() {
        let input = paras(&["The sun rose over the hills. Birds sang in the trees."]);
        let reading = reading(&input, &[], &[]);
        assert_eq!(reading.paragraphs, input);
        assert!(reading.solved.is_empty());
        assert_eq!(reading.unsolved, 0);
    }

    #[test]
    fn reading_of_a_mix() {
        let input = paras(&[
            "Jane started as an ______ art designer. (A) official (B) instant (C) amateur (D) elementary",
            "(A) official (B) instant (C) amateur (D) elementary",
            "The sun rose over the hills.",
            "He was ______ to hear the good news. (A) excited (B) bored (C) tired (D) angry",
        ]);
        let qs = questions(&input);
        assert_eq!(qs.len(), 2);
        let reading = reading(&input, &qs, &[Some(2), None]);
        assert_eq!(reading.paragraphs.len(), 4);
        assert_eq!(
            reading.paragraphs[0],
            "Jane started as an amateur art designer."
        );
        assert_eq!(reading.paragraphs[1], "");
        assert_eq!(reading.paragraphs[2], "The sun rose over the hills.");
        assert_eq!(reading.paragraphs[3], "");
        assert_eq!(reading.solved.len(), 1);
        assert_eq!(reading.solved[0].answer, "amateur");
        assert_eq!(reading.unsolved, 1);
    }
}
