//! Teacher draft → SIOP evidence and decisions → manual revision → recheck → worksheet.

#[macro_use]
mod common;

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{json, Value};

const ROOT: &str = "/api/draft-reviews";

async fn create(app: &common::TestApp, token: &str, unit: i64, marker: &str) -> String {
    let (status, data) = app.post(ROOT, Some(token), json!({
        "unit_id": unit,
        "material": { "title": "The Umbrella Stand", "text": "A woman put an umbrella outside her shop.\n\nHer neighbors left more umbrellas." },
        "draft": { "title": "Umbrella worksheet", "text": format!("Content objective\nStudents explain why the neighbors helped.\n\nRead the story. {marker}") },
    })).await;
    assert_eq!(status, StatusCode::CREATED, "{data}");
    format!("{ROOT}/{}", data["id"])
}

async fn start(app: &common::TestApp, token: &str, path: &str, version: i32) -> i64 {
    let (status, data) = app
        .post(
            &format!("{path}/checks"),
            Some(token),
            json!({ "version_no": version }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{data}");
    data["id"].as_i64().unwrap()
}

async fn settled(app: &common::TestApp, token: &str, path: &str) -> Value {
    for _ in 0..200 {
        let (status, data) = app.get(path, Some(token)).await;
        assert_eq!(status, StatusCode::OK, "{data}");
        if data["check"]["status"] != "running" {
            return data;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("draft review is still running");
}

fn item<'a>(check: &'a Value, id: &str) -> &'a Value {
    check["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|it| it["id"] == id)
        .unwrap()
}

#[tokio::test]
async fn a_teacher_can_review_record_decisions_edit_recheck_and_convert() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-1", "general").await;
    let another = app.teacher("T-DRAFT-2", "general").await;
    let unit = app.create_unit(&teacher, "Unit without CoRe").await;
    let path = create(&app, &teacher, unit, "[[draft-rewrite-once]]").await;
    assert_eq!(
        app.get(&path, Some(&another)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(app.get(ROOT, Some(&another)).await.1, json!([]));
    let first = start(&app, &teacher, &path, 1).await;
    let detail = settled(&app, &teacher, &path).await;
    let checked = &detail["check"];
    assert_eq!(checked["status"], "done", "{detail}");
    assert_eq!(checked["core_used"], false);
    assert_eq!(checked["items"].as_array().unwrap().len(), 22);
    assert_eq!(item(checked, "1-2")["rating"], "partial");
    assert_eq!(
        item(checked, "1-2")["evidence"],
        json!([
            { "block": "A", "line": 1, "page": null, "quote": "Content objective" }
        ])
    );
    assert_eq!(item(checked, "3")["rating"], "met");
    assert_eq!(item(checked, "5")["rating"], "not_seen");
    assert_eq!(item(checked, "5")["evidence"], json!([]));
    // Where to make the change, apart from the evidence: in a block, or a new block beside one.
    assert_eq!(
        item(checked, "1-2")["fix_at"],
        json!({ "block": "A", "place": "before" })
    );
    assert_eq!(
        item(checked, "4")["fix_at"],
        json!({ "block": "A", "place": "in" })
    );
    assert_eq!(item(checked, "3")["fix_at"], Value::Null);
    assert_eq!(
        item(checked, "5")["fix_at"],
        json!({ "block": "B", "place": "after" })
    );
    for id in ["10", "18", "25", "26"] {
        assert_eq!(item(&detail, id)["scope"], "classroom");
        assert!(checked["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|it| it["id"] != id));
    }
    assert!(!detail.to_string().contains("替代題目"));
    assert!(!detail.to_string().contains("請用三句話寫出故事的結尾"));
    let attempts: Vec<(i32, String)> = sqlx::query_as(
        "SELECT attempt, status FROM ai_interactions WHERE module = 'siop_draft_check' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(attempts, [(1, "blocked".into()), (2, "shown".into())]);

    let decisions = format!("{path}/checks/{first}/decisions");
    assert_eq!(
        app.put(
            &format!("{decisions}/4"),
            Some(&teacher),
            json!({ "choice": "keep", "reason": " " })
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        app.put(
            &format!("{decisions}/10"),
            Some(&teacher),
            json!({ "choice": "revise" })
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    for (id, choice, reason) in [
        ("1-2", "revise", ""),
        ("4", "keep", "課堂會另外提供圖片。"),
        ("5", "not_applicable", ""),
    ] {
        let (status, body) = app
            .put(
                &format!("{decisions}/{id}"),
                Some(&teacher),
                json!({
                    "choice": choice, "reason": reason,
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["choice"], choice);
    }
    let save = json!({
        "version_no": 1,
        "blocks": [
            { "text": "Students explain why the neighbors helped.\nStudents compare their reasons in pairs.", "from": 0 },
            { "text": "Read and mark the clues.", "from": 1 }
        ],
    });
    let (status, body) = app
        .post(&format!("{path}/versions"), Some(&teacher), save.clone())
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["version_no"], 2);
    assert_eq!(
        app.post(&format!("{path}/versions"), Some(&teacher), save)
            .await
            .0,
        StatusCode::CONFLICT
    );
    let rerun = start(&app, &teacher, &path, 2).await;
    let after = settled(&app, &teacher, &path).await;
    assert_eq!(after["check"]["id"], rerun);
    assert_eq!(after["version_no"], 2);
    assert_eq!(after["versions"].as_array().unwrap().len(), 2);
    assert_eq!(after["decisions"], json!([]));
    assert_eq!(
        item(&after["check"], "1-2")["evidence"][0]["quote"],
        "Students explain why the neighbors helped."
    );
    let before = app
        .get(
            &format!("{path}?version_no=1&check_id={first}"),
            Some(&teacher),
        )
        .await
        .1;
    assert_eq!(before["blocks"], detail["blocks"]);
    assert_eq!(before["decisions"].as_array().unwrap().len(), 3);
    assert_eq!(before["decisions"][1]["reason"], "課堂會另外提供圖片。");
    // A check finished before fix_at existed still opens, without positions.
    sqlx::query(
        "UPDATE draft_review_checks
            SET items = (SELECT jsonb_agg(item - 'fix_at') FROM jsonb_array_elements(items) item)
          WHERE id = $1",
    )
    .bind(first)
    .execute(&app.db)
    .await
    .unwrap();
    let (status, old) = app
        .get(
            &format!("{path}?version_no=1&check_id={first}"),
            Some(&teacher),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{old}");
    assert_eq!(item(&old["check"], "1-2")["fix_at"], Value::Null);
    assert_eq!(item(&old["check"], "1-2")["rating"], "partial");

    let (status, converted) = app
        .post(
            &format!("{path}/convert"),
            Some(&teacher),
            json!({ "version_no": 2 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{converted}");
    let (_, repeated) = app
        .post(
            &format!("{path}/convert"),
            Some(&teacher),
            json!({ "version_no": 2 }),
        )
        .await;
    assert_eq!(converted, repeated);
    let worksheet_id = converted["worksheet_id"].as_i64().unwrap();
    let (_, worksheet) = app
        .get(&format!("/api/worksheets/{worksheet_id}"), Some(&teacher))
        .await;
    assert_eq!(worksheet["generated"], true, "{worksheet}");
    assert_eq!(
        worksheet["content"]["blocks"][1]["instructions"], "Read and mark the clues.",
        "{worksheet}"
    );
    assert_eq!(worksheet["content"]["blocks"][1]["origin"], "teacher");
    let events: Vec<(String, Value)> = sqlx::query_as(
        "SELECT event, payload FROM usage_logs WHERE event LIKE 'draft_review_%' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert!(events
        .iter()
        .any(|(event, p)| event == "draft_review_check_started"
            && p["check_id"] == rerun
            && p["rerun"] == true));
    assert!(events
        .iter()
        .any(|(event, p)| event == "draft_review_converted" && p["worksheet_id"] == worksheet_id));
}

#[tokio::test]
async fn only_the_applicable_items_receive_filled_core_context() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-CORE", "general").await;
    let unit = app.create_unit(&teacher, "Unit with CoRe").await;
    let (status, body) = app.put(&format!("/api/units/{unit}/core/draft"), Some(&teacher), json!({
        "focuses": [{ "position": 1, "big_idea": "Trust in this community", "responses": {
            "Q1": { "answer": "Identify acts of trust", "status": "filled", "content_source": "self" },
            "Q2": { "answer": "This question is excluded", "status": "filled", "content_source": "self" },
            "Q5": { "answer": "Anticipate misleading clues", "status": "filled", "content_source": "self" },
            "Q7": { "answer": "Group clues by speaker", "status": "filled", "content_source": "self" },
            "Q8": { "answer": "Explain a choice in writing", "status": "filled", "content_source": "self" }
        }}],
    })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let path = create(&app, &teacher, unit, "").await;
    let check = start(&app, &teacher, &path, 1).await;
    let detail = settled(&app, &teacher, &path).await;
    assert_eq!(detail["check"]["core_used"], true);
    assert_eq!(detail["check"]["status"], "done", "{detail}");
    let (core, interactions): (Value, Vec<i64>) = sqlx::query_as(
        "SELECT core_context, interaction_ids FROM draft_review_checks WHERE id = $1",
    )
    .bind(check)
    .fetch_one(&app.db)
    .await
    .unwrap();
    let core = core.as_array().unwrap();
    assert_eq!(
        core.iter()
            .map(|row| row["question_id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Q1", "Q5", "Q7", "Q8"]
    );
    assert_eq!(core[0]["big_idea"], "Trust in this community");
    assert_eq!(interactions.len(), 2);
    let calls: Vec<Value> = sqlx::query_scalar(
        "SELECT input_snapshot FROM ai_interactions WHERE id = ANY($1) ORDER BY id",
    )
    .bind(interactions)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(calls[0]["prep"]["core_used"], false);
    assert_eq!(calls[0]["prep"]["items"].as_array().unwrap().len(), 19);
    assert_eq!(calls[1]["prep"]["core_used"], true);
    assert_eq!(calls[1]["prep"]["items"], json!(["1-2", "23-24", "30"]));
}

#[tokio::test]
async fn a_paste_ready_replacement_is_retried_then_blocked_when_it_persists() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-BLOCK", "general").await;
    let unit = app.create_unit(&teacher, "Draft unit").await;
    let path = create(&app, &teacher, unit, "[[draft-rewrite-always]]").await;
    start(&app, &teacher, &path, 1).await;
    let detail = settled(&app, &teacher, &path).await;
    assert_eq!(detail["check"]["status"], "failed");
    assert_eq!(detail["check"]["items"], json!([]));
    assert!(!detail.to_string().contains("請用三句話寫出故事的結尾"));
    let attempts: Vec<(i32, String)> = sqlx::query_as(
        "SELECT attempt, status FROM ai_interactions WHERE module = 'siop_draft_check' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(attempts, [(1, "blocked".into()), (2, "blocked".into())]);
}

#[tokio::test]
async fn draft_checks_run_with_the_durable_ai_queue_enabled() {
    let app = test_app!(|config| config.ai_queue_enabled = true);
    let teacher = app.teacher("T-DRAFT-QUEUE", "general").await;
    let unit = app.create_unit(&teacher, "Draft unit").await;
    let path = create(&app, &teacher, unit, "").await;
    let check_id = start(&app, &teacher, &path, 1).await;
    let queued: (String, String) = sqlx::query_as(
        "SELECT kind, status FROM ai_jobs WHERE ref_kind = 'draft_review_check' AND ref_id = $1",
    )
    .bind(check_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(queued, ("draft_review_check".into(), "queued".into()));
    assert_eq!(
        app.post(
            &format!("{path}/checks"),
            Some(&teacher),
            json!({ "version_no": 1 })
        )
        .await
        .0,
        StatusCode::CONFLICT,
    );
    let worker = tokio::spawn(manna_api::queue::dispatcher::run(app.state.clone()));
    let detail = settled(&app, &teacher, &path).await;
    assert_eq!(detail["check"]["id"], check_id);
    assert_eq!(detail["check"]["status"], "done", "{detail}");
    app.state.queue.stop();
    worker.await.unwrap();
}

#[tokio::test]
async fn limits_are_explained_in_words_a_teacher_can_act_on() {
    let app = test_app!();
    let teacher = app.teacher("T-DRAFT-LIMITS", "general").await;
    let post = |text: String| {
        let app = &app;
        let teacher = &teacher;
        async move {
            let (status, data) = app
                .post(ROOT, Some(teacher), json!({
                    "material": { "title": "The Umbrella Stand", "text": "A woman put an umbrella outside her shop." },
                    "draft": { "title": "Umbrella worksheet", "text": text },
                }))
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{data}");
            data["error"]["message"].as_str().unwrap().to_string()
        }
    };
    // Pasted text keeps its blank-line blocks: 61 of them are too many.
    let many = (1..=61)
        .map(|i| format!("Question {i}."))
        .collect::<Vec<_>>()
        .join("\n\n");
    let message = post(many).await;
    assert!(
        message.contains("最多 60 個區塊") && message.contains("空一行"),
        "{message}"
    );
    let long = (0..5)
        .map(|_| "word ".repeat(700))
        .collect::<Vec<_>>()
        .join("\n\n");
    let message = post(long).await;
    assert!(message.contains("檢核最多 16,000 字"), "{message}");
}
