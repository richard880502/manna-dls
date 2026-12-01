//! Small helpers the fake outputs of several steps share.

use serde_json::Value;

/// The strings of a JSON array (anything else gives none).
pub(crate) fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The first sentence of `text` (through its closing mark), a verbatim piece of it.
pub(crate) fn first_sentence(text: &str) -> &str {
    for (i, c) in text.char_indices() {
        if matches!(c, '.' | '!' | '?') && i >= 12 {
            return text[..i + c.len_utf8()].trim();
        }
    }
    text.trim()
}

/// The first three words and the last `tail` ones, joined by "..." (not a verbatim piece).
pub(crate) fn spliced(text: &str, tail: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let head = words.iter().take(3).copied().collect::<Vec<_>>().join(" ");
    let tail = words
        .iter()
        .rev()
        .take(tail)
        .rev()
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    format!("{head} ... {tail}")
}
