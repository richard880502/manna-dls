//! 歷屆試題例句 (#643): the search, picks resolved by the server, and both sheets. Every paper
//! here is invented.

use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::fixtures::passage;
use common::{err_message, TestApp};

const MSG_GONE: &str = "有歷屆試題的句子找不到原文了，請重新找一次。";
const MSG_MISQUOTE: &str = "歷屆試題的句子要和原文一樣，不能改寫。";
const PLANTS: &str = "Scientists found that some plants protect themselves with bitter juice.";
const NESTS: &str = "The rangers found out that two nests near the lake were empty.";
const FENCES: &str =
    "Farmers build low fences to ____ their young crops. (A) protect (B) paint (C) sell (D) count";
const HATS: &str = "Thick hats gave the workers some protection from the midday sun.";

fn paper_text() -> String {
    format!("{PLANTS}\n\n{NESTS}\n\n1. {FENCES}\n\n{HATS}")
}

/// A pasted text moved into the platform library under `category`.
async fn platform(app: &TestApp, t: &str, title: &str, category: &str, text: &str) -> i64 {
    let id = app.paste_id(t, title, text).await;
    sqlx::query("UPDATE materials SET scope = 'platform', category = $2 WHERE id = $1")
        .bind(id)
        .bind(category)
        .execute(&app.db)
        .await
        .unwrap();
    id
}

async fn search(app: &TestApp, t: &str, body: Value) -> Value {
    let (s, v) = app.post("/api/exam-sentences", Some(t), body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

fn pick(material: i64, text: &str, word: Option<&str>) -> Value {
    json!({ "material_id": material, "text": text, "word": word })
}

fn block<'a>(state: &'a Value, key: &str, step: &str) -> &'a Value {
    state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b[key] == step)
        .unwrap_or_else(|| panic!("no {step} block"))
}

