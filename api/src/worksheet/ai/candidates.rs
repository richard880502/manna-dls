//! The key-word candidates put in front of the model, found from the material by code.

use std::collections::HashSet;

use serde_json::{json, Value};

use crate::text::lines_or;
use crate::vocabulary;
use crate::worksheet::checks::Candidate;

/// Most key-word candidates put in front of the model.
pub const MAX_CANDIDATES: usize = 30;

// ---------------------------------------------------------------- key-word candidates (from data)

pub(super) fn sentences(paragraph: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = paragraph.as_bytes();
    for (i, c) in paragraph.char_indices() {
        if matches!(c, '.' | '!' | '?') {
            let next = i + c.len_utf8();
            // A sentence ends at a mark followed by a space (or a closing quote and a space).
            let mut end = next;
            while end < bytes.len() && matches!(bytes[end], b'"' | b'\'' | b')')
                || paragraph[end..].starts_with('”')
                || paragraph[end..].starts_with('’')
            {
                end += paragraph[end..].chars().next().map_or(1, char::len_utf8);
            }
            if end >= bytes.len() || bytes[end] == b' ' {
                let s = paragraph[start..end].trim();
                if !s.is_empty() {
                    out.push(s);
                }
                start = end;
            }
        }
    }
    let rest = paragraph[start..].trim();
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

/// Words that end with a full stop inside a sentence.
const ABBREVIATIONS: [&str; 11] = [
    "Mr.", "Mrs.", "Ms.", "Dr.", "Prof.", "St.", "Mt.", "e.g.", "i.e.", "vs.", "U.S.",
];
/// These also end sentences: joined only when what follows goes on in small letters or a
/// number (「at 5 p.m. on Friday」).
const MAY_END: [&str; 6] = ["a.m.", "p.m.", "etc.", "Jr.", "Sr.", "No."];

/// Whether the mark `before` ends with belongs to an abbreviation and not to a sentence.
fn runs_on(before: &str, next: &str) -> bool {
    let last = before.split_whitespace().next_back().unwrap_or_default();
    let last = last.trim_start_matches(['(', '"', '\'', '“', '‘']);
    let first = next.chars().next().unwrap_or_default();
    if ABBREVIATIONS.contains(&last) {
        return true;
    }
    if MAY_END.contains(&last) {
        return first.is_ascii_digit() || last != "No." && first.is_lowercase();
    }
    // An initial (「J. K. Rowling」); 「than I.」 ends a sentence.
    let mut letters = last.chars();
    matches!((letters.next(), letters.next(), letters.next()),
        (Some(a), Some('.'), None) if a.is_uppercase() && a != 'I')
        && first.is_uppercase()
}

/// [`sentences`], with a sentence cut after 「Mrs.」 and the like put back together: for a
/// sentence that is printed for students.
pub(crate) fn whole_sentences(paragraph: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for piece in sentences(paragraph) {
        match out.last_mut() {
            Some(last) if runs_on(last, piece) => {
                last.push(' ');
                last.push_str(piece);
            }
            _ => out.push(piece.to_string()),
        }
    }
    out
}

pub(super) fn words_of(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_ascii_alphabetic() || c == '\'' || c == '’'))
        .map(|w| w.trim_matches(|c| c == '\'' || c == '’'))
        .filter(|w| w.len() >= 2)
        .collect()
}

/// Words the model may pick as key vocabulary, found by the code: with a word list, the listed
/// words of level 3 and above (highest first); without one, the longer words, with no level.
/// The teacher's own key words come first. Also returns the share of listed words above level 4.
pub fn key_word_candidates(
    paragraphs: &[String],
    lexicon: Option<&vocabulary::Lexicon>,
    teacher_words: &[String],
    most: usize,
) -> (Vec<Candidate>, Option<f64>) {
    let mut seen: HashSet<String> = HashSet::new();
    let mut found: Vec<Candidate> = Vec::new();
    let mut listed = 0usize;
    let mut hard = 0usize;
    for (pi, paragraph) in paragraphs.iter().enumerate() {
        for sentence in sentences(paragraph) {
            for (wi, surface) in words_of(sentence).into_iter().enumerate() {
                let (word, level) = match lexicon {
                    Some(lex) => {
                        let hit = vocabulary::word_level(lex, &surface.to_lowercase());
                        match (hit.base, hit.level) {
                            (Some(base), Some(level)) => (base, Some(level)),
                            _ => continue,
                        }
                    }
                    None => {
                        // No list: longer words, skipping names (capitalised inside a sentence).
                        let name = wi > 0 && surface.chars().next().is_some_and(char::is_uppercase);
                        if surface.chars().count() < 7 || name {
                            continue;
                        }
                        (surface.to_lowercase(), None)
                    }
                };
                if !seen.insert(word.clone()) {
                    continue;
                }
                if let Some(l) = level {
                    listed += 1;
                    if l > vocabulary::DEFAULT_TARGET_LEVEL {
                        hard += 1;
                    }
                    if l < 3 {
                        continue;
                    }
                }
                found.push(Candidate {
                    pos: lexicon
                        .map(|lex| crate::worksheet::key_vocab::listed_pos_of(lex, &word))
                        .unwrap_or_default(),
                    word,
                    level,
                    paragraph_no: pi as i64 + 1,
                    sentence: sentence.to_string(),
                });
            }
        }
    }
    // Stable: highest level first, then the order of appearance.
    found.sort_by_key(|c| std::cmp::Reverse(c.level.unwrap_or(0)));
    let mut out: Vec<Candidate> = Vec::new();
    for raw in teacher_words {
        let word = raw.trim();
        if word.is_empty() || out.iter().any(|c| c.word.eq_ignore_ascii_case(word)) {
            continue;
        }
        let level = lexicon.and_then(|lex| vocabulary::word_level(lex, word).level);
        let stem = crate::worksheet::words::stem_of(word);
        let place = paragraphs.iter().enumerate().find_map(|(pi, p)| {
            sentences(p)
                .into_iter()
                .find(|s| s.to_lowercase().contains(&stem))
                .map(|s| (pi as i64 + 1, s.to_string()))
        });
        if let Some((paragraph_no, sentence)) = place {
            out.push(Candidate {
                pos: lexicon
                    .map(|lex| crate::worksheet::key_vocab::listed_pos_of(lex, word))
                    .unwrap_or_default(),
                word: word.to_string(),
                level,
                paragraph_no,
                sentence,
            });
        }
    }
    for c in found {
        if out.len() >= most {
            break;
        }
        if !out.iter().any(|o| o.word.eq_ignore_ascii_case(&c.word)) {
            out.push(c);
        }
    }
    let share = (lexicon.is_some() && listed > 0).then_some(hard as f64 / listed as f64);
    (out, share)
}

