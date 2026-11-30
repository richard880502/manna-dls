//! Every model call is recorded the same way (#151): the older features that run on
//! `ai::pipeline::run` (CoRe 協助, 計畫建議, 教材重點) keep a runaway to `max_tokens` and regenerate
//! once, and a call keeps the guard's transport retries whether it succeeded or failed (the
//! habit extraction included). The OpenAI calls go to a local stand-in; no network.

#[macro_use]
mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use manna_api::ai::interactions::{insert_interaction, InteractionMeta, Links};
use manna_api::ai::pipeline::{self, parse_and_check, Outcome};
use manna_api::ai::{AiSettings, AiSource, LlmRequest};
use manna_api::config::{AiProviderKind, Config};
use serde_json::{json, Value};

/// A stand-in for OpenAI's chat completions: `gpt-busy-once` answers 429 (a rate limit, with
/// `retry-after-ms`) once and then `{"ok":true}`; `gpt-always-busy` answers 429 every time.
#[derive(Clone, Default)]
struct Stub {
    busy_once: Arc<AtomicBool>,
}

fn rate_limited() -> axum::response::Response {
    let body = json!({"error": {"message": "Rate limit reached on tokens per min (TPM).",
        "type": "tokens", "param": null, "code": "rate_limit_exceeded"}});
    let mut r = (StatusCode::TOO_MANY_REQUESTS, Json(body)).into_response();
    r.headers_mut()
        .insert("retry-after-ms", "5".parse().unwrap());
    r
}

