//! The JSON shape of three responses that used to be patched after serialization: the keys, their
//! order and which are present. Clients and the web types depend on exactly these bytes.

#[macro_use]
mod common;

use axum::http::{Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use manna_api::config::Config;
use manna_api::embedding::EmbeddingConfig;
use serde_json::{json, Value};

use common::fixtures::png_signature as png;
use common::storage::TempDir;
use common::{multipart_body, Part, MULTIPART_BOUNDARY};

/// The raw body of a request, as the client receives it.
async fn raw(
    app: &common::TestApp,
    method: Method,
    path: &str,
    token: &str,
    content_type: &str,
    body: Vec<u8>,
) -> (StatusCode, String) {
    let auth = format!("Bearer {token}");
    let resp = app
        .send_raw(
            method,
            path,
            &[("authorization", &auth), ("content-type", content_type)],
            body,
        )
        .await;
    (resp.status, String::from_utf8(resp.body).unwrap())
}

fn keys(body: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(body).unwrap();
    value.as_object().unwrap().keys().cloned().collect()
}

#[tokio::test]
async fn an_upload_says_reused_last_and_only_when_it_was() {
    let dir = TempDir::new();
    let app = test_app!(dir.configure(None, None));
    let t = app.teacher("T-SHAPE", "general").await;
    let form = format!("multipart/form-data; boundary={MULTIPART_BOUNDARY}");
    let upload = || async {
        raw(
            &app,
            Method::POST,
            "/api/materials/upload",
            &t,
            &form,
            multipart_body(&[Part::File("file", "board.png", &png(2000))]),
        )
        .await
    };

    let (status, first) = upload().await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert!(!keys(&first).contains(&"reused".to_string()), "{first}");

    let (status, again) = upload().await;
    assert_eq!(status, StatusCode::OK, "{again}");
    let mut expected = keys(&first);
    expected.push("reused".into());
    assert_eq!(keys(&again), expected, "{again}");
    assert!(again.ends_with(r#","reused":true}"#), "{again}");
    // Everything before `reused` is the stored material's own detail, byte for byte.
    let detail = |body: &str| -> Value { serde_json::from_str(body).unwrap() };
    let (mut first, mut again) = (detail(&first), detail(&again));
    again.as_object_mut().unwrap().remove("reused");
    first.as_object_mut().unwrap().remove("reused");
    assert_eq!(first, again);
}

#[tokio::test]
async fn a_rebuild_reports_the_status_then_started() {
    let app = test_app!(|c: &mut Config| c.embedding = EmbeddingConfig::fake());
    let pi = app.pi_token().await;
    let (status, started) = raw(
        &app,
        Method::POST,
        "/api/admin/knowledge/embeddings/rebuild",
        &pi,
        "application/json",
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{started}");
    assert_eq!(
        keys(&started),
        [
            "enabled",
            "provider",
            "model",
            "dims",
            "active_items",
            "embedded",
            "other_model",
            "running",
            "job",
            "materials",
            "started",
        ]
    );
    let value: Value = serde_json::from_str(&started).unwrap();
    // Reported as running until the background run writes its own row.
    assert_eq!(value["running"], true);
    assert_eq!(value["started"], true);
}

#[tokio::test]
async fn saving_the_model_adds_the_test_latency_to_the_status() {
    async fn chat() -> axum::response::Response {
        Json(json!({"model": "reported",
            "choices": [{"message": {"content": "{\"ok\":true}"}, "finish_reason": "stop"}]}))
        .into_response()
    }
    let router = Router::new().route("/v1/chat/completions", post(chat));
    let (url, _server) = common::stub::serve(router).await;
    let url = format!("{url}/v1");
    let app = test_app!(move |c: &mut Config| {
        c.openai_compat_base_url = Some(url);
        c.openai_compat_api_key = Some("stub-key".into());
    });
    let pi = app.pi_token().await;

    let (_, before) = raw(
        &app,
        Method::GET,
        "/api/admin/ai-model",
        &pi,
        "application/json",
        Vec::new(),
    )
    .await;
    let body = json!({"provider": "openai_compatible", "model": "gemma-4-31B-it",
        "effort": "high", "timeout_secs": 240});
    let (status, saved) = raw(
        &app,
        Method::PUT,
        "/api/admin/ai-model",
        &pi,
        "application/json",
        body.to_string().into_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let mut expected = keys(&before);
    expected.push("test_latency_ms".into());
    assert_eq!(keys(&saved), expected, "{saved}");
    let value: Value = serde_json::from_str(&saved).unwrap();
    assert!(value["test_latency_ms"].is_u64(), "{saved}");
}
