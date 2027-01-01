use super::sheet_text::{english, same_sentence};
use rand::seq::SliceRandom;

// Purpose detection and examples drafted by meta-models/Muse-Glimmer-1.5-30B.
pub(crate) fn asks_purpose(prompt: &str) -> bool {
    let p = prompt.to_ascii_lowercase();
    let words: Vec<&str> = p
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();

    if words.is_empty() {
        return false;
    }

    let has = |target: &str| words.contains(&target);
    let has_prefix = |prefix: &str| words.iter().any(|w| w.starts_with(prefix));

    let has_use = has_prefix("use") || has_prefix("using");
    let has_demonstrative = ["this", "that", "these", "those", "it"]
        .iter()
        .any(|w| has(w));

    let grammar_terms = [
        "word",
        "sentence",
        "form",
        "grammar",
        "verb",
        "noun",
        "pronoun",
        "adjective",
        "adverb",
        "tense",
        "punctuation",
        "comma",
        "semicolon",
        "colon",
        "apostrophe",
        "quotation",
        "quote",
        "dash",
        "hyphen",
        "capital",
        "italic",
        "bold",
        "underline",
        "paragraph",
        "clause",
        "phrase",
        "subject",
        "predicate",
        "plural",
        "singular",
        "passive",
        "active",
        "voice",
        "spelling",
        "expression",
        "structure",
        "style",
        "writing",
        "passage",
        "title",
        "heading",
        "symbol",
        "section",
        "speech",
        "letter",
        "character",
    ];
    let has_grammar = grammar_terms.iter().any(|term| has_prefix(term));

    (has("purpose") && (has_use || has_demonstrative || has_grammar))
        || (has("function") && has_prefix("serve"))
        || (words.first() == Some(&"what") && p.contains("used for"))
        || (words.first() == Some(&"why")
            && has_use
            && (has_prefix("writer") || has_prefix("author") || has_demonstrative || has_grammar))
}

pub(crate) fn reveals(option: &str, answer: &str) -> bool {
    !answer.trim().is_empty()
        && (same_sentence(option, answer)
            || (answer.split_whitespace().count() >= 3 && super::contains_answer(option, answer)))
}

/// Keep teacher wording and positions. Only shuffle slots filled by the model. There are four
/// options, or `also` many.
pub(crate) fn validated(
    options: &[String],
    answer: &str,
    fixed: &[Option<String>],
    also: Option<usize>,
    unsafe_option: impl Fn(&str) -> bool,
) -> Option<Vec<String>> {
    if (options.len() != 4 && Some(options.len()) != also) || fixed.len() > options.len() {
        return None;
    }
    let mut free = Vec::new();
    for (i, o) in options.iter().enumerate() {
        if o.trim().is_empty() || options[..i].iter().any(|other| same_sentence(o, other)) {
            return None;
        }
        if let Some(Some(old)) = fixed.get(i) {
            if old != o {
                return None;
            }
        } else {
            let s = english(o, 30)?;
            if s != *o
                || s.chars().count() > 150
                || unsafe_option(o)
                || matches!(
                    s.as_bytes(),
                    [b'A'..=b'D', b'.' | b')' | b':', ..] | [b'(', b'A'..=b'D', b')', ..]
                )
            {
                return None;
            }
            free.push(o.clone());
        }
    }
    if !options.iter().any(|o| o == answer) {
        return None;
    }
    let sizes = free.iter().map(|s| s.split_whitespace().count());
    if sizes.clone().max()? > sizes.min()? * 2 + 2 {
        return None;
    }
    free.shuffle(&mut rand::thread_rng());
    (0..options.len())
        .map(|i| fixed.get(i).cloned().flatten().or_else(|| free.pop()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_count_is_allowed_only_when_given() {
        let opts = ["To compare", "To show time", "To ask"].map(str::to_owned);
        let check = |n: usize, also| validated(&opts[..n], &opts[0], &[], also, |_| false);
        assert!(check(3, None).is_none());
        let mut got = check(3, Some(3)).unwrap();
        got.sort();
        assert_eq!(got, ["To ask", "To compare", "To show time"]);
        assert!(check(2, Some(3)).is_none());
    }

    #[test]
    fn one_key_no_duplicates_and_fixed_positions() {
        let opts = ["To compare", "To show time", "To give a reason", "To ask"].map(str::to_owned);
        let fixed = [None, Some(opts[1].clone())];
        let check = |a: &[String], key: &str| validated(a, key, &fixed, None, |_| false);
        assert_eq!(check(&opts, &opts[0]).unwrap()[1], opts[1]);
        assert!(check(&opts, "A").is_none());
        let mut bad = opts.clone();
        bad[2] = "to compare.".into();
        assert!(check(&bad, &opts[0]).is_none());
        assert!(validated(&opts, &opts[0], &[], None, |s| reveals(
            s,
            "To give a reason"
        ))
        .is_none());
        assert!(asks_purpose(
            "What is the purpose of using those in these sentences?"
        ));
        assert!(!asks_purpose("Why did she leave?"));
    }
}

#[cfg(test)]
mod purpose_tests {
    use super::*;

    #[test]
    fn positives() {
        for prompt in [
            "What is the purpose of using those in these sentences?",
            "What function does it serve?",
            "What are these words used for?",
            "Why does the writer use this form?",
            "Why use those?",
            "What is the purpose of this form?",
            "Why do authors use these words?",
            "What is the purpose of these words?",
            "What is the purpose of that word?",
            "What is the purpose of using commas?",
            "Why use commas?",
            "What function do these words serve?",
        ] {
            assert!(asks_purpose(prompt), "{prompt}");
        }
    }

    #[test]
    fn negatives() {
        for prompt in [
            "Why did she leave?",
            "How does it function?",
            "What did he use for lunch?",
            "Why did he use the car?",
            "What is the purpose of life?",
            "What is the purpose of the universe?",
            "How does the heart function?",
        ] {
            assert!(!asks_purpose(prompt), "{prompt}");
        }
    }
}
