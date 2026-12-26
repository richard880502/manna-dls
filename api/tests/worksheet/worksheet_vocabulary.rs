//! 單字學習單 (#642) with the fake provider: the teacher's words in, a worksheet with fixed
//! steps that teaches exactly those words out.

use crate::common;
use crate::worksheet_differentiate::assert_polite_shares;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::fixtures::last_turn;
use common::fixtures::passage;
use common::{err_message, TestApp};

/// One not in the article (protect), one without a family (umbrella).
const WORDS: [&str; 5] = ["umbrella", "neighbors", "disappear", "trust", "protect"];

async fn start(app: &TestApp, t: &str, options: Value, request: &str) -> (StatusCode, Value) {
    app.post(
        "/api/prep-sessions",
        Some(t),
        json!({
            "kind": "vocabulary",
            "material": { "title": "The Umbrella Stand", "text": passage("") },
            "options": options,
            "request": request,
        }),
    )
    .await
}

/// The worksheet a new conversation made.
async fn made(app: &TestApp, t: &str, options: Value, request: &str) -> Value {
    let (s, v) = start(app, t, options, request).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let session = app.wait_session(t, v["id"].as_i64().unwrap()).await;
    let turn = last_turn(&session);
    assert_eq!(turn["kind"], "vocabulary");
    assert_eq!(turn["status"], "done", "{turn}");
    app.wait_worksheet(t, turn["worksheet"]["id"].as_i64().unwrap())
        .await
}

fn block<'a>(state: &'a Value, step: &str) -> Option<&'a Value> {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["word_step"] == step)
}

fn steps(state: &Value) -> Vec<&str> {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["word_step"].as_str().unwrap())
        .collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap().to_string())
        .collect()
}

/// The rating tables, the word table, the sentence task and the settings list the same words.
fn assert_same_words(state: &Value, words: &[&str]) {
    assert_eq!(
        strings(&state["content"]["chosen"]["settings"]["words"]),
        words
    );
    for step in ["rate", "rate_again"] {
        let rows = &block(state, step).unwrap()["items"][0]["table"]["row_labels"];
        assert_eq!(strings(rows), words, "{step}");
    }
    let table: Vec<String> = block(state, "guess").unwrap()["vocabulary"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["word"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(table, words);
    let write = block(state, "write").unwrap()["items"].as_array().unwrap();
    assert_eq!(write.len(), words.len());
    for (item, word) in write.iter().zip(words) {
        let prompt = item["prompt"].as_str().unwrap();
        assert!(prompt.contains(&format!("\"{word}\"")), "{prompt}");
    }
}

/// The lines of the list of phrases: each phrase and its sentence with the source.
fn phrase_lines(chunks: &Value) -> Vec<(String, String)> {
    chunks["scaffolds"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["content"].as_str().unwrap().lines())
        .map(|line| {
            let (form, sentence) = line.split_once(" — ").unwrap();
            (form.to_string(), sentence.to_string())
        })
        .collect()
}

/// `n` different words of letters only.
fn many_words(n: u8) -> Vec<String> {
    (0..n)
        .map(|i| {
            let letter = |k: u8| char::from(b'a' + k);
            format!("plan{}{}", letter(i / 26), letter(i % 26))
        })
        .collect()
}

/// The vocabulary part of an invented exam paper; the fake provider answers (A) to every
/// question. Two questions have their options below, one of them on two lines.
const EXAM: &str = "一、詞彙題

1. Mia wants a ______ answer, so she checks every number twice. (A) precise (B) sleepy (C) purple (D) empty

2. The old bridge was ______ , so nobody could cross it after the storm. (A) damaged (B) polite (C) frozen (D) early

3. Ben felt ______ when he sang. The crowd clapped for his first song.

(A) confident (B) narrow (C) hourly (D) absent

4. The shop will ______ the broken lamp with a new one. (A) replace (B) whisper (C) climb (D) borrow

5. Please ______ the two maps and tell me which one is newer.

(A) compare (B) sneeze

(C) forgive (D) knit

6. Morning fog can ______ in a few minutes when the sun is strong. (A) disappear (B) apologize (C) vote (D) lend

7. The museum is ______ to visitors from Tuesday to Sunday. (A) available (B) jealous (C) thirsty (D) loud

8. Our coach gave us ______ advice before the final match. (A) helpful (B) rotten (C) distant (D) square

9. The new law will ______ old trees in the park. (A) protect (B) advise (C) invite (D) dream

10. Everyone must ______ their shoes before they enter the hall. (A) inspect (B) swallow (C) deny (D) boil

二、閱讀測驗

Many visitors walk through the garden behind the museum. They often ______ and ______ there.";

const ANSWERS: [&str; 10] = [
    "precise",
    "damaged",
    "confident",
    "replace",
    "compare",
    "disappear",
    "available",
    "helpful",
    "protect",
    "inspect",
];

fn chinese(text: &str) -> bool {
    text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
}

/// Every text the student sheet prints.
fn student_texts(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| student_texts(x, out)),
        Value::Object(o) => o
            .iter()
            // Names the editor uses, not text on paper.
            .filter(|(k, _)| !["answer_format", "kind", "id", "title"].contains(&k.as_str()))
            .for_each(|(_, x)| student_texts(x, out)),
        _ => {}
    }
}

fn assert_student_sheet(sheet: &Value) {
    let mut texts = Vec::new();
    student_texts(&sheet["blocks"], &mut texts);
    student_texts(&sheet["end_words"], &mut texts);
    student_texts(&sheet["objectives"], &mut texts);
    for t in &texts {
        // Only what says which sentences Manna wrote.
        let t = t.replace("（AI 編寫）", "");
        assert!(!chinese(&t), "Chinese on the student sheet: {t}");
        assert!(!t.to_lowercase().contains("copy"), "{t}");
    }
    for b in sheet["blocks"].as_array().unwrap() {
        assert!(b.get("teacher_notes").is_none_or(Value::is_null), "{b}");
        for i in b["items"].as_array().unwrap() {
            assert!(i.get("answer").is_none_or(Value::is_null), "{i}");
            assert!(i.get("evidence").is_none_or(Value::is_null), "{i}");
        }
    }
}

/// The right choice is not always in the same place.
fn assert_choices_move(state: &Value) {
    let items = block(state, "guess").unwrap()["items"].as_array().unwrap();
    let places: Vec<usize> = items
        .iter()
        .map(|i| {
            strings(&i["options"])
                .iter()
                .position(|o| *o == i["answer"].as_str().unwrap())
                .unwrap()
        })
        .collect();
    assert!(places.iter().any(|p| *p != places[0]), "{places:?}");
}

