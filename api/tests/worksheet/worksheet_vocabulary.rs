//! 單字學習單 (#642) with the fake provider: the teacher's words in, a worksheet with fixed
//! steps that teaches exactly those words out.

use crate::common;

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
        assert!(!chinese(t), "Chinese on the student sheet: {t}");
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
        assert!(prompt.contains("Which words helped you?"), "{prompt}");
        assert_eq!(item["answer_format"], "選擇題");
        assert_eq!(item["options"].as_array().unwrap().len(), 3);
        // The clue is in the sentence.
        assert!(
            prompt.contains(item["evidence"].as_str().unwrap()),
            "{item}"
        );
    }
    assert_eq!(
        guess["teacher_notes"],
        "文章裡沒有「protect」，例句由 AI 編寫。"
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

    // Chunks: copied from the article.
    let chunks = block(&state, "chunks").unwrap()["items"]
        .as_array()
        .unwrap();
    assert_eq!(chunks.len(), 4, "protect has none");
    for item in chunks {
        let prompt = item["prompt"].as_str().unwrap();
        let phrase = prompt.split('"').nth(1).unwrap();
        assert!(passage("").contains(phrase), "{phrase}");
    }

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
    assert!(share["frame"]
        .as_str()
        .unwrap()
        .contains("My word is ______"));
    let teacher = app.sheet(&t, id, "standard", "teacher").await;
    let text = teacher.to_string();
    assert!(text.contains("I think about trust every day."), "{text}");

    // The calls: two chunks of words, no judge, no pictures.
    let modules: Vec<String> = sqlx::query_scalar(
        "SELECT module FROM ai_interactions
          WHERE worksheet_id = $1 AND module <> 'siop_selfcheck' ORDER BY id",
    )
    .bind(id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(modules, ["vocab_sheet_words", "vocab_sheet_words"]);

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
    assert_eq!(
        block(&state, "guess").unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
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
        "words": WORDS, "word_extras": ["concept_map", "synonyms", "sorting", "synonyms"],
    });
    let state = made(&app, &t, options, "").await;
    let id = state["id"].as_i64().unwrap();
    assert_eq!(
        state["settings"]["word_extras"],
        json!(["synonyms", "sorting", "concept_map"])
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
            "concept_map",
            "write",
            "share",
            "rate_again"
        ]
    );
    assert_eq!(
        block(&state, "concept_map").unwrap()["items"][0]["organizer"]["type"],
        "mind_map"
    );
    assert_student_sheet(&app.sheet(&t, id, "standard", "student").await);

    let mut last = state.clone();
    for step in [
        "rate", "guess", "family", "chunks", "sorting", "write", "share",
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
    for step in ["rate", "share", "rate_again"] {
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
    for at in [0, 5, 6] {
        assert_eq!(printed(&sheets[0], at), printed(&sheets[1], at), "{at}");
        assert_eq!(printed(&sheets[2], at), printed(&sheets[1], at), "{at}");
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

#[tokio::test]
async fn words_are_checked_and_needed() {
    let app = test_app!();
    let t = app.teacher("T-VOC-5", "general").await;
    let (s, v) = start(&app, &t, json!({}), "").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "請先填這次要教的字。");
    let many: Vec<String> = (0..13u8)
        .map(|i| format!("word{}", char::from(b'a' + i)))
        .collect();
    let (s, v) = start(&app, &t, json!({ "words": many }), "").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "一份單字學習單最多 12 個字，請分成兩份。");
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
    assert!((5..=8).contains(&words.len()), "{v}");
    for w in words {
        let sentence = w["sentence"].as_str().unwrap().to_lowercase();
        assert!(sentence.contains(w["word"].as_str().unwrap()), "{w}");
        assert!(chinese(w["reason_zh"].as_str().unwrap()), "{w}");
        assert!(w.get("level").is_some() && w["pos"].is_string(), "{w}");
    }

    // Too few to choose from: all of them, without a call.
    let (_, v) = suggest(json!({ "material": { "text": "The umbrella is wet." } })).await;
    assert_eq!(v["status"], "shown", "{v}");
    assert_eq!(v["words"].as_array().unwrap().len(), 1, "{v}");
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
    assert_eq!(logged, 4);
}
