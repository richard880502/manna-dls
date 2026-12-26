//! The fake provider's 單字學習單 (#642): plausible content made from each word and its
//! sentence, without a model.
//!
//! | marker (anywhere in the request) | effect                                                |
//! |----------------------------------|-------------------------------------------------------|
//! | `FAKE_WORD_BAD:<word>`           | that word's fields are all unusable, in both calls    |
//! | `FAKE_WORDS_FAIL:<word>`         | the call that holds that word delivers nothing        |
//! | `FAKE_EXTRAS_FAIL`               | the extras call delivers nothing                      |
//! | `FAKE_EXAM_FAIL`                 | no vocabulary question of the paper is answered       |
//! | `FAKE_NO_TOPIC`                  | the words have no topic in common for a map           |
//! | `FAKE_TWO_GROUPS`                | the first word fits two groups                        |
//! | `FAKE_VAGUE_GROUPS`              | the groups have names that say nothing                |
//! | `FAKE_NO_PHRASE:<word>`          | the article has no phrase with that word              |
//! | `FAKE_TWO_ANSWERS:<word>`        | that word's gap takes every other word of its set too |
//! | `FAKE_NO_FIT:<word>`             | that word's gap has no approved words                 |
//! | `FAKE_PHRASE_CHECK_FAIL`         | the check of the pairs delivers nothing               |
//!
//! Every word is also offered an unrelated family member (「banana」), which the dictionary
//! check removes.

use serde_json::{json, Value};

use crate::ai::fake::support::strings;
use crate::word_family;
use crate::worksheet::checks::phrases::is_phrase;
use crate::worksheet::checks::vocab_sheet::find_form;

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

/// The word with the words beside it, as they stand in the sentence: the shortest string that
/// is a phrase.
fn around(sentence: &str, word: &str) -> Option<String> {
    let words: Vec<&str> = sentence.split_whitespace().collect();
    (2..=4)
        .flat_map(|size| words.windows(size))
        .map(|w| w.join(" "))
        .map(|p| {
            p.trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
                .to_string()
        })
        .find(|p| is_phrase(p, word))
}

const STOP_WORDS: [&str; 23] = [
    "that", "this", "with", "from", "they", "them", "their", "there", "have", "been", "were",
    "will", "would", "could", "should", "about", "into", "over", "when", "where", "what", "which",
    "because",
];

/// The content words of a sentence usable as options, in order.
fn content_words(sentence: &str, words: &[&str]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for token in sentence.split_whitespace() {
        let word = token.trim_matches(|c: char| !c.is_ascii_alphabetic());
        if word.len() < 4 || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
            continue;
        }
        let lower = word.to_lowercase();
        if STOP_WORDS.contains(&lower.as_str()) || seen.contains(&lower) {
            continue;
        }
        if words.iter().any(|w| find_form(word, w).is_some()) {
            continue;
        }
        seen.push(lower);
        out.push(word.to_string());
    }
    out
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
    let all_words: Vec<&str> = list
        .iter()
        .map(|w| w["word"].as_str().unwrap_or_default())
        .collect();
    let entries: Vec<Value> = list
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let word = w["word"].as_str().unwrap_or_default();
            let n = first + i as u64 + 1;
            if has(&format!("FAKE_WORD_BAD:{word}")) {
                return json!({ "word": word, "pos": "n." });
            }
            let article = w["sentence"].as_str();
            let fallback = format!("Many students talk about {word} at school every morning.");
            let (sentence_has_clue, clue_word, other_words, context_sentence) = match article
                .and_then(|s| {
                    let found = content_words(s, &all_words);
                    (found.len() >= 3).then_some(found)
                }) {
                Some(found) => (
                    true,
                    found[0].clone(),
                    vec![found[1].clone(), found[2].clone()],
                    String::new(),
                ),
                None => (
                    false,
                    "students".to_string(),
                    vec!["school".to_string(), "morning".to_string()],
                    fallback,
                ),
            };
            let mut members = family(word);
            let answer = members
                .first()
                .cloned()
                .unwrap_or_else(|| word.to_lowercase());
            members.push("banana".to_string());
            let collocation = article
                .filter(|_| !has(&format!("FAKE_NO_PHRASE:{word}")))
                .and_then(|s| around(s, word));
            json!({
                "word": word,
                "pos": "n.",
                "definition_en": format!("the idea the writer gives here, number {n}"),
                "meaning_zh": format!("本文的意思{n}"),
                "context_sentence": context_sentence,
                "sentence_has_clue": sentence_has_clue,
                "clue_word": clue_word,
                "clue_why_en": format!("The word \"{clue_word}\" tells us about it."),
                "other_words": other_words,
                "family": members.iter().map(|m| json!({ "word": m, "pos": "adj." }))
                    .collect::<Vec<_>>(),
                "form_sentence": format!("People can be very ______ about point {n}."),
                "form_answer": answer,
                "collocation": collocation,
                "collocation_form": collocation,
                "topic_en": format!("something you see at home, number {n}"),
                "model_sentence": format!("I think about {word} every day."),
            })
        })
        .collect();
    json!({ "words": entries })
}

/// Every gap takes its own word only.
pub fn phrase_check(ctx: &Value, has: &dyn Fn(&str) -> bool) -> Value {
    if has("FAKE_PHRASE_CHECK_FAIL") {
        return json!({ "gaps": [] });
    }
    let gaps: Vec<Value> = ctx["gaps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|gap| {
            let answer = gap["answer"].as_str().unwrap_or_default();
            let two = has(&format!("FAKE_TWO_ANSWERS:{answer}"));
            let words = if has(&format!("FAKE_NO_FIT:{answer}")) {
                json!([])
            } else if two {
                gap["words"].clone()
            } else {
                json!([answer])
            };
            json!({ "number": gap["number"], "words": words })
        })
        .collect();
    json!({ "gaps": gaps })
}

