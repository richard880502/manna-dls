//! 例句 (#643, #674): the search over every shelf, picks resolved by the server, both sheets and
//! hiding. Every paper here is invented; the corpus sentences are the bundled, openly licensed
//! ones.

use crate::common;
use crate::worksheet_vocab_actions::vocabulary_csv;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::fixtures::last_turn;
use common::fixtures::passage;
use common::{err_message, TestApp};

const MSG_GONE: &str = "有例句找不到原文了，請重新找一次。";
const MSG_REWORDED: &str = "例句要和原文一樣，不能改寫。";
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
    let (s, v) = app.post("/api/example-sentences", Some(t), body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

/// One shelf of one group of the results.
fn shelf<'a>(results: &'a Value, group: usize, name: &str) -> &'a Value {
    results["groups"][group]["shelves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["shelf"] == name)
        .unwrap_or_else(|| panic!("no {name} shelf"))
}

fn hits<'a>(results: &'a Value, group: usize, name: &str) -> &'a Vec<Value> {
    shelf(results, group, name)["hits"].as_array().unwrap()
}

fn joined(hit: &Value) -> String {
    hit["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().unwrap())
        .collect()
}

/// The first hit on a shelf for `body`, as a pick for `word`.
async fn corpus_pick(app: &TestApp, t: &str, body: Value, name: &str, word: Option<&str>) -> Value {
    let v = search(app, t, body).await;
    let hit = &hits(&v, 0, name)[0];
    json!({ "source": hit["source"], "key": hit["key"], "text": hit["text"], "word": word })
}

fn noted(pick: &Value) -> Value {
    let mut pick = pick.clone();
    pick["note"] = json!(true);
    pick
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
    let v = app
        .create_prep_session(
            t,
            json!({
                "kind": kind,
                "material": { "title": "The Umbrella Stand", "text": passage("") },
                "options": options,
            }),
        )
        .await;
    let session = app.wait_session(t, v["id"].as_i64().unwrap()).await;
    let turn = last_turn(&session);
    assert_eq!(turn["status"], "done", "{turn}");
    app.wait_worksheet(t, turn["worksheet"]["id"].as_i64().unwrap())
        .await
}

#[tokio::test]
async fn the_search_lists_only_papers_word_for_word() {
    let app = test_app!();
    let t = app.teacher("T-EXAM-1", "general").await;
    let v = search(&app, &t, json!({ "words": ["protect"] })).await;
    assert_eq!(v["message"], Value::Null);
    assert_eq!(
        shelf(&v, 0, "exam")["message"],
        "平台教材裡還沒有學測或統測的英文試題。"
    );
    assert!(hits(&v, 0, "exam").is_empty());
    assert!(!hits(&v, 0, "daily").is_empty());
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

    let v = search(&app, &t, json!({ "words": ["protect", "qzxvbn"] })).await;
    let exam = hits(&v, 0, "exam");
    let texts: Vec<&str> = exam.iter().map(|h| h["text"].as_str().unwrap()).collect();
    assert_eq!(texts, [PLANTS, FENCES, HATS], "{v}");
    for h in exam {
        assert_eq!(h["label"], "114 統測");
        assert_eq!(h["material_id"], paper);
        assert_eq!(h["source"], "exam");
        assert_eq!(h["key"], "");
        assert_eq!(h["credit"], Value::Null);
        assert_eq!(joined(h), h["text"].as_str().unwrap());
    }
    assert_eq!(exam[1]["kind"], "question");
    assert_eq!(exam[1]["no"], "第 1 題");
    assert_eq!(v["groups"][1]["word"], "qzxvbn");
    for name in ["exam", "daily", "articles", "stories"] {
        assert!(hits(&v, 1, name).is_empty(), "{name}");
    }

    let v = search(&app, &t, json!({ "pattern": "found that" })).await;
    assert_eq!(v["groups"][0]["word"], Value::Null);
    assert_eq!(hits(&v, 0, "exam").len(), 1, "{v}");
    assert_eq!(hits(&v, 0, "exam")[0]["text"], PLANTS);
    assert_eq!(hits(&v, 0, "daily").len(), 24, "{v}");
    assert!(shelf(&v, 0, "daily")["more"].as_u64().unwrap() > 0);
    let v = search(&app, &t, json!({ "pattern": "S + V + O" })).await;
    assert_eq!(v["message"], "這個句型沒有固定的字可以找，例如 so … that。");
    assert_eq!(v["groups"], json!([]));

    for body in [
        json!({}),
        json!({ "words": ["a"], "pattern": "found that" }),
    ] {
        let (s, v) = app.post("/api/example-sentences", Some(&t), body).await;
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
    assert_eq!(err_message(&v), "最多選 20 句例句。");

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

    let again = app
        .regenerate_block(&t, id, exams["id"].as_str().unwrap())
        .await;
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

    let versions = app.differentiate(&t, id).await;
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
    let done = app
        .add_turn(
            &t,
            session,
            json!({ "kind": "chat", "request": "第一題改一下 FAKE_CHAT_MISQUOTE" }),
        )
        .await;
    let turn = last_turn(&done);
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
    assert_eq!(v["message"], "這篇文章裡沒有這個句型，會用你選的例句。");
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

#[tokio::test]
async fn the_corpus_shelves_say_where_each_sentence_is_from() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let (status, v) = app
        .post_csv("/api/admin/vocabulary/import", Some(&pi), &vocabulary_csv())
        .await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let t = app.teacher("T-CORPUS-1", "general").await;

    let v = search(&app, &t, json!({ "words": ["waste", "gigantic"] })).await;
    let shelves: Vec<&str> = v["groups"][0]["shelves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["shelf"].as_str().unwrap())
        .collect();
    assert_eq!(shelves, ["exam", "daily", "articles", "stories"]);
    for name in ["daily", "articles", "stories"] {
        for h in hits(&v, 0, name) {
            assert_eq!(joined(h), h["text"].as_str().unwrap());
            assert_eq!(h["material_id"], 0);
            // VOA is in the public domain, but asks for credit.
            assert_eq!(
                h["credit"]["attribution"],
                json!(h["credit"]["licence"] != "Public domain" || h["source"] == "voa")
            );
        }
    }
    let daily = &hits(&v, 0, "daily")[0];
    assert_eq!(daily["source"], "tatoeba");
    let id = daily["key"]
        .as_str()
        .unwrap()
        .strip_prefix("tatoeba:")
        .unwrap();
    let author = daily["credit"]["author"].as_str().unwrap();
    assert_eq!(
        daily["label"],
        format!("{author}, Tatoeba #{id}, CC BY 2.0 FR")
    );
    assert_eq!(
        daily["credit"]["url"],
        format!("https://tatoeba.org/en/sentences/show/{id}")
    );
    assert_eq!(
        daily["credit"]["licence_url"],
        "https://creativecommons.org/licenses/by/2.0/fr/"
    );
    // The word itself comes before its family.
    let typed = daily["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["hit"] == true)
        .unwrap();
    assert!(typed["text"]
        .as_str()
        .unwrap()
        .to_lowercase()
        .starts_with("wast"));
    assert_eq!(hits(&v, 1, "daily")[0]["level"], 6, "{v}");

    // A sentence of a document: its title, its place and what stands around it.
    for (name, sources) in [
        ("articles", &["gum", "global_voices", "voa"][..]),
        ("stories", &["gutenberg"][..]),
    ] {
        let listed = hits(&v, 0, name);
        assert!(!listed.is_empty(), "{name}");
        for h in listed {
            let source = h["source"].as_str().unwrap();
            assert!(sources.contains(&source), "{h}");
            assert!(h["key"]
                .as_str()
                .unwrap()
                .starts_with(&format!("{source}:")));
            let title = h["credit"]["title"].as_str().unwrap();
            assert!(h["label"].as_str().unwrap().contains(&format!("“{title}”")));
        }
        assert!(listed.iter().any(|h| h["before"].is_string()), "{name}");
    }
    let book = &hits(&v, 0, "stories")[0];
    let credit = &book["credit"];
    assert_eq!(credit["site"], "gutenberg.org");
    assert_eq!(credit["licence_url"], Value::Null);
    assert_eq!(
        book["label"],
        format!(
            "{}, “{}”, gutenberg.org, public domain",
            credit["author"].as_str().unwrap(),
            credit["title"].as_str().unwrap()
        )
    );

    let v = search(&app, &t, json!({ "pattern": "so … that" })).await;
    let first = &hits(&v, 0, "daily")[0];
    let marked: Vec<String> = first["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["hit"] == true)
        .map(|p| p["text"].as_str().unwrap().to_lowercase())
        .collect();
    assert_eq!(marked, ["so", "that"]);

    let logged: Value = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'example_sentences_searched'
          ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(logged["pattern"], true);
    assert!(logged["daily"].as_u64().unwrap() > 24, "{logged}");
    assert!(logged["stories"].as_u64().unwrap() > 0, "{logged}");
}

#[tokio::test]
async fn a_corpus_pick_is_found_again_by_its_key_and_takes_a_new_note() {
    let app = test_app!();
    let t = app.teacher("T-CORPUS-2", "general").await;
    let asked = json!({ "words": ["waste"] });
    let daily = corpus_pick(&app, &t, asked, "daily", Some("waste")).await;
    let body = |picks: Value| {
        json!({
            "material": { "title": "The Umbrella Stand", "text": passage("") },
            "settings": { "output": "vocabulary", "words": ["waste"], "real_examples": picks },
        })
    };
    let mut forged = daily.clone();
    forged["label"] = json!("999 學測");
    let (s, v) = app
        .post("/api/worksheets", Some(&t), body(json!([forged])))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let stored = v["settings"]["real_examples"][0].clone();
    assert!(stored["label"].as_str().unwrap().contains(", Tatoeba #"));
    assert_eq!(stored["credit"]["site"], "Tatoeba");
    assert_eq!(stored["note"], false);
    let id = v["id"].as_i64().unwrap();

    for (field, value) in [
        ("text", "I never waste a thing."),
        ("key", "tatoeba:1"),
        ("source", "gum"),
        ("source", "exam"),
    ] {
        let mut bad = daily.clone();
        bad[field] = json!(value);
        let (s, v) = app
            .post("/api/worksheets", Some(&t), body(json!([bad])))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{field} {v}");
        assert_eq!(err_message(&v), MSG_GONE);
    }

    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "settings": { "real_examples": [noted(&daily)] } }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let kept = &v["settings"]["real_examples"];
    assert_eq!(kept.as_array().unwrap().len(), 1);
    assert_eq!(kept[0]["note"], true);
    assert_eq!(kept[0]["label"], stored["label"]);
}

/// What the students' and the teacher's Word files of a sheet say.
async fn printed(app: &TestApp, t: &str, id: i64) -> [String; 2] {
    [
        app.export_docx(t, id, "standard", "student").await,
        app.export_docx(t, id, "standard", "teacher").await,
    ]
}

#[tokio::test]
async fn a_vocabulary_sheet_prints_a_corpus_source_only_when_asked() {
    let app = test_app!();
    let t = app.teacher("T-CORPUS-3", "general").await;
    let paper = platform(&app, &t, "114 統測英文試題", "統測英文", &paper_text()).await;
    let asked = json!({ "words": ["gigantic"] });
    let v = search(&app, &t, asked).await;
    let picks: Vec<Value> = hits(&v, 0, "daily")[..2]
        .iter()
        .map(|h| json!({ "source": "tatoeba", "key": h["key"], "text": h["text"], "word": "gigantic" }))
        .collect();
    let first = picks[0]["text"].as_str().unwrap().to_string();
    let second = picks[1]["text"].as_str().unwrap().to_string();

    for note in [false, true] {
        let mut chosen: Vec<Value> = picks.clone();
        if note {
            chosen = chosen.iter().map(noted).collect();
        }
        chosen.push(pick(paper, HATS, Some("protect")));
        let state = made(
            &app,
            &t,
            "vocabulary",
            json!({ "words": ["gigantic", "protect"], "real_examples": chosen }),
        )
        .await;
        let guess = block(&state, "word_step", "guess");
        let exams = block(&state, "word_step", "exams");
        assert!(exams["title"]
            .as_str()
            .unwrap()
            .ends_with("See the Words in Real Sentences"));
        assert_eq!(
            exams["instructions"],
            "These are real sentences. Read each one and answer."
        );
        let sheet = state["content"]["blocks"].to_string();
        assert!(sheet.contains(&first) && sheet.contains(&second));
        let notes = format!("{}{}", guess["teacher_notes"], exams["teacher_notes"]);
        let docs = printed(&app, &t, state["id"].as_i64().unwrap()).await;
        if note {
            let stored = &state["content"]["chosen"]["settings"]["real_examples"];
            for i in 0..2 {
                let label = stored[i]["label"].as_str().unwrap();
                assert!(sheet.contains(&format!("（{label}）")), "{sheet}");
                assert!(notes.contains(label), "{notes}");
                assert!(notes.contains(stored[i]["credit"]["url"].as_str().unwrap()));
            }
            assert!(docs.iter().all(|d| d.contains("Tatoeba")));
        } else {
            assert!(!sheet.contains("Tatoeba"), "{sheet}");
            assert!(docs.iter().all(|d| !d.contains("Tatoeba")));
        }
        // The exam's source is printed either way.
        assert!(sheet.contains("（114 統測）") && notes.contains("114 統測"));
    }
}

#[tokio::test]
async fn a_pattern_sheet_reads_real_sentences_manna_may_delete_but_not_rewrite() {
    let app = test_app!();
    let t = app.teacher("T-CORPUS-4", "general").await;
    let v = search(&app, &t, json!({ "pattern": "so … that" })).await;
    let picks: Vec<Value> = hits(&v, 0, "daily")[..2]
        .iter()
        .map(|h| json!({ "source": "tatoeba", "key": h["key"], "text": h["text"] }))
        .collect();
    let options = |picks: &[Value]| {
        json!({
            "pattern": {
                "pattern": "so … that",
                "form": "so + adjective + that + clause",
                "meaning": "a result",
                "function": "say what happens because of something",
                "approach": "rule_first",
            },
            "real_examples": picks,
        })
    };
    let text = picks[0]["text"].as_str().unwrap();

    let with_note: Vec<Value> = picks.iter().map(noted).collect();
    let state = made(&app, &t, "pattern", options(&with_note)).await;
    let memo = &state["content"]["chosen"]["pattern_memo"]["examples"];
    assert_eq!(memo[0]["source"], "corpus", "{memo}");
    let label = memo[0]["label"].as_str().unwrap();
    let rule = block(&state, "pattern_step", "rule").to_string();
    assert!(rule.contains(&format!("（{label}）")), "{rule}");

    let state = made(&app, &t, "pattern", options(&picks)).await;
    let id = state["id"].as_i64().unwrap();
    let read = block(&state, "pattern_step", "read");
    assert_eq!(
        read["instructions"],
        "Read these real sentences. What does each one say?"
    );
    assert_eq!(read["teacher_notes"].as_str().unwrap_or_default(), "");
    assert!(!state["content"]["blocks"].to_string().contains("Tatoeba"));
    assert!(read["items"][0]["prompt"]
        .as_str()
        .unwrap()
        .starts_with(&format!("\"{text}\" What")));

    let session = state["prep_session_id"].as_i64().unwrap();
    let done = app
        .add_turn(
            &t,
            session,
            json!({ "kind": "chat", "request": "第一題改一下 FAKE_CHAT_MISQUOTE" }),
        )
        .await;
    let turn = last_turn(&done);
    assert!(turn["result"].to_string().contains(MSG_REWORDED), "{turn}");
    assert_eq!(
        app.worksheet(&t, id).await["version_no"],
        state["version_no"]
    );

    for (instruction, refused) in [
        ("改短一點 FAKE_REVISE_MISQUOTE", true),
        ("少一題 FAKE_REVISE_DROP", false),
    ] {
        let block_id = read["id"].as_str().unwrap();
        let (s, v) = app
            .post(
                &format!("/api/worksheets/{id}/blocks/{block_id}/revise"),
                Some(&t),
                json!({ "instruction": instruction, "whole_block": true }),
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
        assert_eq!(
            proposal.to_string().contains(MSG_REWORDED),
            refused,
            "{proposal}"
        );
        if !refused {
            assert_eq!(proposal["status"], "proposed", "{proposal}");
        }
    }
}

#[tokio::test]
async fn a_hidden_sentence_is_found_no_more_until_it_is_shown_again() {
    let app = test_app!();
    let t = app.teacher("T-HIDE-1", "general").await;
    let manager = app.account("KB-HIDE-1", "general", "kb_manager").await.0;
    let asked = json!({ "words": ["waste"] });
    let picked = corpus_pick(&app, &t, asked.clone(), "daily", Some("waste")).await;
    let key = picked["key"].as_str().unwrap().to_string();
    let body = json!({
        "material": { "title": "The Umbrella Stand", "text": passage("") },
        "settings": { "output": "vocabulary", "words": ["waste"], "real_examples": [picked] },
    });
    let id = app.create_worksheet(&t, body.clone()).await;

    let path = "/api/admin/hidden-examples";
    let hide = |key: &str, hidden: bool| json!({ "key": key, "hidden": hidden });
    let (s, _) = app.get(path, Some(&t)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app.put(path, Some(&t), hide(&key, true)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    for unknown in ["tatoeba:1", ""] {
        let (s, v) = app.put(path, Some(&manager), hide(unknown, true)).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
        assert_eq!(err_message(&v), "找不到這個例句。");
    }
    for _ in 0..2 {
        let (s, v) = app.put(path, Some(&manager), hide(&key, true)).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v, hide(&key, true));
    }
    let (s, v) = app.get(path, Some(&manager)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    assert_eq!(v["items"][0]["key"], key.as_str());
    assert_eq!(v["items"][0]["text"], picked["text"]);
    assert_eq!(v["items"][0]["source"], "tatoeba");

    let found = |v: &Value| hits(v, 0, "daily").iter().any(|h| h["key"] == key.as_str());
    assert!(!found(&search(&app, &t, asked.clone()).await));
    let (s, v) = app.post("/api/worksheets", Some(&t), body).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(err_message(&v), MSG_GONE);
    // The sheet that has it keeps it, and may still change its note.
    let (s, v) = app
        .put(
            &format!("/api/worksheets/{id}"),
            Some(&t),
            json!({ "settings": { "real_examples": [noted(&picked)] } }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["settings"]["real_examples"][0]["note"], true);

    for _ in 0..2 {
        let (s, v) = app.put(path, Some(&manager), hide(&key, false)).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    assert!(found(&search(&app, &t, asked).await));
}

#[tokio::test]
async fn documents_are_picked_and_hidden_like_the_other_corpora() {
    let app = test_app!();
    let t = app.teacher("T-HIDE-2", "general").await;
    let manager = app.account("KB-HIDE-2", "general", "kb_manager").await.0;
    let asked = json!({ "words": ["waste"] });
    let path = "/api/admin/hidden-examples";
    for name in ["articles", "stories"] {
        let picked = corpus_pick(&app, &t, asked.clone(), name, Some("waste")).await;
        let body = json!({
            "material": { "title": "The Umbrella Stand", "text": passage("") },
            "settings": { "output": "vocabulary", "words": ["waste"], "real_examples": [picked] },
        });
        let (s, v) = app.post("/api/worksheets", Some(&t), body).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        let stored = &v["settings"]["real_examples"][0];
        assert_eq!(stored["source"], picked["source"]);
        assert!(stored["credit"]["title"].is_string(), "{stored}");

        let key = picked["key"].clone();
        let (s, v) = app
            .put(path, Some(&manager), json!({ "key": key, "hidden": true }))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let (_, v) = app.get(path, Some(&manager)).await;
        let listed = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["key"] == key)
            .unwrap_or_else(|| panic!("{v}"));
        assert_eq!(listed["source"], picked["source"]);
        let v = search(&app, &t, asked.clone()).await;
        assert!(hits(&v, 0, name).iter().all(|h| h["key"] != key), "{v}");
    }
}
