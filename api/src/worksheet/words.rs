pub const WORD_CHARS: usize = 60;

/// Whether `word` (a word or a short phrase) is in `text`: as written, or with a short ending
/// (signals, identified).
pub(crate) fn occurs_in(word: &str, text: &str) -> bool {
    let word = word.trim().to_lowercase();
    if word.is_empty() {
        return false;
    }
    let text = text.to_lowercase();
    if word.contains(' ') || word.contains('-') {
        return text.contains(&word);
    }
    let stem = stem_of(&word);
    text.split(|c: char| !(c.is_alphabetic() || c == '\'' || c == '’'))
        .any(|t| t == word || (word.chars().count() >= 5 && t.starts_with(&stem)))
}

/// The start of a word that its endings share (signals, signalled).
pub(crate) fn stem_of(word: &str) -> String {
    let word = word.to_lowercase();
    let n = word.chars().count().saturating_sub(2).max(3);
    word.chars().take(n).collect()
}

/// The sentence of the paragraph that has the word, for the row's example.
pub(crate) fn sentence_with(word: &str, text: &str) -> String {
    text.split_inclusive(['.', '?', '!', '。'])
        .find(|s| occurs_in(word, s))
        .map(|s| crate::text::clip_chars(s.trim(), 300))
        .unwrap_or_default()
}

pub(crate) fn valid_word(w: &str) -> bool {
    !w.is_empty()
        && w.chars().count() <= WORD_CHARS
        && w.chars()
            .all(|c| c.is_ascii_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'))
}

/// The parts of speech a row may carry.
pub const POS_SET: [&str; 11] = [
    "n.", "v.", "adj.", "adv.", "prep.", "conj.", "pron.", "det.", "aux.", "interj.", "phr.",
];

/// One part of speech in any usual writing (`noun`, `n`, `n.`, `Adj.` …) as one of [`POS_SET`];
/// `None` for anything else. Several written together (`n./v.`) count as the first.
pub fn normalise_pos(raw: &str) -> Option<&'static str> {
    let first = raw
        .split(['/', ',', ';', '、'])
        .next()
        .unwrap_or_default()
        .trim()
        .trim_matches(|c| c == '(' || c == ')')
        .trim()
        .trim_end_matches('.')
        .trim()
        .to_lowercase();
    Some(match first.as_str() {
        "n" | "noun" => "n.",
        "v" | "verb" | "phrasal verb" | "vi" | "vt" => "v.",
        "adj" | "a" | "adjective" => "adj.",
        "adv" | "adverb" => "adv.",
        "prep" | "preposition" => "prep.",
        "conj" | "conjunction" => "conj.",
        "pron" | "pronoun" => "pron.",
        "det" | "determiner" | "art" | "article" => "det.",
        "aux" | "auxiliary" | "modal" | "modal verb" => "aux.",
        "interj" | "int" | "interjection" => "interj.",
        "phr" | "phrase" | "idiom" => "phr.",
        _ => return None,
    })
}
