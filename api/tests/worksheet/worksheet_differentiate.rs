//! 「差異化學習單」 (#632) with the fake provider: a finished worksheet gets a 基礎版 and a 進階版
//! of every question as a new version; the 一般版 stays as it is.

use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::db::count;
use common::fixtures::passage;

async fn made(app: &common::TestApp, t: &str) -> i64 {
    app.create_worksheet(
        t,
        json!({
            "material": { "title": "The Umbrella Stand", "text": passage("") },
            "settings": {
                "output": "comprehension", "bloom": ["remember", "understand"],
                "question_count": 4, "answer_formats": ["選擇題", "簡答題"],
                "language_objective": "Students use because and so to explain."
            },
        }),
    )
    .await
}

async fn differentiate(app: &common::TestApp, t: &str, id: i64) -> (StatusCode, Value) {
    app.post(
        &format!("/api/worksheets/{id}/differentiate"),
        Some(t),
        json!({}),
    )
    .await
}

/// The 一般版 of the teacher without what only a several-version worksheet prints.
async fn general(app: &common::TestApp, t: &str, id: i64) -> Value {
    let mut v = app.sheet(t, id, "standard", "teacher").await;
    let map = v.as_object_mut().unwrap();
    map.remove("version_code");
    map.remove("tiering_note");
    v
}

fn printed(sheet: &Value) -> Vec<Value> {
    sheet["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["items"].as_array().unwrap().clone())
        .collect()
}

/// Every 「Share」 of a printed version, and the frame of its share step, has a greeting, a
/// thank-you and an invitation, and no two have the same ones (#687).
pub fn assert_polite_shares(sheet: &Value) {
    use manna_api::worksheet::sharing::manners;
    let mut used = std::collections::HashSet::new();
    for item in printed(sheet) {
        let aloud = item["frame"].as_str().filter(|f| f.contains("Partner: "));
        for text in item["share"].as_str().into_iter().chain(aloud) {
            let around = (0..7 * 8 * 9).map(manners).find(|m| {
                let one_line = format!("{} {}", m.thanks, m.invitation);
                text.starts_with(m.greeting.trim_end_matches(['_', '.']))
                    && text.replace('\n', " ").contains(&one_line)
            });
            let m = around.unwrap_or_else(|| panic!("{text}"));
            assert!(used.insert((m.greeting, m.thanks, m.invitation)), "{text}");
        }
    }
    assert!(!used.is_empty(), "{sheet}");
}

#[tokio::test]
async fn a_finished_worksheet_gets_the_two_versions_and_keeps_its_own() {
    let app = test_app!();
    let t = app.teacher("T-DIFF-1", "general").await;
    let id = made(&app, &t).await;
    let (s, v) = differentiate(&app, &t, id).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["error"]["message"], "先把一般版做好，再做差異化學習單。");
    let before = app.generate_and_wait(&t, id).await;
    let other = app.teacher("T-DIFF-1B", "general").await;
    assert_eq!(
        differentiate(&app, &other, id).await.0,
        StatusCode::NOT_FOUND
    );
    let original = general(&app, &t, id).await;
    let settings = before["settings"].clone();

    let state = app.differentiate(&t, id).await;
    assert_eq!(
        state["content"]["levels"],
        json!(["basic", "standard", "advanced"])
    );
    assert_eq!(state["settings"], settings);
    assert_eq!(
        state["content"]["differentiated_from"],
        before["version_no"]
    );
    assert_eq!(state["content"]["notices"], before["content"]["notices"]);
    let step = state["progress"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == "differentiate")
        .unwrap_or_else(|| panic!("{state}"));
    assert_eq!(step["label"], "寫基礎版和進階版");
    assert_eq!(general(&app, &t, id).await, original);

    let standard = printed(&original);
    assert!(standard.iter().any(|i| i["answer_format"] == "選擇題"));
    let mut shares = Vec::new();
    for level in ["basic", "advanced"] {
        let version = app.sheet(&t, id, level, "student").await;
        assert_polite_shares(&version);
        let items = printed(&version);
        assert_eq!(items.len(), standard.len(), "{level}");
        for (a, b) in items.iter().zip(&standard) {
            assert_eq!(a["id"], b["id"]);
            assert_eq!(a["answer_format"], b["answer_format"]);
            assert_eq!(
                a["options"].as_array().unwrap().len(),
                b["options"].as_array().unwrap().len()
            );
            assert_ne!(a["prompt"], b["prompt"]);
            assert!(a["share"].as_str().unwrap().contains("___"), "{a}");
            assert!(a.get("support").is_none() && a.get("hint").is_none(), "{a}");
            assert_eq!(a["start"].is_array(), level == "basic", "{a}");
            shares.push(a["share"].clone());
        }
    }
    let unique: std::collections::HashSet<String> = shares.iter().map(Value::to_string).collect();
    assert_eq!(unique.len(), shares.len(), "{shares:?}");
    let text = state["content"].to_string();
    assert!(!text.contains("cloze") && !text.contains("\"word_bank\":[\""));
    // The words the language objective names are listed for both versions.
    let basic = app.sheet(&t, id, "basic", "student").await;
    assert!(basic.to_string().contains("because"), "{basic}");
    println!("QUESTION {}", state["content"]["blocks"][0]["items"][0]);
    println!("ITEM {}", printed(&basic)[0]);

    let xml = app.export_docx(&t, id, "basic", "student").await;
    assert!(xml.contains("Start: ") && xml.contains("Share: "), "{xml}");

    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM usage_logs WHERE event = 'worksheet_differentiated'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &app,
            "SELECT COUNT(*) FROM notifications WHERE kind = 'worksheet_ready'
                AND dedupe_key LIKE 'worksheet_differentiated:%'"
        )
        .await,
        1
    );

    // Again after an edit of the 一般版: the edit is there, the older versions stay.
    let mut content = state["content"].clone();
    content["blocks"][0]["items"][1]["prompt"] = json!("What did Mrs. Lin put outside her shop?");
    let edited = app
        .save_worksheet(&t, id, json!({ "content": content }))
        .await;
    let again = app.differentiate(&t, id).await;
    assert_eq!(
        again["content"]["differentiated_from"],
        edited["version_no"]
    );
    assert_eq!(
        again["version_no"].as_i64().unwrap(),
        edited["version_no"].as_i64().unwrap() + 1
    );
    let item = &again["content"]["blocks"][0]["items"][1];
    assert_eq!(item["prompt"], "What did Mrs. Lin put outside her shop?");
    assert_eq!(item["tiers"].as_array().unwrap().len(), 2);
    assert!(item["tiers"][0]["prompt"]
        .as_str()
        .unwrap()
        .contains("outside her shop"));
    let (_, versions) = app
        .get(&format!("/api/worksheets/{id}/versions"), Some(&t))
        .await;
    let causes: Vec<&str> = versions
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["source"]["cause"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        causes[..3],
        ["differentiate", "edit", "differentiate"],
        "{versions}"
    );
}

