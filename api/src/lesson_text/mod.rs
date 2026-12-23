//! Lesson text vocabulary shared by every feature that reads a lesson: paragraphs and their
//! stable ids, word counts and wrapped-text repair.

pub mod wrap;

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::text::collapse_ws;

pub const MAX_TITLE_CHARS: usize = 300;

// ---------------------------------------------------------------- material

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Paragraph {
    /// Stable across material versions while the paragraph's text is unchanged (`p3`).
    pub id: String,
    /// Position in the current material, from 1.
    pub no: i32,
    pub text: String,
    /// Page of the source document the paragraph starts on (PDFs only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<i32>,
    /// 題組 key shared by the paragraphs of one question group (exam papers only, see
    /// `materials::extract::Block::group`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Cover text of an exam paper: an unselected material (`null` selection) leaves it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub front: bool,
}

/// Whether a paragraph reads like a title or heading rather than prose: at most 12 words and
/// 80 characters, and not ending like a sentence or a line of verse (. ! ? , ; : or a closing
/// quotation mark). "The Umbrella Stand" is; "The rain is knocking on my window," is not.
pub fn is_heading_like(text: &str) -> bool {
    let t = text.trim();
    let words = t.split_whitespace().count();
    let ends_like_prose = t.chars().last().is_none_or(|c| {
        matches!(
            c,
            '.' | '!'
                | '?'
                | ','
                | ';'
                | ':'
                | '"'
                | '\u{201d}'
                | '\''
                | '\u{2019}'
                | '。'
                | '！'
                | '？'
        )
    });
    (1..=12).contains(&words) && t.chars().count() <= 80 && !ends_like_prose
}

/// Splits pasted text into paragraphs, in code (never by the model).
///
/// - With blank lines in the text, a paragraph is a run of non-blank lines (line breaks inside
///   it become spaces, as in hard-wrapped pastes).
/// - Without any, every line is a paragraph, **unless** the lines look hard-wrapped (copied out
///   of a PDF or an e-mail: long lines of similar length, most of them not ending a sentence,
///   see [`wrap::looks_hard_wrapped`]); then they are joined by the same rule the PDF reader
///   uses ([`wrap::join_wrapped`]). When in doubt every line stays a paragraph.
///
/// Blank paragraphs are skipped.
pub fn split_paragraphs(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.trim().split('\n').collect();
    let has_blank = lines.iter().any(|l| l.trim().is_empty());
    let mut out = Vec::new();
    if has_blank {
        let mut current: Vec<&str> = Vec::new();
        for line in lines {
            if line.trim().is_empty() {
                if !current.is_empty() {
                    out.push(collapse_ws(&current.join(" ")));
                    current.clear();
                }
            } else {
                current.push(line);
            }
        }
        if !current.is_empty() {
            out.push(collapse_ws(&current.join(" ")));
        }
    } else {
        let trimmed: Vec<&str> = lines.iter().map(|l| l.trim()).collect();
        if wrap::looks_hard_wrapped(&trimmed) {
            out = wrap::join_wrapped(&trimmed, true);
        } else {
            out.extend(lines.iter().map(|l| collapse_ws(l)));
        }
    }
    out.retain(|p| !p.is_empty());
    out
}

/// Gives every paragraph an id: a paragraph whose text equals one of the previous material's
/// keeps that id (each previous id is used once, first match first); the others get the next
/// `p<n>`. Returns the paragraphs and the new highest `n`.
pub fn assign_paragraph_ids(
    previous: &[Paragraph],
    previous_seq: i32,
    texts: Vec<String>,
) -> (Vec<Paragraph>, i32) {
    assign_paragraph_ids_by(previous, previous_seq, texts, str::to_string)
}

/// [`assign_paragraph_ids`] with texts equal when `same` gives the same for both.
pub fn assign_paragraph_ids_by(
    previous: &[Paragraph],
    previous_seq: i32,
    texts: Vec<String>,
    same: fn(&str) -> String,
) -> (Vec<Paragraph>, i32) {
    let keys: Vec<String> = previous.iter().map(|p| same(&p.text)).collect();
    let mut used: HashSet<&str> = HashSet::new();
    let mut seq = previous_seq;
    let paragraphs = texts
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let key = same(&text);
            let kept = previous
                .iter()
                .zip(&keys)
                .find(|(p, k)| **k == key && !used.contains(p.id.as_str()))
                .map(|(p, _)| p);
            let id = match kept {
                Some(p) => {
                    used.insert(p.id.as_str());
                    p.id.clone()
                }
                None => {
                    seq += 1;
                    format!("p{seq}")
                }
            };
            Paragraph {
                id,
                no: i as i32 + 1,
                text,
                page: None,
                group: None,
                front: false,
            }
        })
        .collect();
    (paragraphs, seq)
}

/// English words plus CJK characters: what a teacher would call the length of the text.
pub fn word_count(text: &str) -> usize {
    let mut count = 0;
    let mut in_word = false;
    for c in text.chars() {
        if crate::text::is_cjk(c) {
            count += 1;
            in_word = false;
        } else if c.is_alphanumeric() || c == '\'' || c == '’' || c == '-' {
            if !in_word && c.is_alphanumeric() {
                count += 1;
                in_word = true;
            }
        } else {
            in_word = false;
        }
    }
    count
}