fn branches(words: &[String]) -> Vec<Value> {
    ["At home", "At school", "In town"]
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let mut items: Vec<String> = words.iter().skip(i).step_by(3).take(3).cloned().collect();
            if items.is_empty() {
                items.push("daily life".to_string());
            }
            json!({ "label": label, "items": items })
        })
        .collect()
}

/// The first word twice and the others once each, up to five in all.
fn relations(words: &[String]) -> Vec<Value> {
    const LINKS: [&str; 5] = ["needs", "leads to", "is part of", "helps", "depends on"];
    let Some(first) = words.first() else {
        return Vec::new();
    };
    let count = (words.len() + 1).clamp(3, LINKS.len());
    std::iter::once(first)
        .chain(words)
        .chain(std::iter::repeat(first))
        .take(count)
        .enumerate()
        .map(|(i, w)| json!({ "from": w, "link": LINKS[i], "to": format!("a plan for day {}", i + 1) }))
        .collect()
}

pub fn extras(ctx: &Value, has: &dyn Fn(&str) -> bool) -> Value {
    if has("FAKE_EXTRAS_FAIL") {
        return json!({});
    }
    let words = strings(&ctx["words"]);
    let chosen = strings(&ctx["extras"]);
    let mut out = serde_json::Map::new();
    if chosen.iter().any(|e| e == "synonyms") {
        let no_synonyms = has("FAKE_NO_SYNONYMS");
        let targets: Vec<Value> = words
            .iter()
            .enumerate()
            .map(|(index, word)| {
                let letter = (b'a' + (index as u8 % 26)) as char;
                let (meaning_zh, similar, opposite) = match word.as_str() {
                    "potential" => (
                        "潛在的",
                        vec![json!({ "word": "possible", "meaning_zh": "可能的" })],
                        vec![json!({ "word": "actual", "meaning_zh": "實際的" })],
                    ),
                    "retirement" => (
                        "退休",
                        vec![json!({ "word": "pension", "meaning_zh": "退休金" })],
                        Vec::new(),
                    ),
                    _ => (
                        "一般詞彙",
                        vec![json!({
                            "word": format!("near group {letter}"),
                            "meaning_zh": "近義詞",
                        })],
                        if index % 2 == 0 {
                            vec![json!({
                                "word": format!("far group {letter}"),
                                "meaning_zh": "反義詞",
                            })]
                        } else {
                            Vec::new()
                        },
                    ),
                };
                json!({
                    "word": word,
                    "meaning_zh": meaning_zh,
                    "similar": if no_synonyms { Vec::<Value>::new() } else { similar },
                    "opposite": if no_synonyms { Vec::<Value>::new() } else { opposite },
                })
            })
            .collect();
        out.insert("synonyms".to_string(), json!(targets));
    }
    if chosen.iter().any(|e| e == "sorting") {
        let groups = if has("FAKE_VAGUE_GROUPS") {
            ["Things", "Other words"]
        } else {
            ["Home and family", "School and work"]
        };
        let both = has("FAKE_TWO_GROUPS");
        let list: Vec<Value> = words
            .iter()
            .enumerate()
            .map(|(i, w)| {
                json!({
                    "word": w,
                    "group": groups[i % 2],
                    "reason": format!("People meet it there, reason {}.", i + 1),
                    "other_group": (both && i == 0).then_some(groups[1]),
                })
            })
            .collect();
        out.insert(
            "sorting".to_string(),
            json!({ "groups": groups, "words": list }),
        );
    }
    let wants = |id: &str| chosen.iter().any(|e| e == id);
    if wants("mind_map") || wants("relation_map") {
        let shared = !has("FAKE_NO_TOPIC");
        out.insert("shares_topic".to_string(), json!(shared));
        let topic = if shared { "Our daily life" } else { "" };
        out.insert("topic".to_string(), json!(topic));
        if wants("mind_map") {
            let branches = if shared { branches(&words) } else { Vec::new() };
            out.insert("mind_map".to_string(), json!({ "branches": branches }));
        }
        if wants("relation_map") {
            let relations = if shared {
                relations(&words)
            } else {
                Vec::new()
            };
            out.insert("concept_map".to_string(), json!({ "relations": relations }));
        }
    }
    Value::Object(out)
}

/// 「請 Manna 從文章挑」: the first `count` candidates.
pub fn suggestions(ctx: &Value) -> Value {
    let count = ctx["count"].as_u64().unwrap_or(6) as usize;
    let words: Vec<Value> = strings(&ctx["candidates"])
        .into_iter()
        .take(count)
        .map(|w| json!({ "word": w, "pos": "n.", "reason_zh": "看懂這篇文章的重點需要它。" }))
        .collect();
    json!({ "words": words })
}

/// The answers to an exam paper's vocabulary questions: always (A).
pub fn exam_answers(ctx: &Value, has: &dyn Fn(&str) -> bool) -> Value {
    if has("FAKE_EXAM_FAIL") {
        return json!({ "answers": [] });
    }
    let asked = ctx["questions"].as_array().map_or(0, Vec::len);
    let answers: Vec<Value> = (1..=asked)
        .map(|index| json!({ "index": index, "answer": "A" }))
        .collect();
    json!({ "answers": answers })
}