#[tokio::test]
async fn the_words_become_a_worksheet_with_fixed_steps() {
    let app = test_app!();
    let t = app.teacher("T-VOC-1", "general").await;
    let state = made(&app, &t, json!({ "words": WORDS }), "").await;
    let id = state["id"].as_i64().unwrap();

    assert_eq!(state["settings"]["output"], "vocabulary");
    assert_eq!(
        state["content"]["chosen"]["settings"]["words"],
        json!(WORDS)
    );
    assert_eq!(state["title"], "The Umbrella Stand: Vocabulary");
    assert_eq!(state["filename"], "The Umbrella Stand 單字學習單");
    assert_eq!(state["content"]["vocabulary_at_end"], true);
    assert_eq!(
        steps(&state),
        [
            "rate",
            "guess",
            "family",
            "chunks",
            "write",
            "share",
            "rate_again"
        ]
    );
    assert_same_words(&state, &WORDS);
    assert_choices_move(&state);
    let titles: Vec<&str> = state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        titles[0],
        "Part A · Before You Start: How Well Do You Know These Words?"
    );
    assert_eq!(titles[1], "Part B · Guess the Meaning");
    assert_eq!(titles[6], "Part G · Check Yourself Again");
    assert_eq!(
        state["content"]["objectives"][0]["student_facing_en"],
        "I can explain and use these words: umbrella, neighbors, disappear, trust, protect."
    );
    assert!(
        state["content"]["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "文章裡沒有「protect」，例句由 AI 編寫。"),
        "{}",
        state["content"]["notices"]
    );

    // Guess: one question per word, with the article's sentence.
    let guess = block(&state, "guess").unwrap();
    let items = guess["items"].as_array().unwrap();
    assert_eq!(items.len(), WORDS.len());
    for (item, word) in items.iter().zip(WORDS) {
        let prompt = item["prompt"].as_str().unwrap();
        assert!(prompt.contains(&format!("\"{word}\"")), "{prompt}");
        assert!(
            prompt.contains(&format!(
                "Which word helps you guess what \"{word}\" means here?"
            )),
            "{prompt}"
        );
        assert_eq!(item["answer_format"], "選擇題");
        // Three words of the sentence itself.
        let options = strings(&item["options"]);
        assert_eq!(options.len(), 3);
        for option in &options {
            assert!(prompt.contains(option.as_str()), "{option}: {prompt}");
            assert_ne!(option, word);
        }
    }
    let written = items[4]["prompt"].as_str().unwrap();
    assert!(written.contains("\"（AI 編寫）"), "{written}");
    // Two sentences of the article show nothing of the word: Manna's own in the question, the
    // article's in the word list.
    let (written, why) = guess["teacher_notes"]
        .as_str()
        .unwrap()
        .split_once("\numbrella → ")
        .unwrap();
    assert!(why.contains("\ntrust → "), "{why}");
    assert_eq!(
        written,
        "文章裡沒有「protect」，例句由 AI 編寫。\n\
         「neighbors」「trust」：文章裡的句子沒有線索可以猜意思，猜意思題改用 AI 編寫的句子。"
    );
    assert!(items[1]["prompt"].as_str().unwrap().contains("（AI 編寫）"));
    assert_eq!(
        guess["vocabulary"][1]["context"],
        "Her neighbors laughed at the idea."
    );
    assert!(items[0]["prompt"]
        .as_str()
        .unwrap()
        .contains("Mrs. Lin put an umbrella stand outside her shop"));

    // Family: only words with a family the dictionary confirms; banana never passes.
    let family = block(&state, "family").unwrap();
    let scaffolds = family["scaffolds"].as_array().unwrap();
    for scaffold in scaffolds {
        let text = scaffold["content"].as_str().unwrap();
        assert!(
            !text.contains("umbrella") && !text.contains("banana"),
            "{text}"
        );
    }

    let protect = scaffolds
        .iter()
        .find(|scaffold| {
            scaffold["content"]
                .as_str()
                .is_some_and(|text| text.contains("protect"))
        })
        .expect("protect card among all scaffolds");

    let box_text = protect["content"].as_str().unwrap();
    assert!(box_text.contains("protect"), "{box_text}");
    for item in family["items"].as_array().unwrap() {
        assert!(item["prompt"].as_str().unwrap().contains("______"));
        assert!(strings(&item["options"]).contains(&item["answer"].as_str().unwrap().to_string()));
    }

    // Chunks: a phrase of the article for each word, and for protect one of the corpora with its
    // source; then the words to match with them.
    let chunks = block(&state, "chunks").unwrap();
    let lines = phrase_lines(chunks);
    assert_eq!(lines.len(), WORDS.len(), "{lines:?}");
    for (form, sentence) in &lines[..4] {
        assert!(passage("").contains(form), "{form}");
        assert!(passage("").contains(sentence), "{sentence}");
    }
    let (form, sentence) = &lines[4];
    assert_eq!(form, "protect someone from");
    assert!(sentence.ends_with(", CC BY 2.0 FR）"), "{sentence}");
    let notes = chunks["teacher_notes"].as_str().unwrap();
    assert!(
        notes.starts_with("「protect」的片語和例句不是出自教材。\n出處："),
        "{notes}"
    );
    let set = &chunks["items"].as_array().unwrap()[..];
    assert_eq!(set.len(), 1);
    assert_eq!(set[0]["answer_format"], "配對題");
    let prompt = set[0]["prompt"].as_str().unwrap();
    assert_eq!(prompt.matches("______").count(), WORDS.len(), "{prompt}");
    for (form, _) in &lines {
        assert!(!prompt.contains(form.as_str()), "{form}: {prompt}");
    }
    let mut words = strings(&set[0]["options"]);
    assert_ne!(words, WORDS, "in the order of the gaps");
    words.sort();
    assert_eq!(
        words,
        ["disappear", "neighbors", "protect", "trust", "umbrella"]
    );
    assert_eq!(
        set[0]["answer"],
        "1 → umbrella, 2 → neighbors, 3 → disappear, 4 → trust, 5 → protect"
    );

    let student = app.sheet(&t, id, "standard", "student").await;
    assert_student_sheet(&student);
    let end: Vec<&str> = student["end_words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["word"].as_str().unwrap())
        .collect();
    assert_eq!(end, WORDS);
    let share = &student["blocks"][5]["items"][0];
    assert_eq!(share["lines"], 0);
    // As many words as the task asks for, a line for each part (#687).
    assert!(share["prompt"].as_str().unwrap().starts_with("Choose two"));
    let frame = share["frame"].as_str().unwrap();
    let lines: Vec<&str> = frame.lines().collect();
    assert_eq!(lines.len(), 6, "{frame}");
    assert_eq!(
        lines[0],
        "Hi, ______. I'd like to share two words with you."
    );
    assert!(lines[2].starts_with("My second word is ______. It means"));
    assert_eq!(lines[4], "Now it's your turn. What are your two words?");
    let teacher = app.sheet(&t, id, "standard", "teacher").await;
    let text = teacher.to_string();
    assert!(text.contains("I think about trust every day."), "{text}");

    // The calls: two chunks of words and the pairs, no judge, no pictures.
    let modules: Vec<String> = sqlx::query_scalar(
        "SELECT module FROM ai_interactions
          WHERE worksheet_id = $1 AND module <> 'siop_selfcheck' ORDER BY id",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(
        modules,
        [
            "vocab_sheet_words",
            "vocab_sheet_words",
            "vocab_sheet_phrase_check"
        ]
    );

    // The editor's save keeps what says which step a block is.
    let saved = app
        .save_worksheet(&t, id, json!({ "content": state["content"] }))
        .await;
    assert_eq!(steps(&saved), steps(&state));

    for format in ["docx", "pdf"] {
        for audience in ["student", "teacher"] {
            let r = app
                .export_worksheet(&t, id, format, "standard", audience)
                .await;
            assert!(r.body.len() > 1000);
        }
    }
}

#[tokio::test]
async fn a_failing_word_stays_on_the_sheet_and_the_teacher_is_told() {
    let app = test_app!();
    let t = app.teacher("T-VOC-2", "general").await;
    let state = made(&app, &t, json!({ "words": WORDS }), "FAKE_WORD_BAD:trust").await;
    assert_same_words(&state, &WORDS);
    let notices = state["content"]["notices"].to_string();
    assert!(notices.contains("「trust」沒有產生"), "{notices}");
    // Its sentence is still there to guess from, with an open question.
    let guess = block(&state, "guess").unwrap()["items"].as_array().unwrap();
    assert_eq!(guess.len(), WORDS.len());
    assert_eq!(guess[3]["answer_format"], "簡答題");
    assert!(guess[3]["prompt"]
        .as_str()
        .unwrap()
        .ends_with("What does \"trust\" mean here? Which words helped you?"));
    let write = &block(&state, "write").unwrap()["items"][3]["prompt"];
    assert_eq!(write, "Write your own sentence with \"trust\".");

    // A whole call fails: its words are still on the sheet.
    let state = made(
        &app,
        &t,
        json!({ "words": WORDS }),
        "FAKE_WORDS_FAIL:protect",
    )
    .await;
    assert_same_words(&state, &WORDS);
    let notices = state["content"]["notices"].to_string();
    assert!(
        notices.contains("「protect」的練習沒有產生成功"),
        "{notices}"
    );
    let id = state["id"].as_i64().unwrap();
    assert_student_sheet(&app.sheet(&t, id, "standard", "student").await);

    // Every call fails: still a sheet to work with, and the run says why.
    let state = made(&app, &t, json!({ "words": ["trust"] }), "FAKE_ERROR").await;
    assert_same_words(&state, &["trust"]);
    let step = state["progress"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "words")
        .unwrap();
    assert_eq!(step["status"], "failed", "{step}");
}

#[tokio::test]
async fn the_extras_are_added_in_order_and_a_block_can_be_made_again() {
    let app = test_app!();
    let t = app.teacher("T-VOC-3", "general").await;
    let options = json!({
        "words": WORDS,
        // The mind map by the id it had before #687, too.
        "word_extras": ["relation_map", "concept_map", "synonyms", "sorting", "synonyms"],
    });
    let state = made(&app, &t, options, "").await;
    let id = state["id"].as_i64().unwrap();
    assert_eq!(
        state["settings"]["word_extras"],
        json!(["synonyms", "sorting", "mind_map", "relation_map"])
    );
    assert_eq!(
        steps(&state),
        [
            "rate",
            "guess",
            "family",
            "chunks",
            "synonyms",
            "sorting",
            "mind_map",
            "relation_map",
            "write",
            "share",
            "rate_again"
        ]
    );
    for (step, name, kind) in [
        ("mind_map", "Make a Mind Map", "mind_map"),
        ("relation_map", "Make a Concept Map", "concept_map"),
    ] {
        let b = block(&state, step).unwrap();
        assert_eq!(b["items"][0]["organizer"]["type"], kind);
        assert!(b["title"].as_str().unwrap().ends_with(name), "{b}");
    }
    assert_student_sheet(&app.sheet(&t, id, "standard", "student").await);

    let mut last = state.clone();
    for step in [
        "rate",
        "guess",
        "family",
        "chunks",
        "sorting",
        "mind_map",
        "relation_map",
        "write",
        "share",
    ] {
        let old = block(&last, step).unwrap().clone();
        let next = app
            .regenerate_block(&t, id, old["id"].as_str().unwrap())
            .await;
        assert_eq!(
            next["version_no"],
            last["version_no"].as_i64().unwrap() + 1,
            "{step}"
        );
        let new = block(&next, step).unwrap();
        assert_eq!(new["id"], old["id"]);
        assert_eq!(new["title"], old["title"], "{step}");
        assert_eq!(steps(&next), steps(&state), "{step}");
        assert_same_words(&next, &WORDS);
        last = next;
    }
    // rate and share are rebuilt without a model call.
    let calls: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_interactions WHERE worksheet_id = $1 AND module = 'vocab_sheet_words'",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(calls, 2 + 4 * 2);

    // New words in the settings wait for a whole generation: a block made again keeps to the
    // sheet's own, so its lists agree.
    app.save_worksheet(&t, id, json!({ "settings": { "words": ["shop", "rain"] } }))
        .await;
    for step in ["guess", "rate", "write"] {
        let old = block(&last, step).unwrap()["id"].as_str().unwrap();
        last = app.regenerate_block(&t, id, old).await;
        assert_same_words(&last, &WORDS);
    }
    assert_eq!(last["settings"]["words"], json!(["shop", "rain"]));
}

#[tokio::test]
async fn synonym_review_stays_disabled_until_teacher_approval() {
    let app = test_app!();
    let t = app.teacher("T-SYN-1", "general").await;
    let state = made(
        &app,
        &t,
        json!({
            "words": ["potential", "retirement"],
            "word_extras": ["synonyms"],
        }),
        "",
    )
    .await;
    let id = state["id"].as_i64().unwrap();

    let syn = block(&state, "synonyms").unwrap().clone();
    assert_eq!(syn["enabled"], json!(false), "{syn}");
    assert!(syn["items"].as_array().unwrap().is_empty(), "{syn}");
    assert!(
        syn.get("scaffolds")
            .is_none_or(|v| v.is_null() || v.as_array().is_some_and(|a| a.is_empty())),
        "{syn}"
    );

    let rows = syn["synonym_review"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{syn}");
    assert_eq!(rows[0]["word"], json!("potential"), "{rows:?}");
    assert_eq!(rows[1]["word"], json!("retirement"), "{rows:?}");
    assert_eq!(rows[0]["similar"][0]["word"], json!("possible"), "{rows:?}");
    let actual = rows[0]["opposite"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["word"] == json!("actual"))
        .expect("potential opposite actual");
    assert_eq!(actual["verified"], json!(true), "{rows:?}");
    let pension = rows[1]["similar"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["word"] == json!("pension"))
        .expect("retirement similar pension");
    assert_eq!(pension["verified"], json!(false), "{rows:?}");
    assert!(
        rows[1]["opposite"].as_array().unwrap().is_empty(),
        "{rows:?}"
    );

    for audience in ["student", "teacher"] {
        let printed = app.sheet(&t, id, "standard", audience).await.to_string();
        for forbidden in ["synonym_review", "Similar and Opposite Words", "pension"] {
            assert!(!printed.contains(forbidden), "{printed}");
        }
    }
    let saved = app
        .save_worksheet(&t, id, json!({"content":state["content"]}))
        .await;
    assert_eq!(
        block(&saved, "synonyms").unwrap()["synonym_review"],
        syn["synonym_review"]
    );
    let empty_state = made(
        &app,
        &t,
        json!({
            "words": ["potential", "retirement"],
            "word_extras": ["synonyms"],
        }),
        "FAKE_NO_SYNONYMS",
    )
    .await;
    let empty_block = block(&empty_state, "synonyms").unwrap().clone();
    assert_eq!(empty_block["enabled"], json!(false), "{empty_block}");
    let empty_rows = empty_block["synonym_review"].as_array().unwrap();
    assert_eq!(empty_rows.len(), 2, "{empty_block}");
    assert_eq!(empty_rows[0]["word"], json!("potential"), "{empty_rows:?}");
    assert_eq!(empty_rows[1]["word"], json!("retirement"), "{empty_rows:?}");
    for row in empty_rows {
        assert!(row["similar"].as_array().unwrap().is_empty(), "{row}");
        assert!(row["opposite"].as_array().unwrap().is_empty(), "{row}");
    }
}

#[tokio::test]
async fn adding_synonyms_after_creation() {
    let app = test_app!();
    let t = app.teacher("T-VOC-SYN-ADD", "general").await;
    let state = made(&app, &t, json!({"words": WORDS}), "").await;
    let id = state["id"].as_i64().unwrap();
    let next = added(&app, &t, id, json!(["synonyms"])).await;

    let pending = block(&next, "synonyms").unwrap();
    assert_eq!(pending["enabled"], json!(false));
    assert_eq!(
        pending["synonym_review"].as_array().unwrap().len(),
        WORDS.len()
    );
    assert_eq!(pending["synonym_review"][0]["word"], json!("umbrella"));
    assert_eq!(
        pending["synonym_review"][0]["context"],
        block(&state, "guess").unwrap()["vocabulary"][0]["context"]
    );
    let student = app.sheet(&t, id, "standard", "student").await;
    assert!(!student.to_string().contains("Similar and Opposite Words"));

    let mut content = next["content"].clone();
    for block_value in content["blocks"].as_array_mut().unwrap() {
        if block_value.get("synonym_review").is_some() {
            block_value
                .as_object_mut()
                .unwrap()
                .remove("synonym_review");
            block_value["enabled"] = json!(true);
            block_value["items"] = json!([{
                "id": "test-i1",
                "origin": "teacher",
                "levels": ["standard"],
                "prompt": "Write a similar word.",
                "answer_format": "表格整理",
                "table": {
                    "label_heading": "Word",
                    "row_labels": ["trust"],
                    "columns": ["Similar word"],
                    "rows": 1
                },
                "answer": "trust: faith"
            }]);
            block_value["scaffolds"] = json!([{
                "id": "test-s1",
                "origin": "teacher",
                "levels": ["standard"],
                "type": "instructional",
                "kind": "標示關鍵概念或字彙",
                "heading": "Similar words",
                "content": "faith",
                "steps": [],
                "auto": false
            }]);
            break;
        }
    }
    let saved = app
        .save_worksheet(&t, id, json!({"content": content}))
        .await;
    let teacher_sheet = app.sheet(&t, id, "standard", "teacher").await;
    assert!(teacher_sheet.to_string().contains("trust: faith"));
    let student_sheet = app.sheet(&t, id, "standard", "student").await;
    assert!(!student_sheet.to_string().contains("trust: faith"));
    assert!(student_sheet.to_string().contains("faith"));
    let syn_id = block(&saved, "synonyms").unwrap()["id"].as_str().unwrap();
    let regenerated = app.regenerate_block(&t, id, syn_id).await;
    let again = block(&regenerated, "synonyms").unwrap();
    assert_eq!(again["enabled"], false);
    assert!(again["synonym_review"].is_array());
    assert_eq!(again["items"], json!([]));
}

fn titles(state: &Value) -> Vec<&str> {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["title"].as_str().unwrap())
        .collect()
}

async fn add(app: &TestApp, t: &str, id: i64, extras: Value) -> (StatusCode, Value) {
    app.post(
        &format!("/api/worksheets/{id}/word-extras"),
        Some(t),
        json!({ "extras": extras }),
    )
    .await
}

/// 「加入」, and the worksheet when it is done.
async fn added(app: &TestApp, t: &str, id: i64, extras: Value) -> Value {
    let (s, v) = add(app, t, id, extras).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet(t, id).await
}

/// Everything of a part but the letter of its title.
fn unlettered(block: &Value) -> Value {
    let mut b = block.clone();
    let title = b["title"].as_str().unwrap();
    b["title"] = json!(title.split_once(" · ").map_or(title, |(_, name)| name));
    b
}

#[tokio::test]
async fn literal_examples_and_pending_synonyms_coexist() {
    let app = test_app!();
    let t = app.teacher("T-LIT-MIX", "general").await;
    let state = made(
        &app,
        &t,
        json!({ "words": ["consume", "umbrella"], "word_extras": ["synonyms", "literal"] }),
        "",
    )
    .await;
    let lit = block(&state, "literal").expect("literal block");
    assert_eq!(lit["items"].as_array().unwrap().len(), 2);
    let pending = block(&state, "synonyms").unwrap();
    assert_eq!(pending["enabled"], json!(false));
    assert_eq!(pending["synonym_review"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn literal_activity_teaches_known_words_and_skips_unknown_ones() {
    let app = test_app!();
    let t = app.teacher("T-LIT-A", "general").await;
    let state = made(
        &app,
        &t,
        json!({ "words": ["consume", "zzunknown"], "word_extras": ["literal"] }),
        "",
    )
    .await;
    let lit = block(&state, "literal").expect("literal block");
    assert_eq!(lit["items"].as_array().unwrap().len(), 1);
    let item = &lit["items"][0];
    let prompt = item["prompt"].as_str().unwrap_or_default();
    assert!(
        prompt.contains("consumed 82 kg of rice") && prompt.contains("Global Voices"),
        "{prompt}"
    );
    assert!(
        prompt.contains("Tom was consumed by hatred.") && prompt.contains("Tatoeba"),
        "{prompt}"
    );
    let text = item["answer"].as_str().unwrap();
    assert!(
        text.contains("A: literal") && text.contains("B: metaphorical") && chinese(text),
        "{text}"
    );
    let id = state["id"].as_i64().unwrap();
    assert_student_sheet(&app.sheet(&t, id, "standard", "student").await);
    let teacher = app.sheet(&t, id, "standard", "teacher").await;
    assert!(teacher.to_string().contains(text));
    assert!(
        !prompt.contains("A: literal") && !prompt.contains("B: metaphorical"),
        "{prompt}"
    );
    let notices = strings(&state["content"]["notices"]);
    assert!(
        notices.iter().any(|n| n.contains("zzunknown")),
        "{notices:?}"
    );

    let base = made(&app, &t, json!({ "words": ["consume"] }), "").await;
    assert!(block(&base, "literal").is_none());
    let base_id = base["id"].as_i64().unwrap();
    let after = added(&app, &t, base_id, json!(["literal"])).await;
    assert_eq!(
        block(&after, "literal").unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for step in steps(&base) {
        assert_eq!(
            unlettered(block(&after, step).unwrap()),
            unlettered(block(&base, step).unwrap())
        );
    }
    let old = block(&after, "literal").unwrap();
    let next = app
        .regenerate_block(&t, base_id, old["id"].as_str().unwrap())
        .await;
    assert_eq!(
        next["version_no"],
        after["version_no"].as_i64().unwrap() + 1
    );
    assert_eq!(
        block(&next, "literal").unwrap()["items"][0]["prompt"],
        prompt
    );
    let calls: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_interactions WHERE worksheet_id = $1 AND module = 'vocab_sheet_extras'",
    )
    .bind(base_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(calls, 0);
}

#[tokio::test]
async fn literal_activity_is_not_made_when_no_word_is_supported() {
    let app = test_app!();
    let t = app.teacher("T-LIT-B", "general").await;
    let state = made(
        &app,
        &t,
        json!({ "words": ["zzunknown", "qwerty"], "word_extras": ["literal"] }),
        "",
    )
    .await;
    let id = state["id"].as_i64().unwrap();
    assert!(block(&state, "literal").is_none());
    assert!(!steps(&state).contains(&"literal"));
    let notices = strings(&state["content"]["notices"]);
    assert!(
        notices
            .iter()
            .any(|n| n.contains("zzunknown") && n.contains("qwerty")),
        "{notices:?}"
    );

    let (s, _) = add(&app, &t, id, json!(["literal"])).await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let same = app.wait_worksheet(&t, id).await;
    assert_eq!(same["version_no"], state["version_no"]);
    let step = same["progress"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "word_extras")
        .unwrap();
    assert_eq!(step["status"], "failed", "{step}");
    assert!(step.to_string().contains("zzunknown"), "{step}");
}

#[tokio::test]
async fn activities_are_added_to_a_finished_sheet_and_nothing_else_changes() {
    let app = test_app!();
    let t = app.teacher("T-VOC-8", "general").await;
    let state = made(&app, &t, json!({ "words": WORDS }), "").await;
    let id = state["id"].as_i64().unwrap();

    // The teacher changes a part and adds one before the activities are asked for.
    let mut content = state["content"].clone();
    content["blocks"][1]["instructions"] = json!("Work with a partner.");
    let mut own = content["blocks"][0].clone();
    own["id"] = json!("mine");
    own["title"] = json!("My own part");
    own.as_object_mut().unwrap().remove("word_step");
    own["items"] = json!([]);
    content["blocks"].as_array_mut().unwrap().insert(4, own);
    let before = app
        .save_content(&t, id, &content, &state["version_no"])
        .await;
    assert_eq!(titles(&before)[4], "My own part");

    let after = added(&app, &t, id, json!(["relation_map", "sorting"])).await;
    assert_eq!(
        after["version_no"],
        before["version_no"].as_i64().unwrap() + 1,
        "one version"
    );
    assert_eq!(
        titles(&after),
        [
            "Part A · Before You Start: How Well Do You Know These Words?",
            "Part B · Guess the Meaning",
            "Part C · Word Parts and Word Families",
            "Part D · Words That Go Together",
            "Part E · Sort the Words",
            "Part F · Make a Concept Map",
            "My own part",
            "Part H · Write Your Own Sentences",
            "Part I · Share with a Partner",
            "Part J · Check Yourself Again",
        ]
    );
    let old: Vec<Value> = before["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(unlettered)
        .collect();
    let kept: Vec<Value> = after["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| !["sorting", "relation_map"].contains(&b["word_step"].as_str().unwrap_or("")))
        .map(unlettered)
        .collect();
    assert_eq!(kept, old);
    let extras = json!(["sorting", "relation_map"]);
    assert_eq!(after["settings"]["word_extras"], extras);
    assert_eq!(
        after["content"]["chosen"]["settings"]["word_extras"],
        extras
    );
    assert_eq!(after["settings"]["words"], json!(WORDS));
    assert_same_words(&after, &WORDS);
    for (level, audience) in [("standard", "student"), ("standard", "teacher")] {
        for format in ["docx", "pdf"] {
            app.export_worksheet(&t, id, format, level, audience).await;
        }
    }
    let student = app.sheet(&t, id, "standard", "student").await;
    assert_student_sheet(&student);
    let map = &student["blocks"][5];
    assert_eq!(map["items"][0]["organizer"]["type"], "concept_map");
    assert!(!map.to_string().contains("a plan for day"), "{map}");
    let teacher = app.sheet(&t, id, "standard", "teacher").await;
    assert_eq!(
        teacher["blocks"][5]["items"][1]["answer"],
        "Umbrella needs a plan for day 1."
    );
    // Only the extras were asked for: no word was written again.
    let calls: Vec<String> = sqlx::query_scalar(
        "SELECT module FROM ai_interactions WHERE worksheet_id = $1 AND module LIKE 'vocab_sheet%'
          ORDER BY id DESC LIMIT 2",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(calls, ["vocab_sheet_extras", "vocab_sheet_phrase_check"]);

    // Back to the version before: the parts are off the sheet, and can be added again.
    let (s, v) = app
        .post(
            &format!(
                "/api/worksheets/{id}/versions/{}/restore",
                before["version_no"]
            ),
            Some(&t),
            json!({ "base_version_no": after["version_no"] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, back) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    assert_eq!(titles(&back), titles(&before));
    let again = added(&app, &t, id, json!(["sorting"])).await;
    assert_ne!(
        block(&again, "sorting").unwrap()["id"],
        block(&after, "sorting").unwrap()["id"],
        "a part added again has a history of its own"
    );

    // Taken off by hand, and added again.
    let mut content = again["content"].clone();
    content["blocks"]
        .as_array_mut()
        .unwrap()
        .retain(|b| b["word_step"] != "sorting");
    app.save_content(&t, id, &content, &again["version_no"])
        .await;
    let again = added(&app, &t, id, json!(["sorting"])).await;
    assert_eq!(titles(&again)[4], "Part E · Sort the Words");
}

#[tokio::test]
async fn activities_are_refused_when_there_is_nothing_to_add() {
    let app = test_app!();
    let t = app.teacher("T-VOC-9", "general").await;
    let options = json!({ "words": WORDS, "word_extras": ["sorting"] });
    let state = made(&app, &t, options, "").await;
    let id = state["id"].as_i64().unwrap();
    for (extras, why) in [
        (json!([]), "請先勾選要加的活動。"),
        (json!(["sorting"]), "你選的活動已經在學習單上了。"),
    ] {
        let (s, v) = add(&app, &t, id, extras).await;
        assert_eq!((s, err_message(&v)), (StatusCode::BAD_REQUEST, why));
    }
    let other = app.teacher("T-VOC-10", "general").await;
    let (s, _) = add(&app, &other, id, json!(["mind_map"])).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // One run at a time: what a second request asks for is not lost silently.
    app.save_worksheet(&t, id, json!({ "request": "FAKE_SLOW" }))
        .await;
    let (s, v) = add(&app, &t, id, json!(["mind_map"])).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    assert_eq!(v["running"], true);
    let (s, v) = add(&app, &t, id, json!(["relation_map"])).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(err_message(&v), "學習單正在產生，等它做完再加活動。");
    // Nor can the teacher's own change be lost: the sheet takes none until the run is done.
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "content": state["content"], "base_version_no": state["version_no"] }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    let done = app.wait_worksheet(&t, id).await;
    assert!(block(&done, "mind_map").is_some());
    assert!(block(&done, "relation_map").is_none());
}

#[tokio::test]
async fn words_without_a_common_topic_get_no_map_and_the_teacher_is_told() {
    let app = test_app!();
    let t = app.teacher("T-VOC-11", "general").await;
    let all = json!(["sorting", "mind_map", "relation_map"]);
    let options = json!({ "words": WORDS, "word_extras": all });
    let state = made(&app, &t, options, "FAKE_NO_TOPIC").await;
    let id = state["id"].as_i64().unwrap();
    assert!(block(&state, "sorting").is_some());
    assert!(block(&state, "mind_map").is_none() && block(&state, "relation_map").is_none());
    let told = |state: &Value| strings(&state["content"]["notices"]);
    let mind = "這些字沒有共同的主題，這次沒有做心智圖。".to_string();
    let concept = "這些字沒有共同的主題，這次沒有做概念圖。".to_string();
    assert!(told(&state).contains(&mind) && told(&state).contains(&concept));
    // The run did what it could: nothing failed.
    let steps = state["progress"]["steps"].as_array().unwrap();
    assert!(steps.iter().all(|s| s["status"] != "failed"), "{steps:?}");

    // Asked for again with the same words: the sheet stays as it is, and the step says why.
    let (s, _) = add(&app, &t, id, json!(["mind_map"])).await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let same = app.wait_worksheet(&t, id).await;
    assert_eq!(same["version_no"], state["version_no"]);
    let step = same["progress"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "word_extras")
        .unwrap();
    assert_eq!(step["status"], "failed", "{step}");
    assert!(step.to_string().contains(&mind), "{step}");

    // Once it is made, what was said about it is gone; the other map's note stays.
    app.save_worksheet(&t, id, json!({ "request": "" })).await;
    let next = added(&app, &t, id, json!(["mind_map"])).await;
    assert!(block(&next, "mind_map").is_some());
    assert!(!told(&next).contains(&mind) && told(&next).contains(&concept));
}

#[tokio::test]
async fn a_sorting_with_two_defensible_groups_asks_for_reasons() {
    let app = test_app!();
    let t = app.teacher("T-VOC-12", "general").await;
    let options = json!({ "words": WORDS, "word_extras": ["sorting"] });
    let state = made(&app, &t, options.clone(), "FAKE_TWO_GROUPS").await;
    let items = &block(&state, "sorting").unwrap()["items"];
    assert_eq!(items[1]["prompt"], "Write one reason for each group.");
    let key = items[0]["answer"].as_str().unwrap();
    assert!(
        key.ends_with("Also accepted: umbrella in School and work"),
        "{key}"
    );
    // Names that say nothing are asked for again, and told when they stay.
    let state = made(&app, &t, options, "FAKE_VAGUE_GROUPS").await;
    let notices = state["content"]["notices"].to_string();
    assert!(notices.contains("分類裡的「Things」不夠清楚"), "{notices}");
    let asked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ai_interactions WHERE worksheet_id = $1 AND module = 'vocab_sheet_extras'",
    )
    .bind(state["id"].as_i64().unwrap())
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(asked, 2, "the first answer and one repair");
}

#[tokio::test]
async fn a_sheet_from_before_the_mind_map_had_its_name_still_works() {
    let app = test_app!();
    let t = app.teacher("T-VOC-13", "general").await;
    let options = json!({ "words": WORDS, "word_extras": ["mind_map"] });
    let state = made(&app, &t, options, "").await;
    let id = state["id"].as_i64().unwrap();
    // As it was stored: the old id everywhere, and the old name on the sheet.
    for sql in [
        "UPDATE worksheets SET settings = replace(settings::text, 'mind_map', 'concept_map')::jsonb
          WHERE id = $1",
        r#"INSERT INTO worksheet_versions (worksheet_id, version_no, content, cause)
           SELECT worksheet_id, version_no + 1, replace(replace(replace(content::text,
              '"word_step": "mind_map"', '"word_step": "concept_map"'),
              '["mind_map"]', '["concept_map"]'), 'Make a Mind Map', 'Make a Concept Map')::jsonb,
              'edit'
             FROM worksheet_versions WHERE worksheet_id = $1 ORDER BY version_no DESC LIMIT 1"#,
    ] {
        let done = sqlx::query(sql).bind(id).execute(&app.db).await.unwrap();
        assert!(done.rows_affected() > 0);
    }
    let stored: String = sqlx::query_scalar(
        "SELECT content::text FROM worksheet_versions WHERE worksheet_id = $1
          ORDER BY version_no DESC LIMIT 1",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(stored.contains(r#""word_step": "concept_map""#));
    assert!(!stored.contains(r#""word_step": "mind_map""#));

    let (_, old) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    let map = block(&old, "mind_map").expect("read as the mind map");
    assert_eq!(map["title"], "Part E · Make a Concept Map");
    assert_eq!(map["items"][0]["organizer"]["type"], "mind_map");
    assert_eq!(old["settings"]["word_extras"], json!(["mind_map"]));
    for format in ["docx", "pdf"] {
        app.export_worksheet(&t, id, format, "standard", "student")
            .await;
    }

    // The new concept map is another activity, beside it.
    let next = added(&app, &t, id, json!(["relation_map"])).await;
    assert_eq!(titles(&next)[4], "Part E · Make a Concept Map");
    assert_eq!(titles(&next)[5], "Part F · Make a Concept Map");
    assert_eq!(
        next["settings"]["word_extras"],
        json!(["mind_map", "relation_map"])
    );
    // Made again, the old one is a mind map by name as well.
    let map_id = map["id"].as_str().unwrap();
    let again = app.regenerate_block(&t, id, map_id).await;
    assert_eq!(titles(&again)[4], "Part E · Make a Mind Map");
    assert_eq!(steps(&again), steps(&next));
}

#[tokio::test]
async fn a_differentiated_vocabulary_sheet_keeps_the_rating_and_sharing() {
    let app = test_app!();
    let t = app.teacher("T-VOC-4", "general").await;
    let state = made(&app, &t, json!({ "words": WORDS }), "").await;
    let id = state["id"].as_i64().unwrap();
    let next = app.differentiate(&t, id).await;
    assert_eq!(
        next["content"]["levels"],
        json!(["basic", "standard", "advanced"])
    );
    assert_same_words(&next, &WORDS);
    for step in ["rate", "chunks", "share", "rate_again"] {
        for item in block(&next, step).unwrap()["items"].as_array().unwrap() {
            assert!(item.get("tiers").is_none_or(|t| t == &json!([])), "{item}");
        }
    }
    let printed = |sheet: &Value, at: usize| sheet["blocks"][at].clone();
    let mut sheets = Vec::new();
    for level in ["basic", "standard", "advanced"] {
        let student = app.sheet(&t, id, level, "student").await;
        assert_student_sheet(&student);
        sheets.push(student);
    }
    for at in [0, 3, 5, 6] {
        assert_eq!(printed(&sheets[0], at), printed(&sheets[1], at), "{at}");
        assert_eq!(printed(&sheets[2], at), printed(&sheets[1], at), "{at}");
    }
    // 猜意思 quotes the text and its choices are words of the quote: only the help differs.
    for at in 0..WORDS.len() {
        for key in ["prompt", "options"] {
            let guess = |sheet: usize| sheets[sheet]["blocks"][1]["items"][at][key].clone();
            assert_eq!(guess(0), guess(1), "{key}");
            assert_eq!(guess(2), guess(1), "{key}");
        }
    }
    assert_ne!(
        sheets[0]["blocks"][4]["items"][0]["prompt"],
        sheets[1]["blocks"][4]["items"][0]["prompt"]
    );

    // The sentences are the students' own: no frame has the word, or a sentence to fill in.
    let write = block(&next, "write").unwrap();
    for (item, word) in write["items"].as_array().unwrap().iter().zip(WORDS) {
        let tiers = &item["tiers"];
        let shares = [
            &tiers[0]["share"],
            &tiers[1]["share"],
            &item["suggested_share"],
        ]
        .map(|s| s.as_str().unwrap());
        for share in shares {
            assert!(share.contains("My sentence is ___"), "{share}");
            assert!(!share.contains(word), "{share}");
        }
        assert!(tiers[0]["start"].as_array().unwrap().len() >= 2, "{item}");
    }
    for sheet in &sheets {
        assert_polite_shares(sheet);
    }

    // A block made again is in every version.
    let old = block(&next, "write").unwrap()["id"].as_str().unwrap();
    app.regenerate_block(&t, id, old).await;
    for level in ["basic", "standard", "advanced"] {
        let student = app.sheet(&t, id, level, "student").await;
        assert_eq!(
            student["blocks"][4]["items"].as_array().unwrap().len(),
            WORDS.len(),
            "{level}"
        );
    }
}

#[tokio::test]
async fn a_block_split_over_calls_gets_its_steps_from_the_first_one() {
    let app = test_app!();
    let t = app.teacher("T-VOC-8", "general").await;
    let words: Vec<&str> = WORDS.into_iter().chain(["window", "corner"]).collect();
    let state = made(&app, &t, json!({ "words": words }), "").await;
    let id = state["id"].as_i64().unwrap();
    let next = app.differentiate(&t, id).await;
    let write = block(&next, "write").unwrap()["id"].as_str().unwrap();
    let calls: Vec<Value> = sqlx::query_scalar(
        "SELECT output FROM ai_interactions
          WHERE worksheet_id = $1 AND module = 'worksheet_differentiate' ORDER BY id",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    let asked = |output: &Value| {
        let items = output["items"].as_array().unwrap();
        items
            .iter()
            .any(|i| i["id"].as_str().unwrap().starts_with(write))
    };
    let with_write: Vec<&Value> = calls.iter().filter(|o| asked(o)).collect();
    assert_eq!(with_write.len(), 2, "seven questions, five a call");
    let wrote: Vec<bool> = with_write
        .iter()
        .map(|o| {
            let steps = o["steps"].as_array();
            steps.is_some_and(|s| s.iter().any(|s| s["block"].as_str() == Some(write)))
        })
        .collect();
    assert_eq!(wrote, [true, false]);
}

/// What the teacher is told that says `about`.
fn notice<'a>(state: &'a Value, about: &str) -> Option<&'a str> {
    state["content"]["notices"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|n| n.contains(about))
}

#[tokio::test]
async fn only_pairs_with_one_answer_are_matched() {
    let app = test_app!();
    let t = app.teacher("T-PHR-1", "general").await;
    // The article has a phrase for neither: the corpora have one for trust, none for planaa.
    let words: Vec<&str> = WORDS.into_iter().chain(["planaa"]).collect();
    let state = made(
        &app,
        &t,
        json!({ "words": words }),
        "FAKE_TWO_ANSWERS:umbrella FAKE_NO_PHRASE:trust",
    )
    .await;
    let chunks = block(&state, "chunks").unwrap();
    let forms: Vec<String> = phrase_lines(chunks).into_iter().map(|l| l.0).collect();
    assert_eq!(forms.len(), 5, "{forms:?}");
    assert_eq!(forms[3..], ["trust one's gut", "protect someone from"]);
    assert!(chunks["teacher_notes"]
        .as_str()
        .unwrap()
        .starts_with("「trust」「protect」的片語和例句不是出自教材。"));
    let mut matched = strings(&chunks["items"][0]["options"]);
    matched.sort();
    assert_eq!(matched, ["disappear", "neighbors", "protect", "trust"]);
    assert_eq!(
        notice(&state, "「planaa」沒有找到常用的片語"),
        Some("「planaa」沒有找到常用的片語，沒有放進 Words That Go Together，可以自己補。")
    );
    assert_eq!(
        notice(&state, "「umbrella」的片語"),
        Some("「umbrella」的片語也可以填別的字，所以只列在片語清單裡，沒有拿來配對。")
    );

    // Too few pairs, and a check that says nothing: the list alone.
    for (words, request) in [
        (&WORDS[..2], ""),
        (&WORDS[..], "FAKE_PHRASE_CHECK_FAIL"),
        (&WORDS[..], "FAKE_NO_FIT:umbrella"),
    ] {
        let state = made(&app, &t, json!({ "words": words }), request).await;
        let chunks = block(&state, "chunks").unwrap();
        assert_eq!(phrase_lines(chunks).len(), words.len());
        assert_eq!(chunks["items"], json!([]));
        assert_eq!(
            chunks["instructions"],
            "Read each phrase aloud with your partner."
        );
        assert_eq!(
            notice(&state, "片語的配對沒有檢查成功").is_some(),
            !request.is_empty()
        );
        let id = state["id"].as_i64().unwrap();
        let printed = |sheet: &Value| {
            let blocks = sheet["blocks"].as_array().unwrap();
            let chunks = blocks.iter().find(|b| b["id"] == chunks["id"]);
            chunks.unwrap().clone()
        };
        let standard = printed(&app.sheet(&t, id, "standard", "student").await);
        assert_eq!(standard["supports"][0]["heading"], "Phrases");
        app.differentiate(&t, id).await;
        for level in ["basic", "advanced"] {
            let version = printed(&app.sheet(&t, id, level, "student").await);
            assert_eq!(version, standard, "{level}");
        }
    }
}

#[tokio::test]
async fn the_teacher_changes_the_phrases_and_the_pairs() {
    let app = test_app!();
    let t = app.teacher("T-PHR-2", "general").await;
    let state = made(&app, &t, json!({ "words": WORDS }), "").await;
    let id = state["id"].as_i64().unwrap();
    let mut content = state["content"].clone();
    let chunks = &mut content["blocks"][3];
    // One phrase deleted, one written by the teacher, whose words are a phrase themselves.
    let lines: Vec<String> = chunks["scaffolds"][0]["content"]
        .as_str()
        .unwrap()
        .lines()
        .skip(1)
        .map(str::to_string)
        .chain(["take care of a stand — She takes care of the stand.".to_string()])
        .collect();
    chunks["scaffolds"][0]["content"] = json!(lines.join("\n"));
    let item = &mut chunks["items"][0];
    let prompt = item["prompt"].as_str().unwrap();
    item["prompt"] = json!(format!("{prompt}\n6. ______ a stand"));
    item["options"]
        .as_array_mut()
        .unwrap()
        .push(json!("take care of"));
    let saved = app
        .save_content(&t, id, &content, &state["version_no"])
        .await;
    assert_eq!(phrase_lines(block(&saved, "chunks").unwrap()).len(), 5);
    let student = app.sheet(&t, id, "standard", "student").await;
    let printed = &student["blocks"][3];
    let options = strings(&printed["items"][0]["options"]);
    assert_eq!(options[5], "take care of");
    assert!(!options.iter().any(|o| o.ends_with('.')), "{options:?}");
    // Every gap has a line of its own in Word too.
    let docx = app.export_docx(&t, id, "standard", "student").await;
    assert!(docx.contains("<w:br/>"));
    let gaps = docx
        .split("<w:br/>")
        .filter(|p| p.contains("______"))
        .count();
    assert!(gaps >= 6, "{gaps}");

    // A question of another kind gets its versions; the pairs stay as they are.
    let mut content = saved["content"].clone();
    let mut own = content["blocks"][4]["items"][0].clone();
    own["id"] = json!("mine");
    content["blocks"][3]["items"]
        .as_array_mut()
        .unwrap()
        .push(own);
    app.save_content(&t, id, &content, &saved["version_no"])
        .await;
    let next = app.differentiate(&t, id).await;
    let items = &block(&next, "chunks").unwrap()["items"];
    assert_eq!(items[0]["tiers"], json!([]));
    assert_eq!(items[1]["tiers"].as_array().unwrap().len(), 2);
}

/// Before #687 the step asked for a sentence with each phrase.
#[tokio::test]
async fn a_sheet_with_the_old_phrase_questions_still_works() {
    let app = test_app!();
    let t = app.teacher("T-PHR-3", "general").await;
    let state = made(&app, &t, json!({ "words": WORDS }), "").await;
    let id = state["id"].as_i64().unwrap();
    let mut content = state["content"].clone();
    let mut item = content["blocks"][4]["items"][0].clone();
    item["id"] = json!("vs-chunks-i1");
    item["answer"] = json!("");
    let prompt = "Use the whole phrase \"put an umbrella\" to write a sentence.";
    item["prompt"] = json!(prompt);
    let old = &mut content["blocks"][3];
    old["instructions"] =
        json!("These words often go together. Use the whole phrase, not only one word.");
    old["items"] = json!([item]);
    old["scaffolds"] = json!([]);
    old["teacher_notes"] = json!("");
    let saved = app
        .save_content(&t, id, &content, &state["version_no"])
        .await;
    assert_eq!(saved["content"]["blocks"][3], content["blocks"][3]);
    let student = app.sheet(&t, id, "standard", "student").await;
    assert_eq!(student["blocks"][3]["items"][0]["prompt"], prompt);
    assert!(app
        .export_docx(&t, id, "standard", "student")
        .await
        .contains("put an umbrella"));
    let next = app.differentiate(&t, id).await;
    let tiers = &block(&next, "chunks").unwrap()["items"][0]["tiers"];
    assert_eq!(tiers.as_array().unwrap().len(), 2, "{tiers}");

    // Made again it is the new step.
    let again = app.regenerate_block(&t, id, "vs-chunks").await;
    let chunks = block(&again, "chunks").unwrap();
    assert_eq!(phrase_lines(chunks).len(), WORDS.len());
    assert_eq!(chunks["items"][0]["answer_format"], "配對題");
    assert!(chunks["teacher_notes"]
        .as_str()
        .unwrap()
        .contains("「protect」的片語和例句不是出自教材。"));
    let basic = app.sheet(&t, id, "basic", "student").await;
    assert_eq!(basic["blocks"][3]["supports"][0]["heading"], "Phrases");
}

#[tokio::test]
async fn words_are_checked_and_needed() {
    let app = test_app!();
    let t = app.teacher("T-VOC-5", "general").await;
    let (s, v) = start(&app, &t, json!({}), "").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "請先填這次要教的字。");
    let (s, v) = start(&app, &t, json!({ "words": many_words(61) }), "").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(
        err_message(&v),
        "一份最多 60 個字：每個字都要由 AI 寫題目，再多會做不完。請分成兩份。"
    );
    let (s, v) = start(&app, &t, json!({ "words": ["浪費"] }), "").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "「浪費」不是英文單字或片語。");

    // Chosen on the settings page without words.
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(&t),
            json!({
                "material": { "title": "The Umbrella Stand", "text": passage("") },
                "settings": { "output": "vocabulary" },
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(err_message(&v), "請先填這次要教的字。");

    // Words are trimmed and listed once; a session with none refuses the turn.
    let state = made(
        &app,
        &t,
        json!({ "words": [" trust ", "Trust", "give  up"] }),
        "",
    )
    .await;
    assert_eq!(state["settings"]["words"], json!(["trust", "give up"]));
    let other = app.session_with_worksheet(&t).await;
    let (_, ws) = app.get(&format!("/api/worksheets/{other}"), Some(&t)).await;
    let session = ws["prep_session_id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{session}/turns"),
            Some(&t),
            json!({ "kind": "vocabulary" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(err_message(&v), "請先填這次要教的字。");
}

#[tokio::test]
async fn manna_suggests_words_from_the_text() {
    let app = test_app!();
    let t = app.teacher("T-VOC-6", "general").await;
    let suggest = |body: Value| {
        let (app, t) = (&app, t.as_str());
        async move { app.post("/api/word-suggestions", Some(t), body).await }
    };
    let (s, v) = suggest(json!({
        "material": { "title": "The Umbrella Stand", "text": passage("") },
    }))
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["status"], "shown");
    let words = v["words"].as_array().unwrap();
    assert_eq!(words.len(), 8, "{v}");
    for w in words {
        let sentence = w["sentence"].as_str().unwrap().to_lowercase();
        assert!(sentence.contains(w["word"].as_str().unwrap()), "{w}");
        assert!(chinese(w["reason_zh"].as_str().unwrap()), "{w}");
        assert!(w.get("level").is_some() && w["pos"].is_string(), "{w}");
    }

    // As many as the teacher asks for.
    for count in [3, 9] {
        let (_, v) = suggest(json!({ "material": { "text": passage("") }, "count": count })).await;
        assert_eq!(v["words"].as_array().unwrap().len(), count, "{v}");
        assert_eq!(v["message"], Value::Null, "{v}");
    }
    for count in [0, 31] {
        let (s, v) = suggest(json!({ "material": { "text": passage("") }, "count": count })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(err_message(&v), "要挑的字數要在 1 到 30 之間。");
    }

    // Too few to choose from: all of them, without a call.
    let (_, v) = suggest(json!({ "material": { "text": "The umbrella is wet." } })).await;
    assert_eq!(v["status"], "shown", "{v}");
    assert_eq!(v["words"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["message"], "適合的字只找到 1 個，比你要的 8 個少。");
    let (_, v) = suggest(json!({ "material": { "text": "It is red. We run." } })).await;
    assert_eq!(v["words"], json!([]), "{v}");
    assert_eq!(v["message"], "這篇文章找不到適合教的字，請自己填。");

    let (_, v) = suggest(json!({ "material": { "text": passage("FAKE_ERROR") } })).await;
    assert_eq!(v["status"], "error", "{v}");
    assert!(v["message"].is_string());

    let (s, v) = suggest(json!({})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(
        err_message(&v),
        "挑單字需要教材：請上傳檔案、從教材庫選，或貼上課文。"
    );
    let logged: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM usage_logs WHERE event = 'words_suggested'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(logged, 6);
}

#[tokio::test]
async fn an_exam_papers_right_answers_are_suggested_with_the_whole_question() {
    let app = test_app!();
    let t = app.teacher("T-VOC-7", "general").await;
    let suggest = |text: String, count: usize, request: &'static str| {
        let (app, t) = (&app, t.as_str());
        async move {
            let body = json!({
                "material": { "title": "Exam", "text": text }, "count": count, "request": request,
            });
            let (s, v) = app.post("/api/word-suggestions", Some(t), body).await;
            assert_eq!(s, StatusCode::OK, "{v}");
            assert_eq!(v["status"], "shown", "{v}");
            v
        }
    };
    let named = |v: &Value| -> Vec<String> {
        let words = v["words"].as_array().unwrap();
        words
            .iter()
            .map(|w| w["word"].as_str().unwrap().to_string())
            .collect()
    };
    const JUDGED: &str = "詞彙題的正解由 AI 判斷，請看過句子再勾選。";

    // As many as there are questions: exactly their answers.
    let v = suggest(EXAM.into(), 10, "").await;
    assert_eq!(named(&v), ANSWERS);
    assert_eq!(v["message"], JUDGED);
    for w in v["words"].as_array().unwrap() {
        let sentence = w["sentence"].as_str().unwrap();
        assert!(sentence.contains(w["word"].as_str().unwrap()), "{w}");
        assert!(
            !sentence.contains("__") && !sentence.contains('('),
            "{sentence}"
        );
        assert!(chinese(w["reason_zh"].as_str().unwrap()), "{w}");
    }
    // Both sentences of a question, also with the options below it.
    assert_eq!(
        v["words"][2]["sentence"],
        "Ben felt confident when he sang. The crowd clapped for his first song."
    );
    assert_eq!(
        v["words"][4]["sentence"],
        "Please compare the two maps and tell me which one is newer."
    );

    // Fewer: answers only. More: the answers first, then other words of the paper.
    let v = suggest(EXAM.into(), 5, "").await;
    assert_eq!(v["words"].as_array().unwrap().len(), 5);
    assert!(named(&v).iter().all(|w| ANSWERS.contains(&w.as_str())));
    let v = suggest(EXAM.into(), 12, "").await;
    let words = named(&v);
    assert_eq!(words.len(), 12, "{v}");
    assert_eq!(words[..10], ANSWERS);
    assert!(!words[10..]
        .iter()
        .any(|w| ["purple", "apologize"].contains(&w.as_str())));

    // A paper the AI could not answer: its questions are left out and the teacher is told.
    let text =
        "1. FAKE_EXAM_FAIL Mia wants a ______ answer today. (A) precise (B) sleepy (C) purple\n\n\
                Many visitors walk through the beautiful garden behind the museum.";
    let v = suggest(text.into(), 2, "").await;
    assert!(!named(&v).contains(&"precise".to_string()), "{v}");
    assert_eq!(v["message"], "有 1 題詞彙題沒有判斷出正解，沒有拿來挑字。");
}

#[tokio::test]
async fn a_worksheet_from_an_exam_paper_quotes_whole_sentences() {
    let app = test_app!();
    let t = app.teacher("T-VOC-8", "general").await;
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(&t),
            json!({
                "kind": "vocabulary",
                "material": { "title": "Exam", "text": EXAM },
                "options": { "words": ["precise", "confident", "compare", "garden"] },
                "request": "",
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let session = app.wait_session(&t, v["id"].as_i64().unwrap()).await;
    let id = last_turn(&session)["worksheet"]["id"].as_i64().unwrap();
    let state = app.wait_worksheet(&t, id).await;
    let sentences = |state: &Value| -> Vec<String> {
        let words = block(state, "guess").unwrap()["vocabulary"].clone();
        let words = words.as_array().unwrap().clone();
        words
            .iter()
            .map(|w| w["context"].as_str().unwrap().to_string())
            .collect()
    };
    let expected = [
        "Mia wants a precise answer, so she checks every number twice.",
        "Ben felt confident when he sang. The crowd clapped for his first song.",
        "Please compare the two maps and tell me which one is newer.",
        "Many visitors walk through the garden behind the museum.",
    ];
    assert_eq!(sentences(&state), expected);
    // The phrases are looked for in the questions with their answers in.
    let phrases = phrase_lines(block(&state, "chunks").unwrap());
    let quoted: Vec<&str> = phrases.iter().map(|(_, s)| s.as_str()).collect();
    assert_eq!(quoted, expected);
    let printed = state["content"]["blocks"].to_string();
    for left_out in ["sleepy", "narrow", "(B)", "forgive"] {
        assert!(!printed.contains(left_out), "{left_out}");
    }
    let notices = state["content"]["notices"].to_string();
    assert!(
        notices.contains(
            "「precise」「confident」「compare」的句子取自教材的詞彙題，空格裡的答案由 AI 判斷，請看過再印。"
        ),
        "{notices}"
    );
    // The paper itself is kept as the teacher gave it.
    assert!(state["material"].to_string().contains("(B) sleepy"));

    // One step made again reads the paper the same way.
    let guess = block(&state, "guess").unwrap()["id"].as_str().unwrap();
    let again = app.regenerate_block(&t, id, guess).await;
    assert_eq!(sentences(&again), expected);
}

#[tokio::test]
async fn thirty_words_make_a_whole_worksheet() {
    let app = test_app!();
    let t = app.teacher("T-VOC-9", "general").await;
    let words = many_words(30);
    let state = made(
        &app,
        &t,
        json!({ "words": words, "word_extras": ["synonyms", "sorting", "concept_map"] }),
        "",
    )
    .await;
    let names: Vec<&str> = words.iter().map(String::as_str).collect();
    assert_same_words(&state, &names);
    assert_eq!(
        block(&state, "guess").unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        30
    );
    let id = state["id"].as_i64().unwrap();
    // The editor can save it, and it prints.
    let saved = app
        .save_worksheet(&t, id, json!({ "content": state["content"] }))
        .await;
    assert_same_words(&saved, &names);
    for format in ["docx", "pdf"] {
        let r = app
            .export_worksheet(&t, id, format, "standard", "student")
            .await;
        assert!(r.body.len() > 1000);
    }
}
