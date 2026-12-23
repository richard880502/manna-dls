//! The key-word candidates put in front of the model, found from the material by code.

use std::collections::HashSet;

use crate::vocabulary;
use crate::worksheet::checks::Candidate;

/// Most key-word candidates put in front of the model.
pub(super) const MAX_CANDIDATES: usize = 30;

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
const ABBREVIATIONS: [&str; 8] = ["Mr.", "Mrs.", "Ms.", "Dr.", "Prof.", "St.", "Mt.", "e.g."];

/// [`sentences`], with a sentence cut after 「Mrs.」 and the like put back together: for a
/// sentence that is printed for students.
pub(crate) fn whole_sentences(paragraph: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for piece in sentences(paragraph) {
        match out.last_mut() {
            Some(last) if ABBREVIATIONS.iter().any(|a| last.ends_with(a)) => {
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
        if out.len() >= MAX_CANDIDATES {
            break;
        }
        if !out.iter().any(|o| o.word.eq_ignore_ascii_case(&c.word)) {
            out.push(c);
        }
    }
    let share = (lexicon.is_some() && listed > 0).then(|| hard as f64 / listed as f64);
    (out, share)
}

/// One candidate key word as the warm-up prompts list it: word｜level｜paragraph, and the parts
/// of speech the word list gives for it (the model's `pos` must be one of them).
pub fn candidate_line(c: &Candidate) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn candidates_without_a_word_list_have_no_level() {
        let paragraphs = vec![
            "Her neighbors laughed at the idea. Something unexpected followed in Taipei."
                .to_string(),
        ];
        let (c, share) = key_word_candidates(&paragraphs, None, &["laughed".to_string()]);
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
