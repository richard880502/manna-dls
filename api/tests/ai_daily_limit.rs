//! 每日 AI 用量上限 (docs/API.md「每日 AI 用量上限」): a `teacher` account gets at most the PI's
//! limit of model calls per Taiwan day; a call over it is not sent, does not count, and tells the
//! teacher why. Other roles, pictures, OCR and the memory index are not limited.

#[macro_use]
mod common;

use axum::http::StatusCode;
use manna_api::ai::pipeline::MSG_DAILY_LIMIT;
use serde_json::{json, Value};

use common::fixtures::{UMBRELLA_1, UMBRELLA_3, UMBRELLA_4};
use common::{err_code, TestApp};

/// A unit with one CoRe answer, and the `/api/core/assist` request for it (one model call each).
async fn assist_for(app: &TestApp, token: &str) -> Value {
    let unit = app.create_unit(token, "Unit 1").await;
    let (s, core) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(token),
            json!({ "focuses": [{ "position": 1, "big_idea": "倒裝句", "responses": {
                "Q1": { "answer": "學生能用倒裝句", "status": "filled", "content_source": "self" } } }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{core}");
    let focus = core["focuses"][0]["id"].as_i64().unwrap();
    json!({ "unit_id": unit, "focus_id": focus, "question_id": "Q1", "level": 1 })
}

async fn assist(app: &TestApp, token: &str, request: &Value) -> Value {
    let (s, r) = app
        .post("/api/core/assist", Some(token), request.clone())
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    r
}

async fn set_limit(app: &TestApp, pi: &str, limit: i64) -> Value {
    let (s, v) = app
        .put(
            "/api/admin/ai-daily-limit",
            Some(pi),
            json!({ "limit": limit }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v
}

async fn held_back(app: &TestApp, teacher_id: i64) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ai_interactions
          WHERE teacher_id = $1 AND error_detail LIKE 'daily_limit:%'",
    )
    .bind(teacher_id)
    .fetch_one(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn the_pi_sets_the_limit_and_nobody_else() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let teacher = app.teacher("T-LIMIT-0", "general").await;

    let (s, v) = app.get("/api/admin/ai-daily-limit", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v,
        json!({ "limit": 200, "default": 200, "reached_today": 0 })
    );
    let (s, _) = app.get("/api/admin/ai-daily-limit", Some(&teacher)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app
        .put(
            "/api/admin/ai-daily-limit",
            Some(&teacher),
            json!({ "limit": 9999 }),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app.get("/api/admin/ai-daily-limit", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    for bad in [
        json!({ "limit": -1 }),
        json!({ "limit": 100_001 }),
        json!({ "limit": "50" }),
        json!({}),
    ] {
        let (s, v) = app
            .put("/api/admin/ai-daily-limit", Some(&pi), bad.clone())
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}: {v}");
        assert_eq!(err_code(&v), "bad_request");
    }
    let v = set_limit(&app, &pi, 30).await;
    assert_eq!(v["limit"], 30);
    let logged: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'setting_changed'
           AND payload->>'key' = 'ai_daily_limit'",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(
        logged,
        [json!({ "key": "ai_daily_limit", "from": null, "to": 30 })]
    );
}

#[tokio::test]
async fn a_teacher_over_the_limit_is_held_back_until_tomorrow() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let (teacher, teacher_id) = app.teacher_with_id("T-LIMIT-1", "general").await;
    let request = assist_for(&app, &teacher).await;
    set_limit(&app, &pi, 2).await;

    for _ in 0..2 {
        assert_eq!(assist(&app, &teacher, &request).await["status"], "shown");
    }
    // The third call is not sent: the teacher is told why.
    let r = assist(&app, &teacher, &request).await;
    assert_eq!(r["status"], "error", "{r}");
    assert_eq!(r["message"], MSG_DAILY_LIMIT);
    assert_eq!(r["output"], Value::Null);
    assert_eq!(held_back(&app, teacher_id).await, 1);
    let (_, v) = app.get("/api/admin/ai-daily-limit", Some(&pi)).await;
    assert_eq!(v["reached_today"], 1);

    // Held-back calls do not count: one more allowed call goes through, then it stops again.
    set_limit(&app, &pi, 3).await;
    assert_eq!(assist(&app, &teacher, &request).await["status"], "shown");
    assert_eq!(assist(&app, &teacher, &request).await["status"], "error");

    // A new day (Taiwan time): the calls of yesterday no longer count.
    app.rewrite_history(
        sqlx::query(
            "UPDATE ai_interactions SET created_at = created_at - interval '1 day'
              WHERE teacher_id = $1",
        )
        .bind(teacher_id),
    )
    .await;
    assert_eq!(assist(&app, &teacher, &request).await["status"], "shown");

    // 0: no limit at all.
    set_limit(&app, &pi, 0).await;
    for _ in 0..4 {
        assert_eq!(assist(&app, &teacher, &request).await["status"], "shown");
    }
}

#[tokio::test]
async fn other_roles_and_other_kinds_of_calls_are_not_limited() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let (teacher, teacher_id) = app.teacher_with_id("T-LIMIT-2", "general").await;
    let (manager, manager_id) = app.teacher_with_id("KB-LIMIT-2", "general").await;
    let (s, _) = app
        .patch(
            &format!("/api/admin/accounts/{manager_id}"),
            Some(&pi),
            json!({ "role": "kb_manager" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    set_limit(&app, &pi, 1).await;

    // The PI and a 知識庫管理員 are accounts the PI made: never limited.
    let pi_request = assist_for(&app, &pi).await;
    let manager_request = assist_for(&app, &manager).await;
    for _ in 0..3 {
        assert_eq!(assist(&app, &pi, &pi_request).await["status"], "shown");
        assert_eq!(
            assist(&app, &manager, &manager_request).await["status"],
            "shown"
        );
    }

    // Pictures, OCR and the memory index have their own limits and do not use up the teacher's.
    for module in ["worksheet_image", "material_ocr", "memory_graph_extract"] {
        sqlx::query(
            "INSERT INTO ai_interactions (teacher_id, module, input_snapshot, provider, model, status)
             VALUES ($1, $2, '{}', 'fake', 'fake-model', 'shown')",
        )
        .bind(teacher_id)
        .bind(module)
        .execute(&app.db)
        .await
        .unwrap();
    }
    let request = assist_for(&app, &teacher).await;
    assert_eq!(assist(&app, &teacher, &request).await["status"], "shown");
    assert_eq!(assist(&app, &teacher, &request).await["status"], "error");
}

#[tokio::test]
async fn a_conversation_turn_over_the_limit_fails_and_says_why() {
    let app = test_app!();
    let pi = app.pi_token().await;
    let (teacher, teacher_id) = app.teacher_with_id("T-LIMIT-3", "general").await;
    let text = format!("{UMBRELLA_1}\n\n{UMBRELLA_3}\n\n{UMBRELLA_4}");
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(&teacher),
            json!({ "kind": "worksheet", "material": { "title": "The Umbrella Stand", "text": text } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let done = app.wait_session(&teacher, id).await;
    assert_eq!(done["turns"][0]["status"], "done", "{done}");

    // The worksheet's SIOP 自我檢核 runs on its own once the turn closes, and `wait_session` does not
    // wait for it. Wait for it here so that its call counts in `used` instead of being sent after
    // the limit is set (and held back too).
    let turn_id = done["turns"][0]["id"].as_i64().unwrap();
    app.poll_until(
        &format!("/api/prep-sessions/{id}/turns/{turn_id}/siop-check"),
        &teacher,
        |v| v["status"] != "running",
        "SIOP self-check",
    )
    .await;

    // Exactly what the worksheet used: the next call is one too many.
    let used: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ai_interactions
          WHERE teacher_id = $1 AND module <> ALL($2)",
    )
    .bind(teacher_id)
    .bind(&manna_api::ai::daily_limit::NOT_COUNTED[..])
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(used > 0);
    set_limit(&app, &pi, used).await;

    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{id}/turns"),
            Some(&teacher),
            json!({ "kind": "chat", "request": "第 2 段在講什麼？ FAKE_CHAT_ASK" }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let done = app.wait_session(&teacher, id).await;
    let turn = done["turns"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(turn["status"], "failed", "{turn}");
    assert_eq!(turn["error"], MSG_DAILY_LIMIT);
    assert_eq!(held_back(&app, teacher_id).await, 1);

    // A new worksheet: like any failed model step, each step that writes with the model says why.
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(&teacher),
            json!({ "kind": "worksheet", "material": { "title": "Again", "text": text } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let done = app.wait_session(&teacher, v["id"].as_i64().unwrap()).await;
    let steps = done["turns"][0]["progress"]["steps"]
        .as_array()
        .unwrap()
        .clone();
    let held: Vec<&str> = steps
        .iter()
        .filter(|step| step["message"] == MSG_DAILY_LIMIT)
        .map(|step| step["key"].as_str().unwrap())
        .collect();
    assert!(held.contains(&"tasks"), "{steps:?}");
    // The SIOP check runs on its own afterwards and may not be done yet; when it is, it may find
    // no items to check (the writing steps were held back), so it is left out here.
    for step in steps
        .iter()
        .filter(|step| step["key"] != "siop" && step["status"] == "failed")
    {
        assert_eq!(step["message"], MSG_DAILY_LIMIT, "{steps:?}");
    }
}