#[tokio::test]
async fn what_fails_falls_back_and_a_run_with_no_answer_saves_nothing() {
    let app = test_app!();
    let t = app.teacher("T-DIFF-2", "general").await;
    let id = made(&app, &t).await;
    let before = app.generate_and_wait(&t, id).await;

    // Every call fails: the run is failed and the worksheet stays.
    let mut content = before["content"].clone();
    let prompt = content["blocks"][0]["items"][0]["prompt"]
        .as_str()
        .unwrap()
        .to_string();
    content["blocks"][0]["items"][0]["prompt"] = json!(format!("{prompt} FAKE_ERROR"));
    let edited = app
        .save_worksheet(&t, id, json!({ "content": content }))
        .await;
    let failed = app.differentiate(&t, id).await;
    assert_eq!(failed["version_no"], edited["version_no"]);
    assert!(failed["content"].get("differentiated_from").is_none());
    let job = &failed["jobs"].as_array().unwrap()[0];
    assert_eq!(
        (job["step"].as_str(), job["outcome"].as_str()),
        (Some("differentiate"), Some("error")),
        "{failed}"
    );

    // Bad parts fall back one by one; the question keeps both versions.
    content["blocks"][0]["items"][0]["prompt"] = json!(format!("{prompt} FAKE_DIFF_BAD"));
    app.save_worksheet(&t, id, json!({ "content": content }))
        .await;
    let state = app.differentiate(&t, id).await;
    let tiers = &state["content"]["blocks"][0]["items"][0]["tiers"];
    assert!(tiers[0].get("prompt").is_none(), "{tiers}");
    assert_eq!(tiers[0]["level"], "basic");
    let share = tiers[0]["share"].as_str().unwrap();
    assert!(share.contains("My answer is ___ because ___."), "{share}");
    // Copied letters come off the choices, and a step loses its wrong number of questions.
    let first = &state["content"]["blocks"][0]["items"][0];
    if first["answer_format"] == "選擇題" {
        for o in tiers[1]["options"].as_array().unwrap() {
            assert!(o.as_str().unwrap().starts_with("Arguably, "), "{o}");
        }
    }
    let basic = app.sheet(&t, id, "basic", "student").await;
    for b in basic["blocks"].as_array().unwrap() {
        assert_eq!(b["steps"][0], "Read all the questions.", "{b}");
    }
    let notices = state["content"]["notices"].to_string();
    assert!(
        notices.contains("第 1 題的基礎版用字沒有做好，先照一般版。"),
        "{notices}"
    );
    let calls: Vec<(i32, String)> = sqlx::query_as(
        "SELECT attempt, status FROM ai_interactions
          WHERE module = 'worksheet_differentiate' AND status <> 'error' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(calls.len(), 2, "one repair: {calls:?}");
}

#[tokio::test]
async fn it_waits_for_the_run_before_and_needs_a_question() {
    let app = test_app!(|c: &mut manna_api::config::Config| c.fake_latency_ms = 500);
    let t = app.teacher("T-DIFF-3", "general").await;
    let id = made(&app, &t).await;
    let before = app.generate_and_wait(&t, id).await;

    let (s, running) = differentiate(&app, &t, id).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{running}");
    let (s, v) = differentiate(&app, &t, id).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    app.wait_worksheet(&t, id).await;

    // A 一般版 without a question has nothing to differentiate.
    let mut content = before["content"].clone();
    for b in content["blocks"].as_array_mut().unwrap() {
        b["items"] = json!([]);
    }
    app.save_worksheet(&t, id, json!({ "content": content }))
        .await;
    let (s, v) = differentiate(&app, &t, id).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(
        v["error"]["message"],
        "這份學習單還沒有題目。請先在任一區塊按「加一題」寫好題目，再做差異化學習單。"
    );
}

/// A reading worksheet with a question that is shared aloud (#687): the 一般版, the other two and
/// the block made again all greet, thank and invite; the written questions get no invitation.
#[tokio::test]
async fn a_question_shared_aloud_gets_its_whole_frame_in_every_version() {
    let app = test_app!();
    let t = app.teacher("T-DIFF-SHARE", "general").await;
    let id = app
        .create_worksheet(
            &t,
            json!({ "material": {
                "title": "The Umbrella Stand", "text": passage("FAKE_WS_SHARE"),
            } }),
        )
        .await;
    let state = app.generate_and_wait(&t, id).await;
    let exit = |state: &Value| {
        let blocks = state["content"]["blocks"].as_array().unwrap();
        let found = blocks.iter().find(|b| b["kind"] == "exit_ticket");
        found.unwrap().clone()
    };
    let assert_two = |text: &Value| {
        let lines: Vec<&str> = text.as_str().unwrap().lines().collect();
        assert_eq!(lines.len(), 6, "{text}");
        assert!(lines[0].ends_with("share two ideas with you."), "{text}");
        assert!(lines[4].ends_with("What are your two ideas?"), "{text}");
        assert!(lines[5].starts_with("Partner: "), "{text}");
    };
    let block = exit(&state);
    assert_two(&block["items"][0]["frame"]);
    assert!(block["items"][1]["frame"].is_null(), "{block}");
    let written: Vec<Value> = printed(&app.sheet(&t, id, "standard", "student").await)
        .into_iter()
        .filter(|i| i["id"] != block["items"][0]["id"])
        .collect();
    assert!(written.iter().any(|i| i["frame"].is_string()));
    for item in &written {
        assert!(!item["frame"].to_string().contains("Partner"), "{item}");
    }

    app.regenerate_block(&t, id, block["id"].as_str().unwrap())
        .await;
    let state = app.differentiate(&t, id).await;
    let item = exit(&state)["items"][0].clone();
    assert_two(&item["frame"]);
    for level in ["basic", "advanced"] {
        let version = app.sheet(&t, id, level, "student").await;
        assert_polite_shares(&version);
        let items = printed(&version);
        let shared = items.iter().find(|i| i["id"] == item["id"]).unwrap();
        assert_two(&shared["share"]);
    }
}
