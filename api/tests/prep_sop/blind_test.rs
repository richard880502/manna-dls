//! 模型盲測 (#615): which model a new prep session gets, and the models its turns use.
//!
//! The test app runs with `AI_PROVIDER=fake`: the platform's model is `fake` / `fake-model`, and
//! the fake provider answers any model name (recorded in `ai_interactions.model`). A round is made
//! directly with SQL (the admin API only accepts OpenAI and NCHC).

use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::fixtures::UMBRELLA as P;

/// A round with the given models (`(name, weight)`), made directly with SQL: a passing
/// `blind_model_tests` row per model, one `blind_rounds` row and the `blind_round_models` rows.
/// Returns the round id and the model ids (in the order given).
async fn round(app: &common::TestApp, models: &[(&str, i32)]) -> (i64, Vec<i64>) {
    let (_, pi) = app.account("PI-BT", "general", "pi").await;
    let round_id: i64 =
        sqlx::query_scalar("INSERT INTO blind_rounds (started_by) VALUES ($1) RETURNING id")
            .bind(pi)
            .fetch_one(&app.db)
            .await
            .expect("blind round");
    let mut model_ids = Vec::new();
    for (i, (name, weight)) in models.iter().enumerate() {
        let settings = json!({
            "provider": "fake",
            "model": name,
            "effort": "medium",
            "timeout_secs": 60,
            "thinking": false,
        });
        let test_id: i64 = sqlx::query_scalar(
            "INSERT INTO blind_model_tests (actor_id, settings, ok, latency_ms)
             VALUES ($1, $2, true, 100) RETURNING id",
        )
        .bind(pi)
        .bind(&settings)
        .fetch_one(&app.db)
        .await
        .expect("blind model test");
        let model_id: i64 = sqlx::query_scalar(
            "INSERT INTO blind_round_models
                (round_id, position, settings, provider, model, weight, test_id)
             VALUES ($1, $2, $3, 'fake', $4, $5, $6) RETURNING id",
        )
        .bind(round_id)
        .bind(i as i32)
        .bind(&settings)
        .bind(name)
        .bind(weight)
        .bind(test_id)
        .fetch_one(&app.db)
        .await
        .expect("blind round model");
        model_ids.push(model_id);
    }
    (round_id, model_ids)
}

fn session_body() -> Value {
    json!({
        "kind": "worksheet",
        "material": {"title": "The Umbrella Stand", "text": P.join("\n\n")},
    })
}

async fn create_session(app: &common::TestApp, t: &str) -> Value {
    let (s, v) = app
        .post("/api/prep-sessions", Some(t), session_body())
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    v
}

fn last_turn(session: &Value) -> Value {
    session["turns"].as_array().unwrap().last().unwrap().clone()
}

/// Waits until the session's last turn is done and its SIOP self-check is no longer running.
async fn settled(app: &common::TestApp, t: &str, id: i64) -> Value {
    app.poll_until(
        &format!("/api/prep-sessions/{id}"),
        t,
        |v| {
            let turns = v["turns"].as_array().expect("turns");
            let last = turns.last().expect("at least one turn");
            v["running"] == false
                && !matches!(last["siop_check"]["status"].as_str(), Some("running"))
        },
        "prep session and its self-check",
    )
    .await
}

/// The models a worksheet's generation jobs used.
async fn generation_models(app: &common::TestApp, worksheet_id: i64) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT DISTINCT i.model FROM worksheet_jobs j
          JOIN ai_interactions i ON i.id = j.interaction_id
          WHERE j.worksheet_id = $1 ORDER BY 1",
    )
    .bind(worksheet_id)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

/// The models a turn's SIOP self-check used.
async fn selfcheck_models(app: &common::TestApp, turn_id: i64) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT DISTINCT i.model FROM siop_checks c
          JOIN ai_interactions i ON i.id = c.interaction_id
          WHERE c.turn_id = $1 ORDER BY 1",
    )
    .bind(turn_id)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

async fn model_name(app: &common::TestApp, model_id: i64) -> String {
    sqlx::query_scalar::<_, String>("SELECT model FROM blind_round_models WHERE id = $1")
        .bind(model_id)
        .fetch_one(&app.db)
        .await
        .expect("round model name")
}

