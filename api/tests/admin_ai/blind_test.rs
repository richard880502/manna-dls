//! 模型盲測 (#615): the PI's admin endpoints. No network: the passing tests a round is built
//! from are inserted directly, and the failing one is made against a closed port.

use crate::common;
use common::TestApp;

use axum::http::StatusCode;
use manna_api::config::Config;
use serde_json::{json, Value};

/// A `blind_model_tests` row that passed, as the model switch's own test would have written it.
async fn passed(app: &TestApp, actor_id: i64, provider: &str, model: &str) -> i64 {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO blind_model_tests (actor_id, settings, ok, latency_ms)
         VALUES ($1, $2, true, 900)
         RETURNING id",
    )
    .bind(actor_id)
    .bind(json!({
        "provider": provider,
        "model": model,
        "effort": "medium",
        "timeout_secs": 60,
        "thinking": false,
    }))
    .fetch_one(&app.db)
    .await
    .expect("a passing model test");
    id
}

/// The body of `POST /api/admin/blind-test/rounds`.
fn round_body(models: &[(i64, i32)]) -> Value {
    json!({
        "models": models
            .iter()
            .map(|(test_id, weight)| json!({ "test_id": test_id, "weight": weight }))
            .collect::<Vec<_>>(),
    })
}

#[tokio::test]
async fn only_the_pi_reaches_the_blind_test() {
    let app = test_app!(|_c: &mut Config| {});
    let token = app.teacher("T-BLIND-403", "general").await;
    let (s, v) = app.get("/api/admin/blind-test", Some(&token)).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(1, 1), (2, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
}

#[tokio::test]
async fn a_round_starts_with_tested_models_and_shows_them() {
    let app = test_app!(|_c: &mut Config| {});
    let (token, pi_id) = app.account("PI-B", "general", "pi").await;
    let a = passed(&app, pi_id, "openai", "gpt-6.2-sol").await;
    let b = passed(&app, pi_id, "openai_compatible", "gemma-4-31B-it").await;

    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(a, 2), (b, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let round_id = v["round"]["id"].as_i64().expect("the round id");
    let models = v["round"]["models"].as_array().expect("the models");
    assert_eq!(models.len(), 2);
    assert_eq!(models[0]["provider"].as_str(), Some("openai"));
    assert_eq!(models[0]["model"].as_str(), Some("gpt-6.2-sol"));
    assert_eq!(models[0]["weight"].as_i64(), Some(2));
    assert_eq!(models[0]["sessions"].as_i64(), Some(0));
    assert_eq!(models[0]["teachers"].as_i64(), Some(0));
    assert_eq!(models[0]["test_latency_ms"].as_i64(), Some(900));
    assert!(models[0]["stopped_at"].is_null());
    assert_eq!(models[1]["model"].as_str(), Some("gemma-4-31B-it"));
    assert_eq!(models[1]["weight"].as_i64(), Some(1));

    let (s, v) = app.get("/api/admin/blind-test", Some(&token)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["round"]["id"].as_i64(), Some(round_id));
    assert_eq!(v["round"]["models"].as_array().map(Vec::len), Some(2));
    let suggested = v["suggested"].as_array().expect("the suggested models");
    assert_eq!(suggested.len(), 8);
    let sol = suggested
        .iter()
        .find(|m| m["model"] == "gpt-6.2-sol")
        .expect("gpt-6.2-sol");
    assert_eq!(sol["provider"].as_str(), Some("openai"));
    assert_eq!(sol["thinking"].as_bool(), Some(false));
    assert_eq!(sol["effort"].as_str(), Some("medium"));
    let k3 = suggested
        .iter()
        .find(|m| m["model"] == "Kimi-K3")
        .expect("Kimi-K3");
    assert_eq!(k3["provider"].as_str(), Some("openai_compatible"));
    assert_eq!(k3["thinking"].as_bool(), Some(true));
    assert_eq!(k3["effort"].as_str(), Some("default"));
    assert_eq!(v["weight_range"], json!({ "min": 1, "max": 100 }));
    assert_eq!(v["models_range"], json!({ "min": 2, "max": 12 }));

    let logs: Vec<(String, Value)> =
        sqlx::query_as("SELECT event, payload FROM usage_logs WHERE event = 'blind_round_started'")
            .fetch_all(&app.db)
            .await
            .expect("the usage logs");
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].1["round_id"].as_i64(), Some(round_id));
    assert_eq!(logs[0].1["models"].as_array().map(Vec::len), Some(2));
}

