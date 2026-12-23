//! The fake provider's 單字學習單 (#642): plausible content made from each word and its
//! sentence, without a model.
//!
//! | marker (anywhere in the request) | effect                                                |
//! |----------------------------------|-------------------------------------------------------|
//! | `FAKE_WORD_BAD:<word>`           | that word's fields are all unusable, in both calls    |
//! | `FAKE_WORDS_FAIL:<word>`         | the call that holds that word delivers nothing        |
//! | `FAKE_EXTRAS_FAIL`               | the extras call delivers nothing                      |
//!
//! Every word is also offered an unrelated family member (「banana」), which the dictionary
//! check removes.

use serde_json::{json, Value};

use crate::word_family;
use crate::worksheet::checks::vocab_sheet::find_form;

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| w.as_str().map(str::to_string))
        .collect()
}

/// Endings tried for a family; the dictionary rule decides which make a real member.
const ENDINGS: [&str; 6] = ["ful", "ance", "ion", "ive", "ness", "ly"];

fn family(word: &str) -> Vec<String> {
    let word = word.to_lowercase();
    if word.contains(' ') {
        return Vec::new();
    }
    ENDINGS
        .iter()
        .map(|e| format!("{word}{e}"))
        .filter(|m| word_family::related(&word, m))
        .take(2)
        .collect()
}

/// The word with the words beside it, as they stand in the sentence.
fn around(sentence: &str, word: &str) -> Option<String> {
    let tokens: Vec<&str> = sentence.split_whitespace().collect();
    let first = word.split_whitespace().next()?;
    let at = tokens.iter().position(|t| find_form(t, first).is_some())?;
    let end = (at + word.split_whitespace().count() + 1).min(tokens.len());
    let from = if end - at < 2 {
        at.saturating_sub(1)
    } else {
        at
    };
    let phrase = tokens[from..end].join(" ");
    Some(
        phrase
            .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
            .to_string(),
    )
}

/// A few words of the sentence that are not the word.
fn clue(sentence: &str, word: &str) -> String {
    let (start, end) = find_form(sentence, word).unwrap_or((0, 0));
    [&sentence[end..], &sentence[..start]]
        .into_iter()
        .map(|part| {
            part.split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .find(|p| p.chars().any(|c| c.is_ascii_alphabetic()))
        .unwrap_or_default()
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_string()
}

pub fn words(ctx: &Value, has: &dyn Fn(&str) -> bool) -> Value {
    let list = ctx["words"].as_array().cloned().unwrap_or_default();
    let fails = list.iter().any(|w| {
        has(&format!(
            "FAKE_WORDS_FAIL:{}",
            w["word"].as_str().unwrap_or_default()
        ))
    });
    if fails {
        return json!({ "words": [] });
    }
    let first = ctx["first"].as_u64().unwrap_or(0);
    let entries: Vec<Value> = list
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let word = w["word"].as_str().unwrap_or_default();
            let n = first + i as u64 + 1;
            if has(&format!("FAKE_WORD_BAD:{word}")) {
                return json!({ "word": word, "pos": "n." });
            }
            let written = format!("Many students talk about {word} at school.");
            let article = w["sentence"].as_str();
            let sentence = article.unwrap_or(&written);
            let mut members = family(word);
            let answer = members
                .first()
                .cloned()
                .unwrap_or_else(|| word.to_lowercase());
            members.push("banana".to_string());
            let collocation = article.and_then(|s| around(s, word));
            json!({
                "word": word,
                "pos": "n.",
                "definition_en": format!("the idea the writer gives here, number {n}"),
                "meaning_zh": format!("本文的意思{n}"),
                "context_sentence": if article.is_some() { "" } else { written.as_str() },
                "clue_en": clue(sentence, word),
                "choices": [
                    format!("meaning number {n} in this line"),
                    format!("a different thing, choice {n}a"),
                    format!("something else again, choice {n}b"),
                ],
                "answer": format!("meaning number {n} in this line"),
                "family": members.iter().map(|m| json!({ "word": m, "pos": "adj." }))
                    .collect::<Vec<_>>(),
                "form_sentence": format!("People can be very ______ about point {n}."),
                "form_answer": answer,
                "collocation": collocation,
                "topic_en": format!("something you see at home, number {n}"),
                "model_sentence": format!("I think about {word} every day."),
            })
        })
        .collect();
    json!({ "words": entries })
}

pub fn extras(ctx: &Value, has: &dyn Fn(&str) -> bool) -> Value {
    if has("FAKE_EXTRAS_FAIL") {
        return json!({});
    }
    let words = strings(&ctx["words"]);
    let chosen = strings(&ctx["extras"]);
    let mut out = serde_json::Map::new();
    if chosen.iter().any(|e| e == "synonyms") {
        let list: Vec<Value> = words
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let letter = char::from(b'a' + (i % 26) as u8);
                json!({
                    "word": w,
                    "similar": [format!("near group {letter}")],
                    "opposite": if i % 2 == 0 {
                        vec![format!("far group {letter}")]
                    } else {
                        Vec::new()
                    },
                })
            })
            .collect();
        out.insert("synonyms".to_string(), json!(list));
    }
    if chosen.iter().any(|e| e == "sorting") {
        let half = |from: usize| -> Vec<&String> { words.iter().skip(from).step_by(2).collect() };
        out.insert(
            "sorting".to_string(),
            json!([
                { "name": "Things we do", "words": half(0) },
                { "name": "Things we have", "words": half(1) },
            ]),
        );
    }
    if chosen.iter().any(|e| e == "concept_map") {
        let branches: Vec<Value> = ["At home", "At school", "In town"]
            .iter()
            .enumerate()
            .map(|(i, label)| {
                let mut items: Vec<String> =
                    words.iter().skip(i).step_by(3).take(3).cloned().collect();
                if items.is_empty() {
                    items.push("daily life".to_string());
                }
                json!({ "label": label, "items": items })
            })
            .collect();
        out.insert(
            "concept_map".to_string(),
            json!({ "center": "Our daily life", "branches": branches }),
        );
    }
    Value::Object(out)
}

/// 「請 Manna 從文章挑」: the first candidates.
pub fn suggestions(ctx: &Value) -> Value {
    let words: Vec<Value> = strings(&ctx["candidates"])
        .into_iter()
        .take(6)
        .map(|w| json!({ "word": w, "pos": "n.", "reason_zh": "看懂這篇文章的重點需要它。" }))
        .collect();
    json!({ "words": words })
}