async fn chat_completions(
    State(stub): State<Stub>,
    Json(v): Json<Value>,
) -> axum::response::Response {
    let model = v["model"].as_str().unwrap_or_default().to_string();
    let busy = model == "gpt-always-busy"
        || (model == "gpt-busy-once" && !stub.busy_once.swap(true, Ordering::SeqCst));
    if busy {
        return rate_limited();
    }
    Json(json!({"model": format!("{model}-2026-11-01"),
        "choices": [{"message": {"content": "{\"ok\":true}"}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 30, "completion_tokens": 5}}))
    .into_response()
}

async fn start_stub() -> String {
    let router = Router::new()
        .route("/v1/chat/completions", post(chat_completions))
        .with_state(Stub::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    url
}

/// OpenAI pointed at the stand-in, with one repeat after a rate limit.
fn openai(url: &str) -> impl FnOnce(&mut Config) + '_ {
    move |c: &mut Config| {
        c.openai_api_key = Some("stub-key".into());
        c.openai_base_url = url.to_string();
        c.ai_rate_limit_retries = 1;
    }
}

fn use_model(app: &common::TestApp, model: &str) {
    app.state.ai.set_active(
        AiSettings {
            kind: AiProviderKind::OpenAi,
            model: model.into(),
            effort: "medium".into(),
            timeout_secs: 60,
        },
        AiSource::Admin,
    );
}

async fn teacher_id(app: &common::TestApp, research_id: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM teachers WHERE research_id = $1")
        .bind(research_id)
        .fetch_one(&app.db)
        .await
        .unwrap()
}

/// `(id, attempt, retry_of, status, output, check_results, usage)` of a call.
type Row = (
    i64,
    i32,
    Option<i64>,
    String,
    Option<Value>,
    Option<Value>,
    Option<Value>,
);

async fn rows(app: &common::TestApp, filter: &str, bind: i64) -> Vec<Row> {
    sqlx::query_as(&format!(
        "SELECT id, attempt, retry_of, status, output, check_results, usage
           FROM ai_interactions WHERE {filter} = $1 ORDER BY id"
    ))
    .bind(bind)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_core_assist_call_that_ran_away_is_kept_and_regenerated_once() {
    let app = test_app!();
    let t = app.teacher("T-LOG-1", "general").await;
    let unit = app.create_unit(&t, "Unit runaway").await;
    let (s, core) = app
        .put(
            &format!("/api/units/{unit}/core/draft"),
            Some(&t),
            json!({ "focuses": [{ "position": 1, "big_idea": "倒裝句", "responses": {
                "Q1": { "answer": "學生能用倒裝句描述兩個優點 FAKE_RUNAWAY",
                        "status": "filled", "content_source": "self" } } }] }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{core}");
    let focus = core["focuses"][0]["id"].as_i64().unwrap();

    let (s, r) = app
        .post(
            "/api/core/assist",
            Some(&t),
            json!({ "unit_id": unit, "focus_id": focus, "question_id": "Q1", "level": 1 }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "shown", "the regeneration answered: {r}");

    let calls = rows(&app, "unit_id", unit).await;
    assert_eq!(calls.len(), 2, "the runaway and its regeneration");
    let (first, attempt, retry_of, status, output, checks, _) = &calls[0];
    assert_eq!((*attempt, *retry_of, status.as_str()), (1, None, "blocked"));
    let output = output.as_ref().expect("what the runaway wrote is kept");
    assert_eq!(output["truncated_at_max_tokens"], true);
    assert!(output["runaway_excerpt"].is_string(), "{output}");
    let checks = checks.as_ref().unwrap();
    assert_eq!(checks["passed"], false);
    assert!(checks.to_string().contains("max_tokens"), "{checks}");
    let (second, attempt, retry_of, status, _, _, _) = &calls[1];
    assert_eq!(
        (*attempt, *retry_of, status.as_str()),
        (2, Some(*first), "shown")
    );
    assert_eq!(r["interaction_id"], *second);
}

#[tokio::test]
async fn the_older_features_runner_keeps_the_retries_of_a_call_that_succeeded() {
    let url = start_stub().await;
    let app = test_app!(openai(&url));
    app.teacher("T-LOG-2", "general").await;
    let teacher = teacher_id(&app, "T-LOG-2").await;
    use_model(&app, "gpt-busy-once");
    let ai = app.state.ai.active();
    let meta = InteractionMeta {
        teacher_id: teacher,
        module: "plan_suggest",
        unit_id: None,
        lesson_id: None,
        scaffold_id: None,
        prompt_version_id: None,
        links: Links::default(),
    };
    let snapshot = json!({ "test": "a rate limit, then the answer" });
    let first = insert_interaction(
        &app.db,
        &meta,
        ai.provider_name(),
        &ai.model,
        &snapshot,
        1,
        None,
    )
    .await
    .unwrap();
    let req = LlmRequest {
        system: "Answer in JSON.".into(),
        user: "Say ok.".into(),
        schema_name: "ok",
        schema: json!({ "type": "object", "properties": { "ok": { "type": "boolean" } },
                        "required": ["ok"], "additionalProperties": false }),
        fake_context: json!({}),
        attempt: 1,
        max_tokens: Some(50),
        temperature: None,
        images: Vec::new(),
    };
    let outcome = pipeline::run(&app.state, &ai, &meta, first, &snapshot, req, |raw| {
        parse_and_check::<Value>(raw, |_| (Vec::new(), Vec::new()))
    })
    .await
    .unwrap();
    assert!(matches!(outcome, Outcome::Shown { interaction_id, .. } if interaction_id == first));

    let calls = rows(&app, "teacher_id", teacher).await;
    assert_eq!(calls.len(), 1, "a repeat is the same row");
    let (_, _, _, status, _, _, usage) = &calls[0];
    assert_eq!(status, "shown");
    let usage = usage.as_ref().expect("the tokens and the repeat are kept");
    assert_eq!(usage["transport_retries"], 1, "{usage}");
    assert_eq!(usage["prompt_tokens"], 30, "{usage}");
}

#[tokio::test]
async fn a_habit_extraction_that_stayed_busy_keeps_its_retries() {
    let url = start_stub().await;
    let app = test_app!(openai(&url));
    let t = app.teacher("T-LOG-3", "general").await;
    let teacher = teacher_id(&app, "T-LOG-3").await;
    use_model(&app, "gpt-always-busy");

    let (s, v) = app
        .post(
            "/api/me/memories/preview",
            Some(&t),
            json!({ "text": "之後選擇題都給四個選項" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");

    let calls = rows(&app, "teacher_id", teacher).await;
    assert_eq!(calls.len(), 1, "{calls:?}");
    let (_, _, _, status, _, _, usage) = &calls[0];
    assert_eq!(status, "error");
    let usage = usage
        .as_ref()
        .expect("a failed call keeps the guard's repeat");
    assert_eq!(usage["transport_retries"], 1, "{usage}");
}