async fn assigned_model(app: &common::TestApp, session_id: i64) -> Option<i64> {
    sqlx::query_scalar("SELECT model_id FROM prep_session_models WHERE session_id = $1")
        .bind(session_id)
        .fetch_optional(&app.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn without_a_round_nothing_changes() {
    let app = test_app!();
    let t = app.teacher("T-BT-1", "general").await;
    let session = create_session(&app, &t).await;
    let id = session["id"].as_i64().unwrap();
    let session = settled(&app, &t, id).await;
    assert_eq!(session["comparing"], false);
    let turn = last_turn(&session);
    assert_eq!(turn["compared"], false);
    assert_eq!(assigned_model(&app, id).await, None);
    let worksheet_id = turn["worksheet"]["id"].as_i64().unwrap();
    assert_eq!(generation_models(&app, worksheet_id).await, ["fake-model"]);
}

#[tokio::test]
async fn each_new_session_gets_a_model_and_keeps_it() {
    let app = test_app!();
    let t = app.teacher("T-BT-2", "general").await;
    let (_round, model_ids) = round(&app, &[("fake-a", 1), ("fake-b", 1)]).await;
    let s1 = create_session(&app, &t).await;
    let id1 = s1["id"].as_i64().unwrap();
    let s2 = create_session(&app, &t).await;
    let id2 = s2["id"].as_i64().unwrap();
    // One session got each model.
    let m1 = assigned_model(&app, id1)
        .await
        .expect("session 1 assignment");
    let m2 = assigned_model(&app, id2)
        .await
        .expect("session 2 assignment");
    assert_ne!(m1, m2);
    let mut expected = model_ids.clone();
    expected.sort();
    let mut got = vec![m1, m2];
    got.sort();
    assert_eq!(got, expected);

    let session1 = settled(&app, &t, id1).await;
    let session2 = settled(&app, &t, id2).await;
    assert_eq!(session1["comparing"], true);
    assert_eq!(session2["comparing"], true);
    let turn1 = last_turn(&session1);
    let turn2 = last_turn(&session2);
    assert_eq!(turn1["compared"], true);
    assert_eq!(turn2["compared"], true);
    // Each worksheet's generation used its session's model only.
    let name1 = model_name(&app, m1).await;
    let name2 = model_name(&app, m2).await;
    let w1 = turn1["worksheet"]["id"].as_i64().unwrap();
    let w2 = turn2["worksheet"]["id"].as_i64().unwrap();
    assert_eq!(generation_models(&app, w1).await, [name1.as_str()]);
    assert_eq!(generation_models(&app, w2).await, [name2.as_str()]);
    // The SIOP self-check used the platform's model.
    assert_eq!(
        selfcheck_models(&app, turn1["id"].as_i64().unwrap()).await,
        ["fake-model"]
    );
    assert_eq!(
        selfcheck_models(&app, turn2["id"].as_i64().unwrap()).await,
        ["fake-model"]
    );
    // A second worksheet turn in the first session uses the same model.
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{id1}/turns"),
            Some(t.as_str()),
            json!({"kind": "worksheet", "request": "再出一份"}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let session1b = settled(&app, &t, id1).await;
    let turn1b = last_turn(&session1b);
    let w1b = turn1b["worksheet"]["id"].as_i64().unwrap();
    assert_eq!(generation_models(&app, w1b).await, [name1.as_str()]);
    // The session JSON never names the model.
    let text = session1b.to_string();
    assert!(!text.contains("fake-a"), "{text}");
    assert!(!text.contains("fake-b"), "{text}");
}

#[tokio::test]
async fn two_sessions_at_once_get_different_models() {
    let app = test_app!();
    let t = app.teacher("T-BT-3", "general").await;
    let (_round, model_ids) = round(&app, &[("fake-a", 1), ("fake-b", 1)]).await;
    let ((s1, v1), (s2, v2)) = tokio::join!(
        app.post("/api/prep-sessions", Some(t.as_str()), session_body()),
        app.post("/api/prep-sessions", Some(t.as_str()), session_body()),
    );
    assert_eq!(s1, StatusCode::CREATED, "{v1}");
    assert_eq!(s2, StatusCode::CREATED, "{v2}");
    let id1 = v1["id"].as_i64().unwrap();
    let id2 = v2["id"].as_i64().unwrap();
    let m1 = assigned_model(&app, id1)
        .await
        .expect("session 1 assignment");
    let m2 = assigned_model(&app, id2)
        .await
        .expect("session 2 assignment");
    assert_ne!(m1, m2);
    let mut expected = model_ids.clone();
    expected.sort();
    let mut got = vec![m1, m2];
    got.sort();
    assert_eq!(got, expected);
}

#[tokio::test]
async fn weights_are_respected_per_teacher() {
    let app = test_app!();
    let t = app.teacher("T-BT-4", "general").await;
    let (round_id, model_ids) = round(&app, &[("fake-a", 2), ("fake-b", 1)]).await;
    for _ in 0..3 {
        let (s, v) = app
            .post("/api/prep-sessions", Some(t.as_str()), session_body())
            .await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
    }
    let counts: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT model_id, count(*) FROM prep_session_models
          WHERE round_id = $1 GROUP BY model_id ORDER BY model_id",
    )
    .bind(round_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(counts, vec![(model_ids[0], 2), (model_ids[1], 1)]);
}

#[tokio::test]
async fn a_stopped_model_hands_its_sessions_to_the_platform() {
    let app = test_app!();
    let t = app.teacher("T-BT-5", "general").await;
    let (_round, model_ids) = round(&app, &[("fake-a", 1), ("fake-b", 1)]).await;
    let s = create_session(&app, &t).await;
    let id = s["id"].as_i64().unwrap();
    let model_id = assigned_model(&app, id).await.expect("assignment");
    settled(&app, &t, id).await;
    // Stop that model.
    sqlx::query("UPDATE blind_round_models SET stopped_at = now() WHERE id = $1")
        .bind(model_id)
        .execute(&app.db)
        .await
        .unwrap();
    // A new turn in the same session: not compared, excluded, the platform's model.
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{id}/turns"),
            Some(t.as_str()),
            json!({"kind": "worksheet", "request": "再出一份"}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let session = settled(&app, &t, id).await;
    assert_eq!(session["comparing"], false);
    let turn = last_turn(&session);
    assert_eq!(turn["compared"], false);
    let turn_id = turn["id"].as_i64().unwrap();
    let row: (Option<i64>, bool) =
        sqlx::query_as("SELECT blind_model_id, blind_excluded FROM prep_turns WHERE id = $1")
            .bind(turn_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(row, (None, true));
    let worksheet_id = turn["worksheet"]["id"].as_i64().unwrap();
    assert_eq!(generation_models(&app, worksheet_id).await, ["fake-model"]);
    // A new session now gets the other model.
    let s2 = create_session(&app, &t).await;
    let id2 = s2["id"].as_i64().unwrap();
    let other = assigned_model(&app, id2)
        .await
        .expect("new session assignment");
    assert_ne!(other, model_id);
    assert!(model_ids.contains(&other));
}

#[tokio::test]
async fn sessions_from_before_the_round_stay_outside() {
    let app = test_app!();
    let t = app.teacher("T-BT-6", "general").await;
    let s = create_session(&app, &t).await;
    let id = s["id"].as_i64().unwrap();
    let session = settled(&app, &t, id).await;
    assert_eq!(session["comparing"], false);
    // Start a round after the session was made.
    let (_round, _model_ids) = round(&app, &[("fake-a", 1)]).await;
    // A new turn in the old session is not compared.
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{id}/turns"),
            Some(t.as_str()),
            json!({"kind": "worksheet", "request": "再出一份"}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let session = settled(&app, &t, id).await;
    let turn = last_turn(&session);
    assert_eq!(turn["compared"], false);
    let turn_id = turn["id"].as_i64().unwrap();
    let row: (Option<i64>, bool) =
        sqlx::query_as("SELECT blind_model_id, blind_excluded FROM prep_turns WHERE id = $1")
            .bind(turn_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(row, (None, false));
}

#[tokio::test]
async fn an_ended_round_assigns_nothing() {
    let app = test_app!();
    let t = app.teacher("T-BT-7", "general").await;
    let (round_id, _model_ids) = round(&app, &[("fake-a", 1)]).await;
    sqlx::query("UPDATE blind_rounds SET ended_at = now() WHERE id = $1")
        .bind(round_id)
        .execute(&app.db)
        .await
        .unwrap();
    let s = create_session(&app, &t).await;
    let id = s["id"].as_i64().unwrap();
    assert_eq!(assigned_model(&app, id).await, None);
}

/// The distinct models of the calls of one module, in this test's database.
async fn module_models(app: &common::TestApp, module: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT DISTINCT model FROM ai_interactions WHERE module = $1 ORDER BY 1")
        .bind(module)
        .fetch_all(&app.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_queued_run_keeps_its_model_and_its_judges_keep_the_platforms() {
    // With the AI queue on, the worksheet run is a job replayed from its stored settings: the
    // compared mark must survive it, or the Bloom judge would run on the compared model.
    let app = test_app!(|c: &mut manna_api::config::Config| c.ai_queue_enabled = true);
    let t = app.teacher("T-BT-8", "general").await;
    round(&app, &[("fake-a", 1)]).await;
    let worker = tokio::spawn(manna_api::queue::dispatcher::run(app.state.clone()));
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(t.as_str()),
            json!({ "kind": "comprehension",
                    "material": {"title": "The Umbrella Stand", "text": P.join("\n\n")} }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let session = settled(&app, &t, id).await;
    let turn = last_turn(&session);
    assert_eq!(turn["status"], "done", "{session}");
    assert_eq!(turn["compared"], true);
    let stored: Vec<Value> = sqlx::query_scalar(
        "SELECT ai_settings FROM ai_jobs WHERE kind = 'worksheet_run' AND ai_settings IS NOT NULL",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert!(!stored.is_empty());
    assert!(
        stored
            .iter()
            .all(|s| s["compared"] == true && s["model"] == "fake-a"),
        "{stored:?}"
    );
    assert_eq!(
        module_models(&app, "worksheet_bloom_level").await,
        ["fake-a"]
    );
    assert_eq!(
        module_models(&app, "worksheet_bloom_check").await,
        ["fake-model"]
    );
    assert_eq!(module_models(&app, "siop_selfcheck").await, ["fake-model"]);
    // Teachers never see which model answered: not in the session, not in the worksheet.
    let ws = turn["worksheet"]["id"].as_i64().unwrap();
    let (_, w) = app
        .get(&format!("/api/worksheets/{ws}"), Some(t.as_str()))
        .await;
    let (_, jobs) = app
        .get(&format!("/api/worksheets/{ws}/jobs"), Some(t.as_str()))
        .await;
    for text in [session.to_string(), w.to_string(), jobs.to_string()] {
        assert!(!text.contains("fake-a"), "{text}");
    }
    app.state.queue.stop();
    worker.await.unwrap();
}
