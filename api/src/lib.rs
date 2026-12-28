//! Manna DLS backend (Phase 1: AI-assisted lesson preparation).
//!
//! `main.rs` is a thin wrapper: load [`config::Config`], connect + migrate the database, then
//! serve [`build_app`].

pub(crate) mod accounts;
pub mod ai;
pub(crate) mod announcements;
pub mod application;
pub(crate) mod audit;
pub mod auth;
pub(crate) mod avatars;
pub(crate) mod blind;
pub(crate) mod cefr;
pub(crate) mod checks;
pub(crate) mod class_start;
pub(crate) mod class_store;
pub mod community;
pub mod config;
pub mod curriculum;
pub mod db;
pub mod embedding;
pub mod error;
pub(crate) mod generation;
pub(crate) mod global_search;
pub mod google_login;
pub(crate) mod home;
pub mod identity;
pub(crate) mod jobs;
pub mod kb_embeddings;
pub(crate) mod kb_import;
pub(crate) mod lesson_store;
pub(crate) mod lesson_text;
pub mod material_embeddings;
pub mod materials;
pub mod memory;
pub mod notifications;
pub(crate) mod objectives;
pub mod preferences;
pub(crate) mod prep;
pub(crate) mod progress;
pub mod prompt_registry;
pub(crate) mod prompt_try;
pub(crate) mod prompts;
pub mod queue;
pub(crate) mod record;
pub(crate) mod request_images;
pub mod research;
pub(crate) mod research_consent;
pub mod retrieval;
pub(crate) mod routes;
pub(crate) mod search;
pub(crate) mod serde_support;
pub(crate) mod settings;
pub(crate) mod setup;
pub(crate) mod sop;
pub mod storage;
mod submissions;
pub(crate) mod syllables;
pub(crate) mod teacher_names;
pub(crate) mod teacher_tags;
pub(crate) mod teaching_context;
pub(crate) mod text;
pub mod unit_core;
pub(crate) mod unit_store;
pub(crate) mod validation;
pub mod vocabulary;
mod wiring;
mod word_family;
mod wordnet;
pub mod worksheet;

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::Request;
use axum::handler::HandlerWithoutStateExt;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use sqlx::PgPool;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;

use crate::ai::AiClient;
use crate::config::Config;
use crate::embedding::Embedder;
use crate::error::AppResult;
use crate::kb_embeddings::EmbedJobs;
use crate::materials::access::LinkSigner;
use crate::storage::Storage;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub research_db: Option<PgPool>,
    pub config: Arc<Config>,
    pub ai: Arc<AiClient>,
    /// Embedding model for hybrid retrieval; disabled unless `EMBEDDING_PROVIDER` is set.
    pub embedder: Arc<Embedder>,
    pub embed_jobs: Arc<EmbedJobs>,
    /// Where original material files live; `None` when uploads are off (`STORAGE_BACKEND=none`
    /// or a broken storage configuration).
    pub storage: Option<Arc<dyn Storage>>,
    /// Signs the short-lived file links for `<img>`, `<audio>` and `<video>`.
    pub links: Arc<LinkSigner>,
    /// Bounds how many uploads are held in memory at once.
    pub upload_slots: Arc<tokio::sync::Semaphore>,
    /// OCR of scanned files: the provider and the server-wide page and file slots.
    pub ocr: Arc<materials::ocr::Ocr>,
    /// Bounds how many preview images (知識庫) are rendered at once.
    pub thumb_slots: Arc<tokio::sync::Semaphore>,
    /// Bounds how many pages of uploaded PDFs (看原檔) are rendered at once; apart from the
    /// previews, so paging through a long PDF never holds them up.
    pub page_slots: Arc<tokio::sync::Semaphore>,
    /// Pictures on worksheets: the provider and the server-wide request slots.
    pub images: Arc<worksheet::images::Images>,
    /// Progress of the runs a page waits for in one request (drafting objectives).
    pub progress: Arc<progress::Registry>,
    /// The memory index client: cached sidecar health, orphan sweep clock.
    pub memory: Arc<memory::graph::Runtime>,
    /// The AI job queue's process-local half (docs/AI_REQUEST_CONTROL.md).
    pub queue: Arc<queue::dispatcher::Queue>,
    /// The vocabulary list most reads use, kept until the next import.
    pub lexicon: Arc<vocabulary::LexiconCache>,
}

/// The same feature scripts as the application uses with the fake provider.
pub fn fake_script() -> ai::fake::Script {
    wiring::fakes::SCRIPT
}

impl AppState {
    pub fn new(db: PgPool, config: Config) -> Self {
        let ai = Arc::new(AiClient::from_config(&config).with_fakes(wiring::fakes::SCRIPT));
        ai.attach_db(db.clone());
        let embedder = Arc::new(Embedder::new(config.embedding.clone()));
        let storage = config.storage.build();
        let ocr = Arc::new(materials::ocr::Ocr::new(config.ocr.clone()));
        let images = Arc::new(worksheet::images::Images::new(config.images.clone()));
        Self {
            db,
            research_db: None,
            config: Arc::new(config),
            ai,
            embedder,
            embed_jobs: Arc::default(),
            storage,
            links: Arc::new(LinkSigner::new()),
            upload_slots: Arc::new(tokio::sync::Semaphore::new(
                materials::MAX_CONCURRENT_UPLOADS,
            )),
            ocr,
            thumb_slots: Arc::new(tokio::sync::Semaphore::new(
                materials::thumbnail::MAX_CONCURRENT_RENDERS,
            )),
            page_slots: Arc::new(tokio::sync::Semaphore::new(
                materials::pages::MAX_CONCURRENT_RENDERS,
            )),
            images,
            progress: Arc::default(),
            memory: Arc::default(),
            queue: Arc::new(queue::dispatcher::Queue::new(
                &wiring::job_handlers::HANDLERS,
            )),
            lexicon: Arc::default(),
        }
    }