/// One candidate key word as the warm-up prompts list it: word｜level｜paragraph, and the parts
/// of speech the word list gives for it (the model's `pos` must be one of them).
fn candidate_line(c: &Candidate) -> String {
    let mut line = format!(
        "{}｜{}｜P{}",
        c.word,
        c.level
            .map(|l| format!("第 {l} 級"))
            .unwrap_or_else(|| "未對應到詞彙表".to_string()),
        c.paragraph_no
    );
    if !c.pos.trim().is_empty() {
        line.push_str(&format!("｜詞彙表詞性：{}", c.pos.trim()));
    }
    line
}

/// The candidates as the warm-up prompt lists them.
pub fn candidates_text(candidates: &[Candidate]) -> String {
    lines_or(
        candidates.iter().map(candidate_line).collect(),
        "（沒有候選字彙；key_vocabulary 請給空陣列）",
    )
}

/// The candidates in the context of the fake provider.
pub fn candidates_json(candidates: &[Candidate]) -> Value {
    json!(candidates
        .iter()
        .map(|c| json!({ "word": c.word, "paragraph_no": c.paragraph_no, "sentence": c.sentence, "pos": c.pos }))
        .collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_are_listed_for_the_prompt_and_the_fake_provider() {
        let c = [
            Candidate {
                word: "harvest".into(),
                level: Some(4),
                paragraph_no: 1,
                sentence: "The harvest came.".into(),
                pos: "n./v.".into(),
            },
            Candidate {
                word: "drought".into(),
                level: None,
                paragraph_no: 2,
                sentence: "A drought followed.".into(),
                pos: String::new(),
            },
        ];
        assert_eq!(
            candidates_text(&c),
            "harvest｜第 4 級｜P1｜詞彙表詞性：n./v.\ndrought｜未對應到詞彙表｜P2"
        );
        assert_eq!(
            candidates_text(&[]),
            "（沒有候選字彙；key_vocabulary 請給空陣列）"
        );
        assert_eq!(
            candidates_json(&c[1..]),
            json!([{ "word": "drought", "paragraph_no": 2,
                "sentence": "A drought followed.", "pos": "" }])
        );
    }

    #[test]
    fn sentences_are_split_at_closing_marks() {
        let p =
            "Mrs. Lin put a stand outside. A sign said, “Take one if you need it.” Nobody laughed!";
        let s = sentences(p);
        assert_eq!(s.last().copied(), Some("Nobody laughed!"));
        assert!(s.iter().any(|x| x.ends_with("need it.”")));
        // Every sentence is a verbatim piece of the paragraph.
        assert!(s.iter().all(|x| p.contains(x)));
    }

    #[test]
    fn a_sentence_is_not_cut_at_an_abbreviation() {
        for one in [
            "He left the U.S. Army at 5 p.m. on Friday.",
            "J. K. Rowling wrote it, i.e. the first book.",
            "It was Sammy Davis Jr. who sang vs. the band.",
            "Bus No. 5 takes Mrs. Lin to St. Paul.",
        ] {
            assert_eq!(whole_sentences(one), [one]);
        }
        assert_eq!(whole_sentences("It is taller than I. We left.").len(), 2);
        assert_eq!(whole_sentences("We met at 5 p.m. Then we ate.").len(), 2);
        assert_eq!(whole_sentences("She said No. Then she left.").len(), 2);
    }

    #[test]
    fn candidates_without_a_word_list_have_no_level() {
        let paragraphs = vec![
            "Her neighbors laughed at the idea. Something unexpected followed in Taipei."
                .to_string(),
        ];
        let (c, share) =
            key_word_candidates(&paragraphs, None, &["laughed".to_string()], MAX_CANDIDATES);
        assert_eq!(share, None);
        assert_eq!(c[0].word, "laughed", "the teacher's word comes first");
        assert!(c.iter().all(|x| x.level.is_none()));
        assert!(c.iter().any(|x| x.word == "unexpected"));
        assert!(c.iter().any(|x| x.word == "neighbors"));
        assert_eq!(
            c.iter().find(|x| x.word == "unexpected").unwrap().sentence,
            "Something unexpected followed in Taipei."
        );
    }
}