/// `[P1] text` lines, the form the prompts refer to.
pub fn numbered_passage(paragraphs: &[Paragraph]) -> String {
    paragraphs
        .iter()
        .map(|p| format!("[P{}] {}", p.no, p.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveType {
    Content,
    Language,
}

impl ObjectiveType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Content => "內容目標",
            Self::Language => "語言目標",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IcapLevel {
    Passive,
    Active,
    Constructive,
    Interactive,
}

/// 資訊處理功能 (spec §2, §8): 發現／整理／分析／比較／創造資訊.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InfoFunction {
    Discover,
    Organize,
    Analyze,
    Compare,
    Create,
}

impl InfoFunction {
    /// The verb of a block title for this function (「Find」 for 發現資訊).
    pub fn verb(self) -> &'static str {
        match self {
            Self::Discover => "Find",
            Self::Organize => "Organize",
            Self::Analyze => "Analyze",
            Self::Compare => "Compare",
            Self::Create => "Create",
        }
    }
}

/// What an exit-ticket item is for (spec §2 step 7).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExitKind {
    #[default]
    Formative,
    Reflection,
    Questions,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_blank_lines_and_joins_wrapped_lines() {
        let text = "Title line\r\n\r\nFirst paragraph is\nwrapped over two lines.\n\n\n  \nSecond   paragraph.\n";
        assert_eq!(
            split_paragraphs(text),
            vec![
                "Title line",
                "First paragraph is wrapped over two lines.",
                "Second paragraph."
            ]
        );
    }

    #[test]
    fn headings_are_short_lines_that_do_not_end_like_a_sentence() {
        assert!(is_heading_like("The Umbrella Stand"));
        assert!(is_heading_like(
            "Lesson 5 A Recipe for a Delicious Friendship"
        ));
        assert!(is_heading_like("Why Bees Matter"));
        assert!(!is_heading_like("Her neighbors laughed."));
        assert!(!is_heading_like("The rain is knocking on my window,"));
        assert!(!is_heading_like("Should Schools Start Later?"));
        assert!(!is_heading_like(
            "On a rainy Monday Mrs Lin put an old bucket outside her small bookshop and filled it"
        ));
        assert!(!is_heading_like(""));
    }

    #[test]
    fn without_blank_lines_every_line_is_a_paragraph() {
        assert_eq!(
            split_paragraphs("One.\nTwo.\n Three. \n"),
            vec!["One.", "Two.", "Three."]
        );
        assert!(split_paragraphs("  \n \n").is_empty());
        assert_eq!(split_paragraphs("Only one."), vec!["Only one."]);
    }

    const WRAPPED: &str = "Mrs. Lin put an umbrella stand outside her shop on a rainy\n\
        Monday morning. Nobody took one, and the stand stayed full\n\
        until the evening, when it stopped.\n\
        In the first month, twelve of the thirty umbrellas did go\n\
        missing. However, something unexpected followed, because\n\
        people brought their own umbrellas back.\n\
        By spring the stand was always full again, and Mrs. Lin\n\
        never bought a single new umbrella for it.\n";

    #[test]
    fn a_hard_wrapped_paste_without_blank_lines_is_joined() {
        let p = split_paragraphs(WRAPPED);
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(p[1].starts_with("In the first month") && p[1].contains("did go missing."));
        // Lines that are already one paragraph each stay that way.
        let list = "Apples\nPears\nPlums\nCherries\nGrapes\nMelons";
        assert_eq!(split_paragraphs(list).len(), 6);
    }

    #[test]
    fn editing_a_wrapped_paste_keeps_the_ids_of_unchanged_paragraphs() {
        let (v1, seq) = assign_paragraph_ids(&[], 0, split_paragraphs(WRAPPED));
        let edited = WRAPPED.replace("never bought", "never once bought");
        let (v2, _) = assign_paragraph_ids(&v1, seq, split_paragraphs(&edited));
        assert_eq!(v2.len(), 3);
        assert_eq!((v2[0].id.as_str(), v2[1].id.as_str()), ("p1", "p2"));
        assert_eq!(v2[2].id, "p4");
    }

    #[test]
    fn paragraph_ids_survive_edits_and_are_never_reused() {
        let (v1, seq) = assign_paragraph_ids(&[], 0, vec!["A.".into(), "B.".into(), "C.".into()]);
        assert_eq!(
            v1.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["p1", "p2", "p3"]
        );
        assert_eq!(seq, 3);
        // B is rewritten, a paragraph is inserted before A, C is unchanged.
        let (v2, seq) = assign_paragraph_ids(
            &v1,
            seq,
            vec!["New.".into(), "A.".into(), "B changed.".into(), "C.".into()],
        );
        assert_eq!(
            v2.iter().map(|p| (p.id.as_str(), p.no)).collect::<Vec<_>>(),
            [("p4", 1), ("p1", 2), ("p5", 3), ("p3", 4)]
        );
        assert_eq!(seq, 5);
        // Two identical paragraphs: the second one does not steal the first one's id.
        let (v3, _) = assign_paragraph_ids(&v2, seq, vec!["A.".into(), "A.".into()]);
        assert_eq!(v3[0].id, "p1");
        assert_eq!(v3[1].id, "p6");
    }

    #[test]
    fn counts_words_and_cjk_characters() {
        assert_eq!(word_count("Mrs. Lin's umbrella-stand is open."), 5);
        assert_eq!(word_count("信任 is open"), 4);
        assert_eq!(word_count(""), 0);
    }
}
