//! The text rules the fixed-step sheets (單字學習單, 句型學習單) share: words and their forms,
//! copying word for word, plain English.

use crate::text::{clean_markup, collapse_ws, contains_cjk};
use crate::vocabulary::inflection_candidates;
use crate::word_family::NOT_INFLECTED;

// ---------------------------------------------------------------- finding a word in a text

/// The words of `text` with their place (bytes), in lower case.
pub(crate) fn tokens(text: &str) -> Vec<(usize, usize, String)> {
    let inside = |c: char| c.is_alphabetic() || matches!(c, '\'' | '’' | '-');
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (inside(c), start) {
            (true, None) => start = Some(i),
            (false, Some(from)) => {
                let raw = &text[from..i];
                let word = raw.trim_matches(|c| matches!(c, '\'' | '’' | '-'));
                if !word.is_empty() {
                    let at = from + raw.find(word).unwrap_or(0);
                    out.push((at, at + word.len(), word.to_lowercase().replace('’', "'")));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Whether `token` of a text is `word` or one of its inflected forms (wasted, gave).
pub(crate) fn same_word(token: &str, word: &str) -> bool {
    let inflected = |a: &str, b: &str| {
        !NOT_INFLECTED.contains(&a) && inflection_candidates(a, false).iter().any(|c| c == b)
    };
    token == word
        || token.strip_suffix("'s") == Some(word)
        || inflected(token, word)
        // The teacher may give an inflected form (wasted) of the article's word.
        || (word.len() >= 5 && inflected(word, token))
}

/// Where `word` (or a phrase) first stands in `text`, in any of its forms.
pub fn find_form(text: &str, word: &str) -> Option<(usize, usize)> {
    let parts: Vec<String> = word
        .split_whitespace()
        .map(|w| w.to_lowercase().replace('’', "'"))
        .collect();
    if parts.is_empty() {
        return None;
    }
    tokens(text).windows(parts.len()).find_map(|w| {
        w.iter()
            .zip(&parts)
            .all(|((_, _, t), p)| same_word(t, p))
            .then(|| (w[0].0, w[w.len() - 1].1))
    })
}

/// Whether any of `words` stands in `text` in any form.
pub fn has_any_form<S: AsRef<str>>(text: &str, words: &[S]) -> bool {
    words.iter().any(|w| find_form(text, w.as_ref()).is_some())
}

/// Lower case, single spaces, straight apostrophes: what 「copied, case and spacing aside」
/// compares.
pub(crate) fn flat(text: &str) -> String {
    collapse_ws(&text.replace('’', "'")).to_lowercase()
}

/// Whether `piece` stands in `text` as whole words.
pub(crate) fn copied_from(piece: &str, text: &str) -> bool {
    let (piece, text) = (flat(piece), flat(text));
    !piece.is_empty()
        && text.match_indices(&piece).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let after = text[at + piece.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
}

pub(crate) fn tidy(text: &str) -> String {
    collapse_ws(&clean_markup(text))
}

/// `text` when it is English of at most `words` words.
pub(crate) fn english(text: &str, words: usize) -> Option<String> {
    let t = tidy(text);
    let fits = !t.is_empty()
        && !contains_cjk(&t)
        && t.chars().any(|c| c.is_ascii_alphabetic())
        && t.split_whitespace().count() <= words;
    fits.then_some(t)
}

/// Two sentences are the same when they differ in case, spacing and closing marks only.
pub(crate) fn same_sentence(a: &str, b: &str) -> bool {
    let bare = |s: &str| {
        flat(s)
            .trim_matches(|c: char| c.is_whitespace() || ".!?\"“”".contains(c))
            .to_string()
    };
    bare(a) == bare(b)
}
