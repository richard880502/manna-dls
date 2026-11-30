use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use manna_api::config::{AiProviderKind, Config};
use manna_api::embedding::EmbeddingProviderKind;
use manna_api::memory::{self, graph::MemoryConfig};
use serde_json::{json, Value};

use super::TestApp;

pub const SERVICE: &str = "service-secret";
pub const PROXY: &str = "http://manna-api:8081/api/internal/memory/v1";
pub const GRAPHITI_VERSION: &str = "0.99.0";

pub fn memory_config(url: &str) -> MemoryConfig {
    MemoryConfig {
        url: Some(url.into()),
        token: Some(SERVICE.into()),
        proxy_url: Some(PROXY.into()),
        health_ttl: Duration::ZERO,
        warning: None,
    }
}

/// For tests where the sidecar never forwards model requests, use an unused loopback endpoint.
pub fn configure_index(config: &mut Config, url: &str) {
    config.memory = memory_config(url);
    config.ai_provider = AiProviderKind::OpenAiCompatible;
    config.openai_compat_base_url = Some("http://127.0.0.1:9/v1".into());
    config.embedding.provider = EmbeddingProviderKind::OpenAiCompatible;
    config.embedding.base_url = Some("http://127.0.0.1:9/v1".into());
}

pub async fn switch(app: &TestApp, on: bool) {
    let pi = app.pi_token().await;
    let (status, body) = app
        .put(
            "/api/admin/memory-settings",
            Some(&pi),
            json!({"enabled": on}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

pub struct SidecarStub {
    pub api_version: AtomicU32,
    pub policy: Mutex<String>,
    pub graphiti: Mutex<String>,
    pub health_calls: AtomicUsize,
    pub index_bodies: Mutex<Vec<Value>>,
    pub index_failures: AtomicUsize,
    pub index_gate: AtomicBool,
    pub conflict_deltas: AtomicBool,
    pub entered: tokio::sync::Notify,
    pub release: tokio::sync::Notify,
    pub search_bodies: Mutex<Vec<Value>>,
    /// `None`: rank the sent ids in reverse, group ok.
    pub search_reply: Mutex<Option<Value>>,
    pub groups: Mutex<Vec<String>>,
    pub deleted: Mutex<Vec<String>>,
}

impl SidecarStub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            api_version: AtomicU32::new(memory::SIDECAR_API_VERSION),
            policy: Mutex::new(memory::POLICY_VERSION.into()),
            graphiti: Mutex::new(GRAPHITI_VERSION.into()),
            health_calls: AtomicUsize::new(0),
            index_bodies: Mutex::new(vec![]),
            index_failures: AtomicUsize::new(0),
            index_gate: AtomicBool::new(false),
            conflict_deltas: AtomicBool::new(false),
            entered: tokio::sync::Notify::new(),
            release: tokio::sync::Notify::new(),
            search_bodies: Mutex::new(vec![]),
            search_reply: Mutex::new(None),
            groups: Mutex::new(vec![]),
            deleted: Mutex::new(vec![]),
        })
    }
    fn contract(&self) -> Value {
        json!({"ok":true,"api_version":self.api_version.load(Ordering::SeqCst),
            "graphiti_version":self.graphiti.lock().unwrap().clone(),
            "policy_version":self.policy.lock().unwrap().clone()})
    }
}

pub async fn serve_sidecar(stub: Arc<SidecarStub>) -> (String, tokio::task::JoinHandle<()>) {
    let router = Router::new()
        .route(
            "/health",
            get(|State(s): State<Arc<SidecarStub>>| async move {
                s.health_calls.fetch_add(1, Ordering::SeqCst);
                Json(s.contract())
            }),
        )
        .route(
            "/index",
            post(
                |State(s): State<Arc<SidecarStub>>, Json(v): Json<Value>| async move {
                    let delta = v["mode"] == "delta";
                    s.index_bodies.lock().unwrap().push(v);
                    if delta && s.conflict_deltas.load(Ordering::SeqCst) {
                        return (
                            StatusCode::CONFLICT,
                            Json(json!({"detail":"group missing"})),
                        );
                    }
                    if s.index_gate.load(Ordering::SeqCst) {
                        s.entered.notify_one();
                        s.release.notified().await;
                    }
                    if s.index_failures.load(Ordering::SeqCst) > 0 {
                        s.index_failures.fetch_sub(1, Ordering::SeqCst);
                        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"ok":false})));
                    }
                    (StatusCode::OK, Json(s.contract()))
                },
            ),
        )
        .route(
            "/search",
            post(
                |State(s): State<Arc<SidecarStub>>, Json(v): Json<Value>| async move {
                    s.search_bodies.lock().unwrap().push(v.clone());
                    let reply = s.search_reply.lock().unwrap().clone();
                    Json(reply.unwrap_or_else(|| {
                        let mut ids = v["memory_ids"].as_array().cloned().unwrap_or_default();
                        ids.reverse();
                        json!({"memory_ids": ids, "group": "ok"})
                    }))
                },
            ),
        )
        .route(
            "/groups",
            get(|State(s): State<Arc<SidecarStub>>| async move {
                Json(json!({"groups": s.groups.lock().unwrap().clone()}))
            }),
        )
        .route(
            "/groups/{id}",
            delete(
                |State(s): State<Arc<SidecarStub>>, Path(id): Path<String>| async move {
                    s.deleted.lock().unwrap().push(id);
                    Json(json!({"ok":true}))
                },
            ),
        )
        .with_state(stub);
    super::stub::serve(router).await
}