async fn made(app: &TestApp, t: &str, kind: &str, options: Value) -> Value {
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(t),
            json!({
                "kind": kind,
                "material": { "title": "The Umbrella Stand", "text": passage("") },
                "options": options,
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let session = app.wait_session(t, v["id"].as_i64().unwrap()).await;
    let turn = session["turns"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(turn["status"], "done", "{turn}");
    app.wait_worksheet(t, turn["worksheet"]["id"].as_i64().unwrap())
        .await
}

async fn regenerate(app: &TestApp, t: &str, id: i64, block_id: &str) -> Value {
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/blocks/{block_id}/regenerate"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    app.wait_worksheet(t, id).await
}

#[tokio::test]
async fn the_search_lists_only_papers_word_for_word() {
    let app = test_app!();
    let t = app.teacher("T-EXAM-1", "general").await;
    let v = search(&app, &t, json!({ "words": ["protect"] })).await;
    assert_eq!(v["message"], "平台教材裡還沒有學測或統測的英文試題。");
    assert_eq!(v["groups"], json!([]));

    let paper = platform(&app, &t, "114 統測英文試題", "統測英文", &paper_text()).await;
    for (title, category) in [
        ("114 統測英文試題答案", "統測英文"),
        ("114 統測詞彙表", "統測英文"),
        ("114 學測英文學習指引", "學測英文"),
        ("114 學測考試說明", "考試說明"),
    ] {
        platform(
            &app,
            &t,
            title,
            category,
            "We protect the hidden answer key here.",
        )
        .await;
    }
    // A teacher's own upload is never a paper.
    app.paste_id(
        &t,
        "114 統測英文試題",
        "We protect our own notes in this file.",
    )
    .await;

    let v = search(&app, &t, json!({ "words": ["protect", "giraffe"] })).await;
    assert_eq!(v["papers"], 1, "{v}");
    let hits = v["groups"][0]["hits"].as_array().unwrap();
    let texts: Vec<&str> = hits.iter().map(|h| h["text"].as_str().unwrap()).collect();
    assert_eq!(texts, [PLANTS, FENCES, HATS], "{v}");
    for h in hits {
        assert_eq!(h["label"], "114 統測");
        assert_eq!(h["material_id"], paper);
        let joined: String = h["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["text"].as_str().unwrap())
            .collect();
        assert_eq!(joined, h["text"].as_str().unwrap());
    }
    assert_eq!(hits[1]["kind"], "question");
    assert_eq!(hits[1]["no"], "第 1 題");
    assert_eq!(v["groups"][1]["word"], "giraffe");
    assert_eq!(v["groups"][1]["hits"], json!([]));

    let v = search(&app, &t, json!({ "pattern": "found that" })).await;
    assert_eq!(v["groups"][0]["word"], Value::Null);
    let hits = v["groups"][0]["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 1, "{v}");
    assert_eq!(hits[0]["text"], PLANTS);
    let v = search(&app, &t, json!({ "pattern": "S + V + O" })).await;
    assert_eq!(v["message"], "這個句型沒有固定的字可以找，例如 so … that。");

    for body in [
        json!({}),
        json!({ "words": ["a"], "pattern": "found that" }),
    ] {
        let (s, v) = app.post("/api/exam-sentences", Some(&t), body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        assert_eq!(err_message(&v), "請先填要教的字或句型。");
    }
}

#[tokio::test]
async fn the_server_says_where_a_pick_is_from_and_refuses_a_forged_one() {
    let app = test_app!();
    let t = app.teacher("T-EXAM-2", "general").await;
    let paper = platform(&app, &t, "114 統測英文試題", "統測英文", &paper_text()).await;
    let body = |picks: Value| {
        json!({
            "material": { "title": "The Umbrella Stand", "text": passage("") },
            "settings": { "output": "vocabulary", "words": ["protect"], "real_examples": picks },
        })
    };
    let mut forged = pick(paper, PLANTS, Some("protect"));
    forged["label"] = json!("999 學測");
    forged["kind"] = json!("question");
    let (s, v) = app
        .post("/api/worksheets", Some(&t), body(json!([forged, forged])))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let stored = v["settings"]["real_examples"].clone();
    assert_eq!(stored.as_array().unwrap().len(), 1);
    assert_eq!(stored[0]["label"], "114 統測");
    assert_eq!(stored[0]["kind"], "sentence");
    assert_eq!(stored[0]["source"], "exam");
    let id = v["id"].as_i64().unwrap();

    let changed = PLANTS.replace("bitter", "sweet");
    for bad in [
        pick(paper, &changed, Some("protect")),
        pick(paper + 999, PLANTS, Some("protect")),
    ] {
        let (s, v) = app
            .post("/api/worksheets", Some(&t), body(json!([bad])))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(err_message(&v), MSG_GONE);
    }
    // A pick for a word that is not taught goes quietly.
    let (s, v) = app
        .post(
            "/api/worksheets",
            Some(&t),
            body(json!([pick(paper, NESTS, Some("ranger"))])),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert!(v["settings"].get("real_examples").is_none(), "{v}");
    let many: Vec<Value> = (0..21)
        .map(|i| pick(paper, &format!("{i}"), Some("protect")))
        .collect();
    let (s, v) = app
        .post("/api/worksheets", Some(&t), body(json!(many)))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(err_message(&v), "最多選 20 句歷屆試題。");

    // Saved again after the paper is gone: what is stored is not looked up again.
    sqlx::query("DELETE FROM materials WHERE id = $1")
        .bind(paper)
        .execute(&app.db)
        .await
        .unwrap();
    let path = format!("/api/worksheets/{id}");
    let (s, v) = app
        .put(
            &path,
            Some(&t),
            json!({ "settings": { "real_examples": [pick(paper, PLANTS, Some("protect"))] } }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["settings"]["real_examples"], stored);
    let (s, v) = app
        .put(
            &path,
            Some(&t),
            json!({ "settings": { "words": ["paint"] } }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["settings"].get("real_examples").is_none(), "{v}");
}

#[tokio::test]
async fn a_vocabulary_sheet_prints_the_picks_with_their_source() {
    let app = test_app!();
    let t = app.teacher("T-EXAM-3", "general").await;
    let paper = platform(&app, &t, "114 統測英文試題", "統測英文", &paper_text()).await;
    // 「protect」 is not in the article.
    let state = made(
        &app,
        &t,
        "vocabulary",
        json!({
            "words": ["umbrella", "protect"],
            "real_examples": [
                pick(paper, PLANTS, Some("protect")),
                pick(paper, FENCES, Some("protect")),
                pick(paper, HATS, Some("protect")),
            ],
        }),
    )
    .await;
    let id = state["id"].as_i64().unwrap();
    assert!(!state["content"]["notices"].to_string().contains("AI 編寫"));

    let guess = block(&state, "word_step", "guess");
    let prompt = format!("\"{PLANTS}\"（114 統測） What does \"protect\" mean here?");
    assert!(guess["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["prompt"].as_str().unwrap().starts_with(&prompt)));
    assert!(guess["teacher_notes"]
        .as_str()
        .unwrap()
        .contains("114 統測"));

    let exams = block(&state, "word_step", "exams");
    let items = exams["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{exams}");
    assert_eq!(
        items[0]["prompt"],
        "Farmers build low fences to ____ their young crops.（114 統測）"
    );
    assert_eq!(
        items[0]["options"],
        json!(["protect", "paint", "sell", "count"])
    );
    assert_eq!(
        items[1]["prompt"],
        format!("\"{HATS}\"（114 統測） What does \"protection\" mean in this sentence?")
    );
    let notes = exams["teacher_notes"].as_str().unwrap();
    assert!(
        notes.starts_with(
            "出處：\"Farmers build low fences…\" 114 統測 第 1 題；\"Thick hats gave the…\" 114 統測"
        ),
        "{notes}"
    );
    assert!(notes.contains("考題沒有附答案"), "{notes}");
    let titles: Vec<&str> = state["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["word_step"].as_str().unwrap())
        .collect();
    let at = titles.iter().position(|s| *s == "exams").unwrap();
    assert_eq!(titles[at + 1], "write");

    let again = regenerate(&app, &t, id, exams["id"].as_str().unwrap()).await;
    // The same block, under new question ids.
    let without_ids = |block: &Value| {
        let mut b = block.clone();
        for item in b["items"].as_array_mut().unwrap() {
            item["id"] = Value::Null;
        }
        b
    };
    assert_eq!(
        without_ids(block(&again, "word_step", "exams")),
        without_ids(exams)
    );

    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/differentiate"),
            Some(&t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let versions = app.wait_worksheet(&t, id).await;
    let after = block(&versions, "word_step", "exams");
    assert_eq!(after["items"].as_array().unwrap().len(), 2);
    for item in after["items"].as_array().unwrap() {
        assert!(item["tiers"].as_array().is_none_or(Vec::is_empty), "{item}");
    }
    for item in block(&versions, "word_step", "guess")["items"]
        .as_array()
        .unwrap()
    {
        if item["prompt"].as_str().unwrap().starts_with(&prompt) {
            assert!(item["tiers"].as_array().is_none_or(Vec::is_empty), "{item}");
        }
    }
}

fn pattern_options(paper: i64, approach: &str) -> Value {
    json!({
        "pattern": {
            "pattern": "found that",
            "form": "found that + clause",
            "meaning": "learned a fact",
            "function": "report what someone learned",
            "approach": approach,
        },
        "real_examples": [
            pick(paper, PLANTS, None),
            pick(paper, "The guide found that ____ . (A) x (B) y (C) z (D) w", None),
        ],
    })
}

#[tokio::test]
async fn a_pattern_sheet_uses_the_picks_and_manna_may_not_rewrite_them() {
    let app = test_app!();
    let t = app.teacher("T-EXAM-4", "general").await;
    let text = format!(
        "{}\n\n2. The guide found that ____ . (A) x (B) y (C) z (D) w",
        paper_text()
    );
    let paper = platform(&app, &t, "114 統測英文試題", "統測英文", &text).await;
    let state = made(&app, &t, "pattern", pattern_options(paper, "rule_first")).await;
    let id = state["id"].as_i64().unwrap();
    let examples = &state["content"]["chosen"]["pattern_memo"]["examples"];
    assert_eq!(examples[0]["source"], "exam", "{examples}");
    assert_eq!(examples[0]["label"], "114 統測");
    assert_eq!(examples[0]["text"], PLANTS);
    let read = block(&state, "pattern_step", "read");
    assert_eq!(
        read["instructions"],
        "Read these sentences from past exams. What does each one say?"
    );
    let prompt = read["items"][0]["prompt"].as_str().unwrap();
    assert!(
        prompt.starts_with(&format!("\"{PLANTS}\"（114 統測）")),
        "{prompt}"
    );
    assert!(read["teacher_notes"]
        .as_str()
        .unwrap()
        .contains("\"Scientists found that some…\" 114 統測"));
    let rule = block(&state, "pattern_step", "rule").to_string();
    assert!(rule.contains(&format!("1. {PLANTS}（114 統測）")), "{rule}");
    let practice = block(&state, "pattern_step", "practice");
    let last = practice["items"].as_array().unwrap().last().unwrap();
    assert_eq!(last["prompt"], "The guide found that ____ .（114 統測）");
    assert_eq!(last["options"], json!(["x", "y", "z", "w"]));
    assert!(practice["teacher_notes"]
        .as_str()
        .unwrap()
        .contains("第 2 題"));

    // Manna's chat and block revision may not rewrite the sentence.
    let session = state["prep_session_id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{session}/turns"),
            Some(&t),
            json!({ "kind": "chat", "request": "第一題改一下 FAKE_CHAT_MISQUOTE" }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let done = app.wait_session(&t, session).await;
    let turn = done["turns"].as_array().unwrap().last().unwrap().clone();
    assert!(turn["result"].to_string().contains(MSG_MISQUOTE), "{turn}");
    let (_, after) = app.get(&format!("/api/worksheets/{id}"), Some(&t)).await;
    assert_eq!(after["version_no"], state["version_no"]);

    let (s, v) = app
        .post(
            &format!(
                "/api/worksheets/{id}/blocks/{}/revise",
                read["id"].as_str().unwrap()
            ),
            Some(&t),
            json!({ "instruction": "改短一點 FAKE_REVISE_MISQUOTE", "whole_block": true }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let proposal = app
        .poll_until(
            &format!("/api/worksheets/{id}/proposals/{}", v["id"]),
            &t,
            |v| v["status"] != "running",
            "proposal",
        )
        .await;
    assert!(proposal.to_string().contains(MSG_MISQUOTE), "{proposal}");

    let (_, v) = app
        .post(
            "/api/pattern-rule",
            Some(&t),
            json!({
                "material": { "text": passage("") },
                "pattern": "found that",
                "real_examples": 2,
            }),
        )
        .await;
    assert_eq!(
        v["message"],
        "這篇文章裡沒有這個句型，會用你選的歷屆試題句子。"
    );
}

#[tokio::test]
async fn nothing_unticked_is_on_a_discovery_sheet() {
    let app = test_app!();
    let t = app.teacher("T-EXAM-5", "general").await;
    let other = "Our team found that the old bridge needed new paint.";
    let text = format!("{PLANTS}\n\n{other}");
    let paper = platform(&app, &t, "113 學測英文試題", "學測英文", &text).await;
    let mut options = pattern_options(paper, "discover");
    options["real_examples"] = json!([pick(paper, PLANTS, None)]);
    let state = made(&app, &t, "pattern", options).await;
    let all = state["content"].to_string();
    assert!(all.contains(PLANTS) && !all.contains(other), "{all}");
    let look = block(&state, "pattern_step", "look").to_string();
    assert!(look.contains(&format!("1. {PLANTS}（113 學測）")), "{look}");
}
