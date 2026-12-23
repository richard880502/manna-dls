//! A background job keeps the text model it started with, even when the PI switches the model
//! while it runs (docs/API.md「文字模型設定」); a job started after the switch uses the new one.

use crate::common;

use axum::http::StatusCode;
use common::fixtures::passage;
use manna_api::ai::{AiSettings, AiSource};
use manna_api::config::AiProviderKind;
use serde_json::json;
use sqlx::PgPool;

/// `(module, provider, model)` of every `ai_interactions` row, oldest first.
async fn interactions(db: &PgPool) -> Vec<(String, String, String)> {
    sqlx::query_as("SELECT module, provider, model FROM ai_interactions ORDER BY id")
        .fetch_all(db)
        .await
        .unwrap()
}

/// Starts a many-call worksheet run (three levels, the judge, the check; each call takes
/// 400 ms with `FAKE_PACED`), runs `switch` right after it started, and waits until it is over.
async fn run_session(app: &common::TestApp, t: &str, switch: impl FnOnce()) {
    let (s, session) = app
        .post(
            "/api/prep-sessions",
            Some(t),
            json!({ "kind": "comprehension", "request": "閱讀理解題",
                    "material": { "title": "The Umbrella Stand", "text": passage("FAKE_PACED") },
                    "options": { "bloom": ["remember", "understand", "analyze"] } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{session}");
    switch();
    let id = session["id"].as_i64().unwrap();
    app.poll_until(
        &format!("/api/prep-sessions/{id}"),
        t,
        |v| {
            let last = v["turns"].as_array().unwrap().last().unwrap();
            let progress = &last["progress"];
            !progress.is_null() && progress["status"] != "running" && last["status"] != "running"
        },
        "pinned model prep run",
    )
    .await;
}

#[tokio::test]
async fn a_background_run_keeps_its_model_and_the_next_run_uses_the_new_one() {
    let app = test_app!();
    let t = app.teacher("T-PIN", "general").await;
    let second = AiSettings {
        kind: AiProviderKind::Fake,
        model: "second-model".into(),
        effort: "medium".into(),
        timeout_secs: 60,
        thinking: false,
        compared: false,
    };
    // The PI switches while the first run is still making its calls.
    let state = app.state.clone();
    let target = second.clone();
    run_session(&app, &t, move || {
        state.ai.set_active(target, AiSource::Admin);
    })
    .await;
    let first = interactions(&app.db).await;
    assert!(first.len() >= 4, "a run with several calls: {first:?}");
    for row in &first {
        assert_eq!(row.2, "fake-model", "every call of the run: {first:?}");
    }
    // A run started after the switch uses the new model throughout.
    let before = first.len();
    run_session(&app, &t, || {}).await;
    let all = interactions(&app.db).await;
    assert!(all.len() > before);
    for row in &all[before..] {
        assert_eq!(row.2, "second-model", "{all:?}");
    }
}
