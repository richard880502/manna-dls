//! The fake provider's 句型學習單 (#642): content made from the pattern's fixed words, without a
//! model.
//!
//! | marker (anywhere in the request) | effect                                                |
//! |----------------------------------|-------------------------------------------------------|
//! | `FAKE_PATTERN_FAIL`              | the sheet's call delivers nothing                     |
//! | `FAKE_PATTERN_LEAK`              | a guiding question names the pattern, a check         |
//! |                                  | question and a version's support use 「S + V」         |
//!
//! Every new sentence has the fixed words in their order; the wrong sentence is one of them (of
//! the textbook's when these fill the sheet) without the first. The rule offers one sentence
//! the article does not have.

use serde_json::{json, Value};

use crate::ai::fake::support::strings;
use crate::worksheet::checks::pattern_words::{in_order, Slot};

fn fixed(ctx: &Value) -> Vec<Slot> {
    serde_json::from_value(ctx["fixed"].clone()).unwrap_or_default()
}

fn pair(question: &str, answer: &str) -> Value {
    json!({ "question": question, "answer": answer })
}

/// `sentence` without its first fixed word (its first word when the pattern has none).
fn without(sentence: &str, slots: &[Slot]) -> String {
    let is_key = |w: &str| {
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
        slots.is_empty() || slots.iter().flatten().any(|f| f.eq_ignore_ascii_case(bare))
    };
    let mut words: Vec<&str> = sentence.split_whitespace().collect();
    if let Some(at) = words.iter().position(|w| is_key(w)) {
        words.remove(at);
    }
    words.join(" ")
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
    let textbook = strings(&ctx["textbook"]);
    let from = match textbook.first() {
        Some(first) if textbook.len() + examples.len() >= 5 => first.clone(),
        _ => format!("Today {middle} we see picture 1 of try {run}."),
    };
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
        "contrast_from": from,
        "contrast": without(&from, &slots),
        "contrast_point": "This sentence has lost a key word. Put the word back.",
        "questions": [
            pair(&first, "The same words."),
            {"question":"What is the purpose of these words?", "options":["To show time","To name a place","To ask for help","To show a result"],"answer":"To show a result"},
            pair("What is missing in the last sentence?", "A key word."),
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
        "form": format!("Put \"{pattern}\" in the middle of a sentence."),
        "meaning": "It adds one more thing about the idea.",
        "function": "We use this pattern to compare two amounts.",
        "article_sentences": article,
    })
}