#[tokio::test]
async fn a_round_needs_two_fresh_passing_distinct_models() {
    let app = test_app!(|_c: &mut Config| {});
    let (token, pi_id) = app.account("PI-B", "general", "pi").await;
    let a = passed(&app, pi_id, "openai", "gpt-6.2-sol").await;
    let b = passed(&app, pi_id, "openai_compatible", "gemma-4-31B-it").await;

    // One model is not a comparison.
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(a, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    // A test that did not pass cannot join.
    let failed: i64 = sqlx::query_scalar(
        "INSERT INTO blind_model_tests (actor_id, settings, ok, message)
         VALUES ($1, $2, false, '連線逾時')
         RETURNING id",
    )
    .bind(pi_id)
    .bind(json!({
        "provider": "openai",
        "model": "gpt-5.6-sol",
        "effort": "medium",
        "timeout_secs": 60,
        "thinking": false,
    }))
    .fetch_one(&app.db)
    .await
    .expect("a failed model test");
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(failed, 1), (b, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    // A test older than 60 minutes has to be run again.
    let old: i64 = sqlx::query_scalar(
        "INSERT INTO blind_model_tests (actor_id, settings, ok, latency_ms, created_at)
         VALUES ($1, $2, true, 900, now() - interval '61 minutes')
         RETURNING id",
    )
    .bind(pi_id)
    .bind(json!({
        "provider": "openai",
        "model": "gpt-5.6-terra",
        "effort": "medium",
        "timeout_secs": 60,
        "thinking": false,
    }))
    .fetch_one(&app.db)
    .await
    .expect("a stale model test");
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(old, 1), (b, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    // The same model twice is one model.
    let twice = passed(&app, pi_id, "openai", "gpt-6.2-sol").await;
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(a, 1), (twice, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    // A weight outside 1–100.
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(a, 0), (b, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(a, 1), (b, 101)]),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    // A test that does not exist.
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(999_999, 1), (b, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
}

#[tokio::test]
async fn only_one_round_runs_at_a_time() {
    let app = test_app!(|_c: &mut Config| {});
    let (token, pi_id) = app.account("PI-B", "general", "pi").await;
    let a = passed(&app, pi_id, "openai", "gpt-6.2-sol").await;
    let b = passed(&app, pi_id, "openai_compatible", "gemma-4-31B-it").await;
    let body = round_body(&[(a, 1), (b, 1)]);
    let (s, v) = app
        .post("/api/admin/blind-test/rounds", Some(&token), body.clone())
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let (s, v) = app
        .post("/api/admin/blind-test/rounds", Some(&token), body)
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert!(v["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .contains("盲測"));
}

#[tokio::test]
async fn stopping_and_ending_are_final() {
    let app = test_app!(|_c: &mut Config| {});
    let (token, pi_id) = app.account("PI-B", "general", "pi").await;
    let a = passed(&app, pi_id, "openai", "gpt-6.2-sol").await;
    let b = passed(&app, pi_id, "openai_compatible", "gemma-4-31B-it").await;
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(a, 1), (b, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let round_id = v["round"]["id"].as_i64().expect("the round id");
    let first = v["round"]["models"][0]["id"].as_i64().expect("a model id");
    let second = v["round"]["models"][1]["id"].as_i64().expect("a model id");

    let stop = format!("/api/admin/blind-test/rounds/{round_id}/models/{first}/stop");
    let (s, v) = app.post(&stop, Some(&token), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["round"]["models"][0]["stopped_at"].as_str().is_some());

    let (s, v) = app.post(&stop, Some(&token), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");

    let end = format!("/api/admin/blind-test/rounds/{round_id}/end");
    let (s, v) = app.post(&end, Some(&token), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["round"]["ended_at"].as_str().is_some());

    let (s, v) = app.get("/api/admin/blind-test", Some(&token)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["round"].is_null());

    let (s, v) = app.post(&end, Some(&token), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");

    // Once the round has ended, a new one can start.
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(a, 1), (b, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let next = v["round"]["id"].as_i64().expect("the new round id");

    // A model of the ended round is not in the new one.
    let stray = format!("/api/admin/blind-test/rounds/{next}/models/{second}/stop");
    let (s, v) = app.post(&stray, Some(&token), json!({})).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{v}");

    let events: Vec<String> = sqlx::query_scalar(
        "SELECT event FROM usage_logs
         WHERE event IN ('blind_model_stopped', 'blind_round_ended')
         ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .expect("the usage logs");
    assert!(events.contains(&"blind_model_stopped".to_string()));
    assert!(events.contains(&"blind_round_ended".to_string()));
}

#[tokio::test]
async fn a_started_round_cannot_be_edited() {
    let app = test_app!(|_c: &mut Config| {});
    let (token, pi_id) = app.account("PI-B", "general", "pi").await;
    let a = passed(&app, pi_id, "openai", "gpt-6.2-sol").await;
    let b = passed(&app, pi_id, "openai_compatible", "gemma-4-31B-it").await;
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(a, 1), (b, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let round_id = v["round"]["id"].as_i64().expect("the round id");
    let model_id = v["round"]["models"][0]["id"].as_i64().expect("a model id");

    let err = sqlx::query("UPDATE blind_round_models SET weight = 5 WHERE id = $1")
        .bind(model_id)
        .execute(&app.db)
        .await
        .expect_err("the weight of a started round cannot change");
    assert!(matches!(err, sqlx::Error::Database(_)), "{err}");
    let err = sqlx::query("DELETE FROM blind_rounds WHERE id = $1")
        .bind(round_id)
        .execute(&app.db)
        .await
        .expect_err("a started round cannot be deleted");
    assert!(matches!(err, sqlx::Error::Database(_)), "{err}");
}

#[tokio::test]
async fn a_failing_test_call_is_recorded_and_not_usable() {
    let app = test_app!(|c: &mut Config| {
        c.openai_compat_base_url = Some("http://127.0.0.1:9/v1".to_string());
        c.openai_compat_api_key = Some("k".to_string());
        c.ai_rate_limit_retries = 0;
    });
    let (token, pi_id) = app.account("PI-B", "general", "pi").await;

    let (s, v) = app
        .post(
            "/api/admin/blind-test/tests",
            Some(&token),
            json!({ "provider": "openai_compatible", "model": "gemma-4-31B-it", "timeout_secs": 30 }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"].as_bool(), Some(false));
    assert!(!v["message"].as_str().unwrap_or_default().is_empty());
    let test_id = v["test_id"].as_i64().expect("the test id");
    let stored: bool = sqlx::query_scalar("SELECT ok FROM blind_model_tests WHERE id = $1")
        .bind(test_id)
        .fetch_one(&app.db)
        .await
        .expect("the failed test is recorded");
    assert!(!stored);

    let other = passed(&app, pi_id, "openai", "gpt-6.2-sol").await;
    let (s, v) = app
        .post(
            "/api/admin/blind-test/rounds",
            Some(&token),
            round_body(&[(test_id, 1), (other, 1)]),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let (s, v) = app
        .post(
            "/api/admin/blind-test/tests",
            Some(&token),
            json!({ "provider": "anthropic", "model": "gpt-6.2-sol", "timeout_secs": 30 }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
}
