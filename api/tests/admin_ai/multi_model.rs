//! One model's quota cools down that model alone (#614): an OpenAI-compatible model that ran
//! out does not stop another model on the same gateway, the admin's traffic card names what is
//! cooling down, and the public config no longer tells teachers which model answers. No network.

use crate::common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use manna_api::ai::{AiSettings, ProviderError};
use manna_api::config::{AiProviderKind, Config};
use serde_json::{json, Value};

/// A stand-in for the NCHC gateway. `nchc-a` answers with a quota error (429); `nchc-402`
/// answers with 402 Payment Required (the NCHC gateway's "budget used up", #625); every other
/// model gets a plain answer. The request count tells us whether a call reached the gateway.
#[derive(Clone, Default)]
struct Stub {
    /// How many requests this stub has answered.
    calls: Arc<AtomicUsize>,
}

impl Stub {
    fn count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

async fn chat_completions(
    State(stub): State<Stub>,
    Json(v): Json<Value>,
) -> axum::response::Response {
    stub.calls.fetch_add(1, Ordering::SeqCst);
    let model = v["model"].as_str().unwrap_or_default().to_string();
    if model == "nchc-a" {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(
                json!({"error": {"message": "You exceeded your current quota",
                                  "type": "insufficient_quota",
                                  "code": "insufficient_quota"}}),
            ),
        )
            .into_response();
    }
    if model == "nchc-402" {
        return (
            StatusCode::PAYMENT_REQUIRED,
            Json(json!({"error": {"message": "Budget has been exceeded"}})),
        )
            .into_response();
    }
    Json(json!({"model": model,
                "choices": [{"message": {"role": "assistant", "content": "{\"ok\":true}"},
                             "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 1, "completion_tokens": 1}}))
    .into_response()
}

async fn start_stub() -> (Stub, String) {
    let stub = Stub::default();
    let router = Router::new()
        .route("/v1/chat/completions", post(chat_completions))
        .with_state(stub.clone());
    let (url, _server) = common::stub::serve(router).await;
    (stub, format!("{url}/v1"))
}

fn nchc(url: &str) -> impl FnOnce(&mut Config) + '_ {
    move |c: &mut Config| {
        c.openai_compat_base_url = Some(url.to_string());
        c.openai_compat_api_key = Some("k".into());
        c.ai_rate_limit_retries = 0;
        c.ai_quota_cooldown_secs = 600;
    }
}

fn settings(model: &str) -> AiSettings {
    AiSettings {
        kind: AiProviderKind::OpenAiCompatible,
        model: model.into(),
        effort: "medium".into(),
        timeout_secs: 30,
        thinking: false,
        compared: false,
    }
}

#[tokio::test]
async fn one_nchc_models_quota_stops_only_that_model() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));

    let a = settings("nchc-a");
    let b = settings("nchc-b");
    let req = manna_api::ai::LlmRequest::new("s", "u", "t", json!({"type": "object"}), json!({}));

    // nchc-a's quota is gone: the call fails and that model's guard starts cooling down.
    let r = app.state.ai.snapshot(&a).complete(&req).await;
    assert!(matches!(r, Err(ProviderError::QuotaExceeded { .. })));
    let after_first = stub.count();

    // A second call to nchc-a is refused by the cooldown and never reaches the gateway.
    let r2 = app.state.ai.snapshot(&a).complete(&req).await;
    assert!(r2.is_err());
    assert_eq!(
        stub.count(),
        after_first,
        "the cooldown must not reach the stub"
    );

    // Another model on the same gateway is untouched.
    let r3 = app.state.ai.snapshot(&b).complete(&req).await;
    assert!(r3.is_ok(), "{r3:?}");

    // Only nchc-a is cooling down.
    let blocked = app.state.ai.quota_blocked();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].0, "openai_compatible:nchc-a");

    // The admin's traffic card names the cooling-down quota.
    let token = app.pi_token().await;
    let (s, v) = app.get("/api/admin/ai-traffic", Some(&token)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v["now"]["quota_blocked"][0]["key"],
        "openai_compatible:nchc-a"
    );
    assert!(v["now"]["quota_blocked_secs"].is_number());

    // The quota event is logged once, naming the guard that ran out.
    let mut rows: Vec<(String, Value)> = Vec::new();
    for _ in 0..200 {
        rows = sqlx::query_as(
            "SELECT event, payload FROM usage_logs WHERE event = 'ai_quota_exhausted'",
        )
        .fetch_all(&app.db)
        .await
        .unwrap();
        if !rows.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(rows.len(), 1, "the quota event is logged once");
    assert_eq!(rows[0].0, "ai_quota_exhausted");
    assert_eq!(rows[0].1, json!({"guard": "openai_compatible:nchc-a"}));
}

#[tokio::test]
async fn the_public_config_names_no_model() {
    let app = test_app!(|c: &mut Config| {
        let _ = c;
    });
    let (s, v) = app.get("/api/config", None).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v.get("ai_enabled").is_some(), "{v}");
    assert!(v.get("ai_provider").is_none(), "{v}");
    assert!(v.get("ai_model").is_none(), "{v}");
}

#[tokio::test]
async fn a_402_from_nchc_is_a_quota_and_cools_down_only_that_model() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));

    let a = settings("nchc-402");
    let b = settings("nchc-b");
    let req = manna_api::ai::LlmRequest::new("s", "u", "t", json!({"type": "object"}), json!({}));

    // The gateway's 402 is the NCHC quota running out: the call fails as a quota error.
    let r = app.state.ai.snapshot(&a).complete(&req).await;
    assert!(matches!(r, Err(ProviderError::QuotaExceeded { .. })));
    let after_first = stub.count();

    // A second call to nchc-402 is refused by the cooldown and never reaches the gateway.
    let r2 = app.state.ai.snapshot(&a).complete(&req).await;
    assert!(r2.is_err());
    assert_eq!(
        stub.count(),
        after_first,
        "the cooldown must not reach the stub"
    );

    // Another model on the same gateway is untouched.
    let r3 = app.state.ai.snapshot(&b).complete(&req).await;
    assert!(r3.is_ok(), "{r3:?}");

    // Only nchc-402 is cooling down.
    let blocked = app.state.ai.quota_blocked();
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0].0, "openai_compatible:nchc-402");
}

#[tokio::test]
async fn the_admin_test_names_the_nchc_quota_on_a_402() {
    let (_stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let pi = app.pi_token().await;
    let (s, v) = app
        .put(
            "/api/admin/ai-model",
            Some(&pi),
            json!({"provider": "openai_compatible", "model": "nchc-402", "effort": "medium", "timeout_secs": 120}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let msg = common::err_message(&v);
    assert!(msg.contains("國網中心回報這把金鑰的額度用完了"), "{msg}");
    assert!(!msg.contains("OpenAI 帳戶"), "{msg}");
}
