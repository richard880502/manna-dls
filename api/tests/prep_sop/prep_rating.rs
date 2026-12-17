//! 滿意度調查 (#616): a 1–5 satisfaction rating at the end of a compared, finished result.
//!
//! A turn is rateable when it belongs to the teacher, ran with a compared model, is `done`, and
//! its kind is a result kind. The helpers mirror `blind_test.rs` (a round with `fake-a`, a
//! worksheet session, `settled`, `last_turn`).

use crate::common;

use axum::http::StatusCode;
use serde_json::{json, Value};

use common::fixtures::UMBRELLA as P;

/// A round with the given models (`(name, weight)`), made directly with SQL.
async fn round(app: &common::TestApp, models: &[(&str, i32)]) -> (i64, Vec<i64>) {
    let (_, pi) = app.account("PI-PR", "general", "pi").await;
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

/// A compared, finished worksheet turn: a round with `fake-a`, then a settled worksheet session.
/// Returns the session JSON and the turn; the turn is rateable and carries no rating yet.
async fn compared_turn(app: &common::TestApp, t: &str) -> (Value, Value) {
    round(app, &[("fake-a", 1)]).await;
    let session = create_session(app, t).await;
    let id = session["id"].as_i64().unwrap();
    let session = settled(app, t, id).await;
    let turn = last_turn(&session);
    assert_eq!(turn["compared"], true, "{session}");
    assert_eq!(turn["rateable"], true, "{turn}");
    assert!(turn.get("rating").is_none(), "{turn}");
    (session, turn)
}

#[tokio::test]
async fn a_compared_result_is_rated_changed_and_read_back() {
    let app = test_app!();
    let t = app.teacher("T-PR-1", "general").await;
    let (session, turn) = compared_turn(&app, &t).await;
    let id = session["id"].as_i64().unwrap();
    let turn_id = turn["id"].as_i64().unwrap();
    let path = format!("/api/prep-sessions/{id}/turns/{turn_id}/rating");

    // The question is shown once, with nothing recorded yet.
    let (s, v) = app
        .post(&format!("{path}/shown"), Some(t.as_str()), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v,
        json!({"score": null, "reasons": [], "comment": null,
               "skipped": false, "worksheet_version_no": null})
    );

    // A save reorders the reasons and trims the comment.
    let (s, v) = app
        .put(
            &path,
            Some(t.as_str()),
            json!({"score": 4, "reasons": ["format", "difficulty"], "comment": "  不錯  "}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["score"], 4);
    assert_eq!(v["reasons"], json!(["difficulty", "format"]));
    assert_eq!(v["comment"], "不錯");
    assert_eq!(v["worksheet_version_no"], 1);
    assert_eq!(v["skipped"], false);

    // Saving again replaces the reasons and clears the comment.
    let (s, v) = app.put(&path, Some(t.as_str()), json!({"score": 2})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["score"], 2);
    assert_eq!(v["reasons"], json!([]));
    assert!(v["comment"].is_null());

    // The session carries the rating.
    let (_, session) = app
        .get(&format!("/api/prep-sessions/{id}"), Some(t.as_str()))
        .await;
    assert_eq!(last_turn(&session)["rating"]["score"], 2);

    // The row records when it was shown and when it was first rated.
    let row: (Option<bool>, Option<bool>) = sqlx::query_as(
        "SELECT (rated_at IS NOT NULL)::bool, (shown_at <= rated_at)::bool
           FROM prep_turn_ratings WHERE turn_id = $1",
    )
    .bind(turn_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(row, (Some(true), Some(true)));

    // One usage log per save, never the comment text.
    let payloads: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'prep_turn_rated' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(payloads.len(), 2, "{payloads:?}");
    for p in &payloads {
        assert!(p.get("comment").is_none(), "{p}");
        assert!(p.get("session_id").is_some(), "{p}");
        assert!(p.get("turn_id").is_some(), "{p}");
        assert!(p.get("score").is_some(), "{p}");
        assert!(p.get("reasons").is_some(), "{p}");
        assert!(p.get("commented").is_some(), "{p}");
        assert!(p.get("skipped").is_some(), "{p}");
    }
}

#[tokio::test]
async fn skipping_hides_it_until_rated() {
    let app = test_app!();
    let t = app.teacher("T-PR-2", "general").await;
    let (session, turn) = compared_turn(&app, &t).await;
    let id = session["id"].as_i64().unwrap();
    let turn_id = turn["id"].as_i64().unwrap();
    let path = format!("/api/prep-sessions/{id}/turns/{turn_id}/rating");

    let (s, v) = app
        .post(&format!("{path}/skip"), Some(t.as_str()), json!({}))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v,
        json!({"score": null, "reasons": [], "comment": null,
               "skipped": true, "worksheet_version_no": null})
    );

    let (_, session) = app
        .get(&format!("/api/prep-sessions/{id}"), Some(t.as_str()))
        .await;
    assert_eq!(last_turn(&session)["rating"]["skipped"], true);

    // Rating after a skip counts as rated.
    let (s, v) = app.put(&path, Some(t.as_str()), json!({"score": 5})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["score"], 5);
    assert_eq!(v["skipped"], false);
    let cleared: bool = sqlx::query_scalar(
        "SELECT (skipped_at IS NULL)::bool FROM prep_turn_ratings WHERE turn_id = $1",
    )
    .bind(turn_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(cleared);
}

#[tokio::test]
async fn bad_ratings_are_refused() {
    let app = test_app!();
    let t = app.teacher("T-PR-3", "general").await;
    let (session, turn) = compared_turn(&app, &t).await;
    let id = session["id"].as_i64().unwrap();
    let turn_id = turn["id"].as_i64().unwrap();
    let path = format!("/api/prep-sessions/{id}/turns/{turn_id}/rating");
    let long = "a".repeat(501);
    for body in [
        json!({"score": 0}),
        json!({"score": 6}),
        json!({"score": 3, "reasons": ["boring"]}),
        json!({"score": 3, "comment": long}),
        json!({"score": 3, "oops": 1}),
    ] {
        let (s, v) = app.put(&path, Some(t.as_str()), body.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v} for {body}");
    }
}

#[tokio::test]
async fn only_compared_finished_results_are_rated() {
    let app = test_app!();
    let t = app.teacher("T-PR-4", "general").await;
    // No round: nothing is compared, so nothing is rateable.
    let session = create_session(&app, &t).await;
    let id = session["id"].as_i64().unwrap();
    let session = settled(&app, &t, id).await;
    let turn = last_turn(&session);
    assert_eq!(turn["rateable"], false, "{turn}");
    let turn_id = turn["id"].as_i64().unwrap();
    let (s, v) = app
        .put(
            &format!("/api/prep-sessions/{id}/turns/{turn_id}/rating"),
            Some(t.as_str()),
            json!({"score": 5}),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");

    // A compared session's chat turn is never rated.
    let t2 = app.teacher("T-PR-4B", "general").await;
    round(&app, &[("fake-a", 1)]).await;
    let session = create_session(&app, &t2).await;
    let id2 = session["id"].as_i64().unwrap();
    settled(&app, &t2, id2).await;
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{id2}/turns"),
            Some(t2.as_str()),
            json!({"kind": "chat", "request": "第一題在問什麼？"}),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let session = settled(&app, &t2, id2).await;
    let turn = last_turn(&session);
    assert_eq!(turn["kind"], "chat");
    assert_eq!(turn["rateable"], false, "{turn}");
    let turn_id = turn["id"].as_i64().unwrap();
    let (s, v) = app
        .put(
            &format!("/api/prep-sessions/{id2}/turns/{turn_id}/rating"),
            Some(t2.as_str()),
            json!({"score": 5}),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
}

#[tokio::test]
async fn another_teachers_turn_is_not_found() {
    let app = test_app!();
    let t = app.teacher("T-PR-5", "general").await;
    let (session, turn) = compared_turn(&app, &t).await;
    let id = session["id"].as_i64().unwrap();
    let turn_id = turn["id"].as_i64().unwrap();
    let other = app.teacher("T-PR-5B", "general").await;
    let (s, v) = app
        .put(
            &format!("/api/prep-sessions/{id}/turns/{turn_id}/rating"),
            Some(other.as_str()),
            json!({"score": 5}),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
    let (s, v) = app
        .put(
            &format!("/api/prep-sessions/{id}/turns/999999999/rating"),
            Some(t.as_str()),
            json!({"score": 5}),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");
}

#[tokio::test]
async fn the_rating_never_names_the_model() {
    let app = test_app!();
    let t = app.teacher("T-PR-6", "general").await;
    let (session, turn) = compared_turn(&app, &t).await;
    let id = session["id"].as_i64().unwrap();
    let turn_id = turn["id"].as_i64().unwrap();
    let (s, v) = app
        .put(
            &format!("/api/prep-sessions/{id}/turns/{turn_id}/rating"),
            Some(t.as_str()),
            json!({"score": 5, "reasons": ["format"], "comment": "好"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, session) = app
        .get(&format!("/api/prep-sessions/{id}"), Some(t.as_str()))
        .await;
    for text in [v.to_string(), session.to_string()] {
        assert!(!text.contains("fake-a"), "{text}");
        assert!(!text.contains("model"), "{text}");
    }
}