    /// The object storage, or the teacher-facing "not configured" error.
    pub fn storage(&self) -> AppResult<Arc<dyn Storage>> {
        self.storage.clone().ok_or_else(storage::missing)
    }
}

/// The internal listener (`INTERNAL_PORT`): only the memory index's model forwarder. The
/// reverse proxy routes the public port only; this one is reachable just from the private
/// `manna-memory` network, and every call still needs the service secret and a job token.
pub fn build_internal_app(state: AppState) -> Router {
    Router::new()
        .nest(
            memory::graph::INTERNAL_PREFIX,
            memory::graph::internal_router().with_state(state),
        )
        .layer(TraceLayer::new_for_http())
}

/// `/api/*` routes plus the frontend: files from `STATIC_DIR` (e.g. `/assets/*`), and
/// `index.html` for other non-API paths (SPA routing). A missing static directory only yields
/// 404s.
pub fn build_app(state: AppState) -> Router {
    let static_dir = state.config.static_dir.clone();
    let dashboard = static_dir.join("dashboard.html");
    let index = static_dir.join("index.html");
    let spa_fallback = move |uri: Uri| spa_index(index.clone(), uri);
    let files = ServeDir::new(&static_dir).fallback(spa_fallback.into_service());
    let (worker, shell) = (static_dir.join("sw.js"), static_dir.join("index.html"));
    Router::new()
        .nest(
            "/api",
            routes::api_router()
                .route_layer(axum::middleware::from_fn_with_state(
                    state.clone(),
                    submissions::answer_once,
                ))
                .with_state(state),
        )
        .route(
            "/sw.js",
            get(move || service_worker(worker.clone(), shell.clone())),
        )
        .route(
            "/dashboard",
            get({
                let dashboard = dashboard.clone();
                move || research::dashboard_shell(dashboard.clone())
            }),
        )
        .route(
            "/dashboard/",
            get(move || research::dashboard_shell(dashboard.clone())),
        )
        .route("/dashboard.html", get(|| async { StatusCode::NOT_FOUND }))
        .fallback_service(files)
        .layer(axum::middleware::from_fn(revalidate_app_files))
        .layer(TraceLayer::new_for_http().make_span_with(request_span))
}

/// tower-http's default request span, except that Google sign-in URLs are logged without their
/// query: the callback's carries Google's one-time code.
fn request_span(request: &Request) -> tracing::Span {
    let uri = request.uri();
    let shown = if uri.path().starts_with("/api/auth/google/") {
        uri.path().to_string()
    } else {
        uri.to_string()
    };
    tracing::debug_span!(
        "request",
        method = %request.method(),
        uri = %shown,
        version = ?request.version(),
    )
}

/// The files with a fixed name that update the installed app (docs/API.md「安裝成 app 與離線」).
const APP_FILES: [&str; 4] = ["/", "/index.html", "/sw.js", "/manifest.webmanifest"];

/// `Cache-Control: no-cache` on [`APP_FILES`], so no browser or proxy keeps an old copy past a
/// deploy without asking. `/assets/*` names carry a content hash and are left alone.
async fn revalidate_app_files(request: Request, next: Next) -> Response {
    let app_file = APP_FILES.contains(&request.uri().path());
    let mut response = next.run(request).await;
    if app_file {
        response
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    response
}

/// Removes the service worker browsers still have, in a build that ships none.
const RETIRE_WORKER: &str = include_str!("retire_sw.js");

/// `/sw.js`: the frontend build's service worker, or [`RETIRE_WORKER`] when the build has none. A
/// frontend that is missing altogether is a broken deploy, not that decision: 404, so installed
/// apps keep what they saved.
async fn service_worker(built: PathBuf, index: PathBuf) -> Response {
    let script = match tokio::fs::read(&built).await {
        Ok(script) => script,
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                && tokio::fs::try_exists(&index).await.unwrap_or(false) =>
        {
            RETIRE_WORKER.as_bytes().to_vec()
        }
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(CONTENT_TYPE, "text/javascript; charset=utf-8")], script).into_response()
}

/// True for paths that name a file (anything under `/assets/`, or a last segment with an
/// extension): a missing file must be a 404, not the SPA shell.
pub fn looks_like_file(path: &str) -> bool {
    path.starts_with("/assets/")
        || path
            .rsplit('/')
            .next()
            .is_some_and(|last| last.contains('.'))
}

async fn spa_index(index: PathBuf, uri: Uri) -> Response {
    if looks_like_file(uri.path()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(&index).await {
        Ok(html) => (
            [
                (CONTENT_TYPE, "text/html; charset=utf-8"),
                (CACHE_CONTROL, "no-cache"),
            ],
            html,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::looks_like_file;

    #[test]
    fn file_paths_never_fall_back_to_the_spa() {
        assert!(looks_like_file("/assets/index-abc.js"));
        assert!(looks_like_file("/assets/avatars/a"));
        assert!(looks_like_file("/favicon.ico"));
        assert!(!looks_like_file("/"));
        assert!(!looks_like_file("/units/12/core"));
        assert!(!looks_like_file("/lessons/3"));
    }
}
