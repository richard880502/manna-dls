//! The fake provider's answers (`AI_PROVIDER=fake`). Markers in the request:
//!
//! | marker | effect |
//! |---|---|
//! | `FAKE_VOCAB_OVER` | every word's hint is unlisted (dropped), and the first sentence's rewrite uses a level-6 word: rejected |
//! | `FAKE_VOCAB_WHOLE` | the first sentence is written as a different sentence: rejected (the change is not local) |
//! | `FAKE_VOCAB_HARD_DEF` | every English definition uses the word itself: the code drops the definition |
//! | `FAKE_VOCAB_MISSING` | the first call leaves out the last word (gloss) or sentence (replace); the retry has it |

use serde_json::{json, Value};

/// (word, Chinese meaning, part of speech, definition)
const MEANINGS: [(&str, &str, &str, &str); 5] = [
    ("abandon", "拋棄；放棄", "v.", "to leave and not come back"),
    ("enormous", "巨大的", "adj.", "very big"),
    ("obstacle", "障礙", "n.", "something that stops you"),
    (
        "resilient",
        "有韌性的",
        "adj.",
        "able to get better after a hard time",
    ),
    ("accord", "依照", "n.", ""),
];

/// (word, the word it mostly becomes)
const HINTS: [(&str, &str); 4] = [
    ("abandon", "leave"),
    ("enormous", "huge"),
    ("obstacle", "problem"),
    ("accord", "based on"),
];

/// Phrases rewritten as a whole (before the single forms).
const PHRASES: [(&str, &str); 2] = [("according to", "based on"), ("an enormous", "a huge")];

/// (form, what it becomes)
const FORMS: [(&str, &str); 8] = [
    ("abandoned", "left"),
    ("abandoning", "leaving"),
    ("abandons", "leaves"),
    ("abandon", "leave"),
    ("enormous", "huge"),
    ("obstacles", "problems"),
    ("obstacle", "problem"),
    ("according", "based"),
];

fn list(ctx: &Value, key: &str) -> Vec<Value> {
    ctx[key].as_array().cloned().unwrap_or_default()
}

fn cased(rep: &str, original: &str) -> String {
    if original.starts_with(|c: char| c.is_uppercase()) {
        let mut c = rep.chars();
        c.next()
            .map(|f| format!("{}{}", f.to_uppercase(), c.as_str()))
            .unwrap_or_default()
    } else {
        rep.to_string()
    }
}

fn replace_phrase(s: &str, from: &str, to: &str) -> String {
    let low = s.to_lowercase();
    match low.find(from) {
        Some(i) if s.is_ascii() => {
            format!("{}{}{}", &s[..i], cased(to, &s[i..]), &s[i + from.len()..])
        }
        _ => s.to_string(),
    }
}

/// Every whole word `from` (any case) becomes `to` (in the same case).
fn replace_word(s: &str, from: &str, to: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_alphabetic() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            if w.eq_ignore_ascii_case(from) {
                out.push_str(&cased(to, &w));
            } else {
                out.push_str(&w);
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn rewrite(sentence: &str) -> String {
    let mut s = sentence.to_string();
    for (from, to) in PHRASES {
        s = replace_phrase(&s, from, to);
    }
    for (from, to) in FORMS {
        s = replace_word(&s, from, to);
    }
    s
}

fn missing(mut list: Vec<Value>, attempt: i32, has: &dyn Fn(&str) -> bool) -> Vec<Value> {
    if attempt == 1 && has("FAKE_VOCAB_MISSING") && list.len() > 1 {
        list.pop();
    }
    list
}

pub fn gloss(ctx: &Value, attempt: i32, has: &dyn Fn(&str) -> bool) -> Value {
    let glosses: Vec<Value> = missing(list(ctx, "words"), attempt, has)
        .into_iter()
        .map(|w| {
            let base = w["base"].as_str().unwrap_or_default().to_string();
            let (meaning, pos, def) = MEANINGS
                .iter()
                .find(|(x, ..)| *x == base)
                .map(|(_, m, p, d)| (m.to_string(), p.to_string(), d.to_string()))
                .unwrap_or_else(|| ("（意思）".to_string(), "n.".to_string(), String::new()));
            let def = if has("FAKE_VOCAB_HARD_DEF") {
                format!("to {base}")
            } else {
                def
            };
            json!({ "word": base, "pos": pos, "meaning_zh": meaning, "definition_en": def })
        })
        .collect();
    json!({ "glosses": glosses })
}

pub fn replace(ctx: &Value, attempt: i32, has: &dyn Fn(&str) -> bool) -> Value {
    let words: Vec<Value> = list(ctx, "words")
        .into_iter()
        .map(|w| {
            let base = w["base"].as_str().unwrap_or_default();
            let hint = if has("FAKE_VOCAB_OVER") {
                "colossal"
            } else {
                HINTS
                    .iter()
                    .find(|(x, _)| *x == base)
                    .map_or("thing", |(_, h)| *h)
            };
            json!({ "word": base, "replacement": hint })
        })
        .collect();
    let sentences: Vec<Value> = missing(list(ctx, "places"), attempt, has)
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let sentence = p["sentence"].as_str().unwrap_or_default();
            let rewritten = if i == 0 && has("FAKE_VOCAB_WHOLE") {
                "The family left the house.".to_string()
            } else if i == 0 && has("FAKE_VOCAB_OVER") {
                let mut s = sentence.to_string();
                for (from, _) in FORMS {
                    s = replace_word(&s, from, "gigantic");
                }
                s
            } else {
                rewrite(sentence)
            };
            json!({ "id": p["id"], "rewritten": rewritten })
        })
        .collect();
    json!({ "words": words, "sentences": sentences })
}
