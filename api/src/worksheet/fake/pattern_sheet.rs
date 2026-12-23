//! The fake provider's 句型學習單 (#642): content made from the pattern's fixed words, without a
//! model.
//!
//! | marker (anywhere in the request) | effect                                                |
//! |----------------------------------|-------------------------------------------------------|
//! | `FAKE_PATTERN_FAIL`              | the sheet's call delivers nothing                     |
//! | `FAKE_PATTERN_LEAK`              | a guiding question names the pattern, a check         |
//! |                                  | question and a version's support use 「S + V」         |
//!
//! Every new sentence has the fixed words in their order. The rule offers one sentence the
//! article does not have.

use serde_json::{json, Value};

use crate::worksheet::checks::pattern_words::{in_order, Slot};

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| w.as_str().map(str::to_string))
        .collect()
}

fn fixed(ctx: &Value) -> Vec<Slot> {
    serde_json::from_value(ctx["fixed"].clone()).unwrap_or_default()
}

fn pair(question: &str, answer: &str) -> Value {
    json!({ "question": question, "answer": answer })
}

pub fn sheet(ctx: &Value, has: &dyn Fn(&str) -> bool) -> Value {
    if has("FAKE_PATTERN_FAIL") {
        return json!({});
    }
    let pattern = ctx["pattern"].as_str().unwrap_or_default();
    let slots = fixed(ctx);
    let words: Vec<String> = slots.iter().filter_map(|s| s.first().cloned()).collect();
    let middle = words.join(" big ");
    let run = ctx["run_no"].as_i64().unwrap_or(1);
    // The article's own sentences first, then new ones.
    let mut examples: Vec<String> = strings(&ctx["sentences"])
        .into_iter()
        .filter(|s| !slots.is_empty() && in_order(s, &slots))
        .take(4)
        .collect();
    examples.extend((1..=5).map(|n| format!("Today {middle} we see picture {n} of try {run}.")));
    let leak = has("FAKE_PATTERN_LEAK");
    let first = if leak {
        format!("Can you find {pattern} here?")
    } else {
        "Which words do you see again and again?".to_string()
    };
    json!({
        "names": ["sample structure"],
        "examples": examples,
        "contrast": format!("Today we only see picture {run}."),
        "contrast_point": "This sentence only tells what we see.",
        "questions": [
            pair(&first, "The same words."),
            pair("What do they tell us about the day?", "Something about it."),
            pair("Where do they stand?", "In the middle."),
        ],
        "checks": [
            pair("Do we see a picture?", "Yes."),
            pair(if leak { "Is this S + V?" } else { "Is it one day or two?" }, "One."),
            pair("Do we see a dog?", "No."),
        ],
        "practice": [
            { "prompt": "Choose the sentence about today.",
              "options": ["Today we see it.", "We saw it last year."],
              "answer": "Today we see it." },
            { "prompt": format!("Finish the sentence: Today {middle} ______."),
              "options": [], "answer": "we see a picture" },
            { "prompt": "Finish the sentence: The shop is ______.", "options": [],
              "answer": "open" },
            { "prompt": "Write the two sentences as one: It rains. We stay in.",
              "options": [], "answer": "It rains, and we stay in." },
            { "prompt": "Change one word: The day is long.", "options": [],
              "answer": "The day is short." },
        ],
        "about_text": "Write one sentence about the text.",
        "about_me": "Write one sentence about your school day.",
        "model_answers": ["The shop helps people on rainy days.", "My school day is busy."],
    })
}

/// Two patterns from the first sentences, and one whose sentence is made up.
pub fn suggestions(ctx: &Value) -> Value {
    let mut patterns: Vec<Value> = strings(&ctx["sentences"])
        .iter()
        .take(2)
        .map(|s| {
            let start: Vec<&str> = s.split_whitespace().take(2).collect();
            json!({
                "pattern": format!("{} + …", start.join(" ")),
                "sentences": [s],
                "reason_zh": "文章用得到，寫自己的句子也常用。",
            })
        })
        .collect();
    patterns.push(json!({
        "pattern": "not in the text",
        "sentences": ["This sentence is not in the text."],
        "reason_zh": "不存在的句子。",
    }));
    json!({ "patterns": patterns })
}

pub fn rule(ctx: &Value) -> Value {
    let pattern = ctx["pattern"].as_str().unwrap_or_default();
    let words = fixed(ctx);
    let mut article: Vec<String> = strings(&ctx["sentences"])
        .into_iter()
        .filter(|s| !words.is_empty() && in_order(s, &words))
        .take(4)
        .collect();
    article.push("This sentence is not in the text.".to_string());
    json!({
        "form": format!("{pattern} (in a sentence)"),
        "meaning": "It adds one more thing about the idea.",
        "function": "say more about one idea",
        "article_sentences": article,
    })
}
