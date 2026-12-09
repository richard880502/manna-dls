//! 用對話修改 (docs/API.md「用對話修改」): a worksheet made outside a 備課對話 (逐步設計, 初稿檢核)
//! gets one conversation, made the first time it is asked for; the chat changes that worksheet;
//! a worksheet converted from 初稿檢核 lets the chat read the draft's latest completed SIOP check.

#[macro_use]
mod common;

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{json, Value};

const PASSAGE: &str = "Mrs. Lin put an umbrella stand outside her shop on a rainy Monday.\n\nHer neighbors laughed at the idea. They were sure every umbrella would be gone within a week.\n\nIn the first month, twelve of the thirty umbrellas did disappear. However, something unexpected followed.\n\nToday the stand holds more umbrellas than it did at the start.";

async fn wait_worksheet(app: &common::TestApp, t: &str, id: i64) -> Value {
    for _ in 0..600 {
        let (s, v) = app
            .get(&format!("/api/worksheets/{id}/jobs"), Some(t))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        if v["running"] == false {
            let (s, state) = app.get(&format!("/api/worksheets/{id}"), Some(t)).await;
            assert_eq!(s, StatusCode::OK, "{state}");
            return state;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("worksheet {id} did not finish generating");
}

async fn wait_session(app: &common::TestApp, t: &str, id: i64) -> Value {
    for _ in 0..800 {
        let (s, v) = app.get(&format!("/api/prep-sessions/{id}"), Some(t)).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        if v["running"] == false {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("prep session {id} is still running");
}

/// 逐步設計: a lesson with its material, and the worksheet 「做學習單」 makes from it, generated.
/// (unit, lesson, worksheet)
async fn stepwise_worksheet(app: &common::TestApp, t: &str) -> (i64, i64, i64) {
    let unit = app.create_unit(t, "L3 The Umbrella Stand").await;
    let (s, v) = app
        .post(
            &format!("/api/units/{unit}/lessons"),
            Some(t),
            json!({ "title": "第 2 節 精讀與提問", "entry": "home" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let lesson = v["id"].as_i64().unwrap();
    let (s, v) = app
        .put(
            &format!("/api/lessons/{lesson}/sop/material"),
            Some(t),
            json!({ "title": "The Umbrella Stand", "text": PASSAGE }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, ws) = app
        .post("/api/worksheets", Some(t), json!({ "lesson_id": lesson }))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{ws}");
    let id = ws["id"].as_i64().unwrap();
    let (s, v) = app
        .post(
            &format!("/api/worksheets/{id}/generate"),
            Some(t),
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let done = wait_worksheet(app, t, id).await;
    assert_eq!(done["generated"], true, "{done}");
    assert_eq!(done["prep_session_id"], Value::Null);
    (unit, lesson, id)
}

async fn open(app: &common::TestApp, t: &str, ws: i64) -> (StatusCode, Value) {
    app.post(
        &format!("/api/worksheets/{ws}/prep-session"),
        Some(t),
        json!({}),
    )
    .await
}

/// A chat turn, waited for: the turn.
async fn chat(app: &common::TestApp, t: &str, id: i64, body: Value) -> Value {
    let (s, v) = app
        .post(&format!("/api/prep-sessions/{id}/turns"), Some(t), body)
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let done = wait_session(app, t, id).await;
    let turn = done["turns"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(turn["status"], "done", "{turn}");
    turn
}

async fn created_logs(app: &common::TestApp) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'prep_session_created' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap()
}

/// The chat calls: what each one recorded, and what the research copy kept of its messages.
async fn chat_calls(app: &common::TestApp) -> Vec<(Value, Option<Value>)> {
    sqlx::query_as(
        "SELECT a.input_snapshot, p.prompt FROM ai_interactions a
           LEFT JOIN research_model_payloads p ON p.interaction_id = a.id
          WHERE a.module = 'prep_chat' ORDER BY a.id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_stepwise_worksheet_gets_one_conversation_and_the_chat_changes_it() {
    let app = test_app!();
    let t = app.teacher("T-WSCHAT-1", "general").await;
    let other = app.teacher("T-WSCHAT-2", "general").await;
    let (unit, lesson, ws) = stepwise_worksheet(&app, &t).await;
    let before = app.get(&format!("/api/worksheets/{ws}"), Some(&t)).await.1;

    // Someone else's worksheet: no conversation, nothing made.
    let (s, _) = open(&app, &other, ws).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert!(created_logs(&app).await.is_empty());

    // The first press makes it, every later one opens the same.
    let (s, first) = open(&app, &t, ws).await;
    assert_eq!(s, StatusCode::CREATED, "{first}");
    assert_eq!(first["created"], true);
    let id = first["session_id"].as_i64().unwrap();
    let (s, again) = open(&app, &t, ws).await;
    assert_eq!(s, StatusCode::OK, "{again}");
    assert_eq!(again, json!({ "session_id": id, "created": false }));

    // The worksheet is the conversation's now: its page links back.
    let (_, w) = app.get(&format!("/api/worksheets/{ws}"), Some(&t)).await;
    assert_eq!(w["prep_session_id"], id);
    // The conversation starts from the worksheet, without a turn; it is the teacher's only.
    let (s, session) = app.get(&format!("/api/prep-sessions/{id}"), Some(&t)).await;
    assert_eq!(s, StatusCode::OK, "{session}");
    assert_eq!(session["title"], before["title"]);
    assert_eq!(session["turns"], json!([]));
    assert_eq!(session["source_worksheet_id"], ws);
    assert_eq!(session["source_worksheet"]["id"], ws);
    assert_eq!(session["source_worksheet"]["entry"], "lesson");
    assert_eq!(
        session["source_worksheet"]["version_no"],
        before["version_no"]
    );
    assert_eq!(
        session["material"]["id"],
        before["material"]["source"]["material_id"]
    );
    let (s, _) = app
        .get(&format!("/api/prep-sessions/{id}"), Some(&other))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = app
        .post(
            &format!("/api/prep-sessions/{id}/turns"),
            Some(&other),
            json!({ "kind": "chat", "request": "FAKE_CHAT_EDIT 改第一題" }),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // 我的作品: the conversation's card shows the worksheet.
    let (_, list) = app.get("/api/prep-sessions", Some(&t)).await;
    let card = &list["sessions"][0];
    assert_eq!(card["id"], id);
    assert_eq!(card["source_worksheet_id"], ws);
    assert_eq!(card["preview_worksheet"]["id"], ws);
    assert_eq!(card["last_kind"], Value::Null);
    // Opening it did not move it in 我的作品: the conversation keeps the worksheet's time.
    assert_eq!(card["updated_at"], before["updated_at"]);

    // The chat changes the worksheet it was opened for (no worksheet_id needed).
    let turn = chat(
        &app,
        &t,
        id,
        json!({ "kind": "chat", "request": "FAKE_CHAT_EDIT 第一題改簡單一點" }),
    )
    .await;
    let result = &turn["result"];
    assert!(
        !result["changes"].as_array().unwrap().is_empty(),
        "{result}"
    );
    let version = result["version_no"].as_i64().unwrap();
    assert!(version > before["version_no"].as_i64().unwrap());
    let (_, after) = app.get(&format!("/api/worksheets/{ws}"), Some(&t)).await;
    assert_eq!(after["version_no"], version);
    let revised = after["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["items"].as_array().unwrap().iter())
        .any(|i| i["prompt"].as_str().unwrap().ends_with(" (revised)"));
    assert!(revised, "{after}");
    // Asked for by id too, as the page does once another worksheet is beside it.
    chat(
        &app,
        &t,
        id,
        json!({ "kind": "chat", "request": "FAKE_CHAT_ASK 這份怎麼樣？", "worksheet_id": ws }),
    )
    .await;

    // The research record says where the conversation came from, and the chat knew the unit.
    let sop_version: Option<i64> =
        sqlx::query_scalar("SELECT source_sop_version_id FROM worksheets WHERE id = $1")
            .bind(ws)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(
        created_logs(&app).await,
        vec![json!({
            "session_id": id, "worksheet_id": ws, "source": "stepwise", "source_id": lesson,
            "lesson_id": lesson, "unit_id": unit, "sop_version_id": sop_version,
            "material_id": session["material"]["id"], "class_id": null, "entry": "worksheet",
            "auto": true, "ui_version": 5,
        })]
    );
    let calls = chat_calls(&app).await;
    assert!(!calls.is_empty());
    for (snapshot, _) in &calls {
        assert_eq!(snapshot["prep"]["source_worksheet_id"], ws);
        assert_eq!(
            snapshot["prep"]["worksheet_origin"],
            json!({ "source": "stepwise", "lesson_id": lesson, "unit_id": unit })
        );
    }
    let prompt = calls[0].1.as_ref().unwrap().to_string();
    assert!(
        prompt.contains("單元「L3 The Umbrella Stand」，課例「第 2 節 精讀與提問」"),
        "{prompt}"
    );
    // The teacher's first message is logged as the one that started the conversation.
    let turns: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'prep_turn_created' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0]["first"], json!(true));
    assert!(turns[1].get("first").is_none(), "{}", turns[1]);
}

#[tokio::test]
async fn two_presses_at_once_make_one_conversation() {
    let app = test_app!();
    let t = app.teacher("T-WSCHAT-3", "general").await;
    let (_, _, ws) = stepwise_worksheet(&app, &t).await;
    let ((s1, a), (s2, b)) = tokio::join!(open(&app, &t, ws), open(&app, &t, ws));
    assert_eq!(a["session_id"], b["session_id"], "{a} {b}");
    let mut statuses = [s1, s2];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM prep_sessions WHERE source_worksheet_id = $1")
            .bind(ws)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(count, 1);
    assert_eq!(created_logs(&app).await.len(), 1);

    // Deleting the conversation takes the worksheet with it, as for any conversation (its card
    // in 我的作品 stood for both).
    let id = a["session_id"].as_i64().unwrap();
    let (s, v) = app
        .delete(&format!("/api/prep-sessions/{id}"), Some(&t))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["worksheets_deleted"], 1);
    let (s, _) = open(&app, &t, ws).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_worksheet_made_in_a_conversation_answers_with_that_one() {
    let app = test_app!();
    let t = app.teacher("T-WSCHAT-4", "general").await;
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(&t),
            json!({ "kind": "worksheet",
                    "material": { "title": "The Umbrella Stand", "text": PASSAGE } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let done = wait_session(&app, &t, id).await;
    let ws = done["turns"][0]["worksheet"]["id"].as_i64().unwrap();
    let (s, opened) = open(&app, &t, ws).await;
    assert_eq!(s, StatusCode::OK, "{opened}");
    assert_eq!(opened, json!({ "session_id": id, "created": false }));
    let (_, session) = app.get(&format!("/api/prep-sessions/{id}"), Some(&t)).await;
    assert_eq!(session["source_worksheet"], Value::Null);
    assert_eq!(session["source_worksheet_id"], Value::Null);
}

const DRAFTS: &str = "/api/draft-reviews";

#[tokio::test]
async fn a_converted_draft_gets_a_conversation_that_reads_its_check() {
    let app = test_app!();
    let t = app.teacher("T-WSCHAT-5", "general").await;
    let other = app.teacher("T-WSCHAT-6", "general").await;
    let unit = app.create_unit(&t, "Unit without CoRe").await;
    let (s, v) = app
        .post(
            DRAFTS,
            Some(&t),
            json!({
                "unit_id": unit,
                "material": { "title": "The Umbrella Stand", "text": PASSAGE },
                "draft": { "title": "Umbrella worksheet",
                           "text": "Content objective\nStudents explain why the neighbors helped.\n\nRead the story and mark the clues." },
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let review = v["id"].as_i64().unwrap();
    let path = format!("{DRAFTS}/{review}");
    let (s, v) = app
        .post(
            &format!("{path}/checks"),
            Some(&t),
            json!({ "version_no": 1 }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let check = v["id"].as_i64().unwrap();
    for _ in 0..200 {
        let (_, d) = app.get(&path, Some(&t)).await;
        if d["check"]["status"] != "running" {
            assert_eq!(d["check"]["status"], "done", "{d}");
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let (s, v) = app
        .put(
            &format!("{path}/checks/{check}/decisions/4"),
            Some(&t),
            json!({ "choice": "keep", "reason": "課堂會另外提供圖片。" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app
        .post(
            &format!("{path}/convert"),
            Some(&t),
            json!({ "version_no": 1 }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let ws = v["worksheet_id"].as_i64().unwrap();
    let conversions_before: Vec<(i64, i32, Option<i64>)> = sqlx::query_as(
        "SELECT review_id, version_no, worksheet_id FROM draft_review_conversions ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();

    let (s, _) = open(&app, &other, ws).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, opened) = open(&app, &t, ws).await;
    assert_eq!(s, StatusCode::CREATED, "{opened}");
    let id = opened["session_id"].as_i64().unwrap();
    let (_, session) = app.get(&format!("/api/prep-sessions/{id}"), Some(&t)).await;
    assert_eq!(session["source_worksheet"]["entry"], "draft_review");
    assert_eq!(
        session["source_worksheet"]["draft_review"],
        json!({"review_id": review, "version_no": 1, "title": "Umbrella worksheet"})
    );
    let (_, sessions) = app.get("/api/prep-sessions", Some(&t)).await;
    assert_eq!(
        sessions["sessions"][0]["source_worksheet_entry"],
        "draft_review"
    );
    assert_eq!(session["title"], "Umbrella worksheet");

    // The chat reads the check: what is missing, where (named as the worksheet names the block
    // now, with the id its tools take), and what the teacher decided.
    chat(
        &app,
        &t,
        id,
        json!({ "kind": "chat", "request": "FAKE_CHAT_ASK 照 SIOP 1-2 的缺項，建議我改哪一區、怎麼改？" }),
    )
    .await;
    let calls = chat_calls(&app).await;
    let (snapshot, prompt) = calls.last().unwrap();
    let origin = &snapshot["prep"]["worksheet_origin"];
    assert_eq!(origin["source"], "draft_review");
    assert_eq!(origin["review_id"], review);
    assert_eq!(origin["check_id"], check);
    assert_eq!(origin["check_version_no"], 1);
    assert_eq!(origin["converted_version_no"], 1);
    assert_eq!(origin["decisions"], 1);
    let prompt = prompt.as_ref().unwrap().to_string();
    for expected in [
        "最近一次完成的 SIOP 檢核（第 1 版初稿，就是轉入的那一版）",
        "- 1-2 內容目標與語言目標：部分符合；缺項：內容目標；依據：A 區（block_id: b1）第 1 行「Content objective」",
        "- 5 依程度調整：未見；缺項：程度分層；依據：初稿上沒有可引用的位置",
        "老師選了「保留原設計」，理由：課堂會另外提供圖片。",
        // Where the check suggests the change (#203), named the same way.
        "第 1 行「Content objective」；檢核建議在A 區（block_id: b1）前面新增一區",
        "；檢核建議修改A 區（block_id: b1）；老師選了「保留原設計」",
        "依據：初稿上沒有可引用的位置；檢核建議在B 區（block_id: b2）後面新增一區",
        "符合的項目：3",
    ] {
        assert!(prompt.contains(expected), "{expected}\n{prompt}");
    }
    // The interaction's own record keeps only its length and hash (the draft is the teacher's).
    let logged = snapshot["prompt"]["user"].as_str().unwrap();
    assert!(logged.contains("［學習單來源與初稿檢核："), "{logged}");
    assert!(!logged.contains("Content objective"), "{logged}");

    // The chat changes the converted worksheet.
    let (_, before) = app.get(&format!("/api/worksheets/{ws}"), Some(&t)).await;
    let turn = chat(
        &app,
        &t,
        id,
        json!({ "kind": "chat", "request": "FAKE_CHAT_BLOCKS 加一區" }),
    )
    .await;
    assert!(
        turn["result"]["version_no"].as_i64().unwrap() > before["version_no"].as_i64().unwrap(),
        "{turn}"
    );
    let (_, after) = app.get(&format!("/api/worksheets/{ws}"), Some(&t)).await;
    assert_eq!(
        after["content"]["blocks"].as_array().unwrap().len(),
        before["content"]["blocks"].as_array().unwrap().len() + 1
    );

    // The source is logged; the conversion record is left as it was.
    let logs = created_logs(&app).await;
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["source"], "draft_review");
    assert_eq!(logs[0]["source_id"], review);
    assert_eq!(logs[0]["review_id"], review);
    assert_eq!(logs[0]["review_version_no"], 1);
    assert_eq!(logs[0]["unit_id"], unit);
    assert_eq!(logs[0]["worksheet_id"], ws);
    let conversions_after: Vec<(i64, i32, Option<i64>)> = sqlx::query_as(
        "SELECT review_id, version_no, worksheet_id FROM draft_review_conversions ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(conversions_after, conversions_before);
}
