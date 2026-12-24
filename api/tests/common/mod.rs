//! Integration-test harness: one throwaway database per test (`CREATE DATABASE test_<random>`),
//! cloned from the migrated template and dropped (WITH FORCE) when the test ends, so tests
//! can run in parallel against one Postgres server.
//!
//! Requires `DATABASE_URL` (a role allowed to CREATE DATABASE on a server with pgvector).
//! Without it tests are skipped locally, but fail when `CI` is set.

#![allow(dead_code)]

pub mod ai;
pub mod community;
pub mod core;
pub mod db;
pub mod fixtures;
pub mod google;
pub mod memory;
mod poll;
pub mod storage;
pub mod stub;
mod template_db;

use std::str::FromStr;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use manna_api::config::Config;
use manna_api::{auth, build_app, build_internal_app, db as application_db, AppState};
use rand::RngCore;
use serde_json::{json, Value};
use sqlx::postgres::{PgArguments, PgConnectOptions};
use sqlx::{ConnectOptions, Connection, PgPool};
use tower::ServiceExt;

pub fn err_code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or("<none>")
}

pub fn err_message(body: &Value) -> &str {
    body["error"]["message"].as_str().unwrap_or_default()
}

pub struct TestApp {
    pub app: Router,
    /// The internal listener's router (only the memory forwarder).
    pub internal: Router,
    /// The state both routers share (background workers can be driven with it).
    pub state: AppState,
    pub db: PgPool,
    db_name: String,
    /// The research reader role made by `with_research_reader`, dropped with the database.
    reader_role: Option<String>,
    admin_opts: PgConnectOptions,
}

/// Creates a TestApp or returns from the test when no database is configured.
#[macro_export]
macro_rules! test_app {
    () => {
        $crate::test_app!(|_c: &mut manna_api::config::Config| {})
    };
    ($customize:expr) => {
        match common::TestApp::new($customize).await {
            Some(app) => app,
            None => return,
        }
    };
}

/// A response as it left the server: for downloads and anything that is not JSON.
pub struct RawResponse {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub body: Vec<u8>,
}

impl RawResponse {
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }
}

/// One part of a `multipart/form-data` body.
pub enum Part<'a> {
    Text(&'a str, &'a str),
    /// field name, file name, content
    File(&'a str, &'a str, &'a [u8]),
}

pub const MULTIPART_BOUNDARY: &str = "----manna-test-boundary-7MA4YWxkTrZu0gW";

pub fn multipart_body(parts: &[Part<'_>]) -> Vec<u8> {
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{MULTIPART_BOUNDARY}\r\n").as_bytes());
        match part {
            Part::Text(name, value) => {
                body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                        .as_bytes(),
                );
            }
            Part::File(name, filename, data) => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\n\
                         Content-Type: application/octet-stream\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(data);
                body.extend_from_slice(b"\r\n");
            }
        }
    }
    body.extend_from_slice(format!("--{MULTIPART_BOUNDARY}--\r\n").as_bytes());
    body
}

impl TestApp {
    pub async fn new(customize: impl FnOnce(&mut Config)) -> Option<Self> {
        Self::new_seeded(customize, None, |_| async {}).await
    }

    /// Like [`TestApp::new`], but the database is first migrated only up to (and including)
    /// migration `stop_after`, `seed` runs against that older schema, and then the remaining
    /// migrations run: for testing a data migration exactly as a deployment performs it.
    pub async fn new_seeded<F, Fut>(
        customize: impl FnOnce(&mut Config),
        stop_after: Option<i64>,
        seed: F,
    ) -> Option<Self>
    where
        F: FnOnce(PgPool) -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        let url = match std::env::var("DATABASE_URL") {
            Ok(u) if !u.trim().is_empty() => u,
            _ => {
                if std::env::var_os("CI").is_some() {
                    panic!("DATABASE_URL must be set for integration tests in CI");
                }
                eprintln!("skipping integration test: DATABASE_URL is not set");
                return None;
            }
        };
        let admin_opts = PgConnectOptions::from_str(&url)
            .expect("valid DATABASE_URL")
            .disable_statement_logging();
        let mut buf = [0u8; 8];
        rand::rngs::OsRng.fill_bytes(&mut buf);
        let db_name = format!("test_{}", hex::encode(buf));
        let mut admin = sqlx::PgConnection::connect_with(&admin_opts)
            .await
            .expect("connect to DATABASE_URL");
        if stop_after.is_some() {
            sqlx::query(&format!("CREATE DATABASE \"{db_name}\""))
                .execute(&mut admin)
                .await
                .expect("create empty database for migration test");
        } else {
            template_db::clone_database(&mut admin, &admin_opts, &db_name)
                .await
                .expect("clone migrated test database");
        }
        admin.close().await.ok();

        let pool = application_db::connect_with(admin_opts.clone().database(&db_name), 5)
            .await
            .expect("connect to test database");
        if let Some(stop_after) = stop_after {
            let older = sqlx::migrate::Migrator {
                migrations: std::borrow::Cow::Owned(
                    application_db::MIGRATOR
                        .migrations
                        .iter()
                        .filter(|m| m.version <= stop_after)
                        .cloned()
                        .collect(),
                ),
                ..sqlx::migrate::Migrator::DEFAULT
            };
            older.run(&pool).await.expect("older migrations");
            seed(pool.clone()).await;
            application_db::migrate(&pool)
                .await
                .expect("remaining migrations");
        }

        let mut config = Config::for_tests(url);
        customize(&mut config);
        let state = AppState::new(pool.clone(), config);
        let app = build_app(state.clone());
        let internal = build_internal_app(state.clone());
        Some(Self {
            app,
            internal,
            state,
            db: pool,
            db_name,
            reader_role: None,
            admin_opts,
        })
    }

    /// Changes the shared state and rebuilds only the public router (`self.app`), not the internal one.
    pub fn with_state(&mut self, f: impl FnOnce(&mut AppState)) {
        f(&mut self.state);
        self.app = build_app(self.state.clone());
    }

    /// Points the research routes at a read-only login on this test's database, as the dashboard
    /// has in production. The pool is `self.state.research_db`; the role goes with the test.
    pub async fn with_research_reader(&mut self) {
        let role = format!("reader_{}", self.db_name);
        sqlx::query(&format!(
            "CREATE ROLE {role} LOGIN PASSWORD 'test-only-dashboard'"
        ))
        .execute(&self.db)
        .await
        .unwrap();
        self.reader_role = Some(role.clone());
        for statement in [
            format!("GRANT USAGE ON SCHEMA research TO {role}"),
            format!("GRANT SELECT ON ALL TABLES IN SCHEMA research TO {role}"),
        ] {
            sqlx::query(&statement).execute(&self.db).await.unwrap();
        }
        let url = self
            .db
            .connect_options()
            .as_ref()
            .clone()
            .username(&role)
            .password("test-only-dashboard")
            .to_url_lossy();
        let reader = manna_api::research::connect_reader(url.as_str(), &self.db)
            .await
            .unwrap();
        self.with_state(|state| state.research_db = Some(reader));
    }

    /// A request to the internal listener (`INTERNAL_PORT`): the memory index's forwarder.
    pub async fn internal_post(
        &self,
        path: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(Method::POST).uri(path);
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        let resp = self
            .internal
            .clone()
            .oneshot(req.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
        (status, value)
    }

    pub async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        content_type: Option<&str>,
        body: Vec<u8>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(path);
        if let Some(t) = token {
            req = req.header("authorization", format!("Bearer {t}"));
        }
        if let Some(ct) = content_type {
            req = req.header("content-type", ct);
        }
        let resp = self
            .app
            .clone()
            .oneshot(req.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        (status, value)
    }

    /// Sends a request and returns the response untouched (headers and raw body).
    pub async fn send_raw(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> RawResponse {
        let mut req = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        let resp = self
            .app
            .clone()
            .oneshot(req.body(Body::from(body)).unwrap())
            .await
            .unwrap();
        RawResponse {
            status: resp.status(),
            headers: resp.headers().clone(),
            body: resp
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        }
    }

    /// A signed-in `GET`, with the response left untouched (a download).
    pub async fn get_raw(&self, path: &str, token: &str) -> RawResponse {
        let auth = format!("Bearer {token}");
        self.send_raw(Method::GET, path, &[("authorization", &auth)], Vec::new())
            .await
    }

    /// A download as the browser asks for it again: `GET` with `If-None-Match`, either part
    /// optional.
    pub async fn conditional_get(
        &self,
        path: &str,
        token: Option<&str>,
        if_none_match: Option<&str>,
    ) -> RawResponse {
        let bearer = token.map(|t| format!("Bearer {t}"));
        let mut headers: Vec<(&str, &str)> = Vec::new();
        if let Some(b) = &bearer {
            headers.push(("authorization", b));
        }
        if let Some(tag) = if_none_match {
            headers.push(("if-none-match", tag));
        }
        self.send_raw(Method::GET, path, &headers, Vec::new()).await
    }

    /// `POST` of a `multipart/form-data` body.
    pub async fn post_multipart(
        &self,
        path: &str,
        token: Option<&str>,
        parts: &[Part<'_>],
    ) -> (StatusCode, Value) {
        self.send(
            Method::POST,
            path,
            token,
            Some(&format!(
                "multipart/form-data; boundary={MULTIPART_BOUNDARY}"
            )),
            multipart_body(parts),
        )
        .await
    }

    /// Runs one statement with `manna.history_rewrite` on, for a test that sets up old or odd
    /// history: the history tables reject other changes (migration 0064). Rows affected.
    pub async fn rewrite_history(
        &self,
        query: sqlx::query::Query<'_, sqlx::Postgres, PgArguments>,
    ) -> u64 {
        let mut tx = self.db.begin().await.expect("begin");
        sqlx::query("SELECT set_config('manna.history_rewrite', 'on', TRUE)")
            .execute(&mut *tx)
            .await
            .expect("history_rewrite");
        let done = query.execute(&mut *tx).await.expect("rewrite history");
        tx.commit().await.expect("commit");
        done.rows_affected()
    }

    pub async fn delete(&self, path: &str, token: Option<&str>) -> (StatusCode, Value) {
        self.send(Method::DELETE, path, token, None, Vec::new())
            .await
    }

    pub async fn get(&self, path: &str, token: Option<&str>) -> (StatusCode, Value) {
        self.send(Method::GET, path, token, None, Vec::new()).await
    }

    pub async fn post(&self, path: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        self.send(
            Method::POST,
            path,
            token,
            Some("application/json"),
            body.to_string().into_bytes(),
        )
        .await
    }

    pub async fn put(&self, path: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        self.send(
            Method::PUT,
            path,
            token,
            Some("application/json"),
            body.to_string().into_bytes(),
        )
        .await
    }

    pub async fn patch(&self, path: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        self.send(
            Method::PATCH,
            path,
            token,
            Some("application/json"),
            body.to_string().into_bytes(),
        )
        .await
    }

    pub async fn post_csv(
        &self,
        path: &str,
        token: Option<&str>,
        csv: &str,
    ) -> (StatusCode, Value) {
        self.send(
            Method::POST,
            path,
            token,
            Some("text/csv"),
            csv.as_bytes().to_vec(),
        )
        .await
    }

    /// A new session for the account `research_id`, made with `track` and `role` on first use
    /// (later calls land on the same account, whatever they pass). Returns the token and the
    /// account id. Signing in is Google's (`common::google` drives that flow); most tests only
    /// need someone signed in, so this writes the account and session directly.
    pub async fn account(&self, research_id: &str, track: &str, role: &str) -> (String, i64) {
        // Every test account shares under its research id as its 公開名稱, so the community
        // tests can tell owners apart by name. (A real 公開名稱 has no digits: teacher_names::clean_public_name.)
        sqlx::query(
            "INSERT INTO teachers (research_id, school_track, role, public_name)
             VALUES ($1, $2, $3, left($1, 20))
             ON CONFLICT (research_id) DO NOTHING",
        )
        .bind(research_id)
        .bind(track)
        .bind(role)
        .execute(&self.db)
        .await
        .expect("create account");
        let id: i64 = sqlx::query_scalar(
            "SELECT id FROM teachers WHERE research_id = $1 AND deleted_at IS NULL",
        )
        .bind(research_id)
        .fetch_one(&self.db)
        .await
        .expect("account id");
        let token = auth::create_session(&self.db, id).await.expect("session");
        (token, id)
    }

    /// `PI-001`, the first PI.
    pub async fn pi_token(&self) -> String {
        self.account(auth::BOOTSTRAP_RESEARCH_ID, "general", "pi")
            .await
            .0
    }

    /// A signed-in 教師 account.
    pub async fn teacher(&self, research_id: &str, track: &str) -> String {
        self.teacher_with_id(research_id, track).await.0
    }

    pub async fn teacher_with_id(&self, research_id: &str, track: &str) -> (String, i64) {
        self.account(research_id, track, "teacher").await
    }

    pub async fn create_unit(&self, token: &str, title: &str) -> i64 {
        let (s, v) = self
            .post("/api/units", Some(token), json!({ "title": title }))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v["id"].as_i64().unwrap()
    }

    pub async fn create_worksheet(&self, token: &str, body: Value) -> i64 {
        let (s, v) = self.post("/api/worksheets", Some(token), body).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        v["id"].as_i64().unwrap()
    }

    /// `GET /api/worksheets/:id` (200): the worksheet's state.
    pub async fn worksheet(&self, token: &str, id: i64) -> Value {
        let (s, v) = self
            .get(&format!("/api/worksheets/{id}"), Some(token))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v
    }

    /// `PUT /api/worksheets/:id` (200): the saved state.
    pub async fn save_worksheet(&self, token: &str, id: i64, body: Value) -> Value {
        let (s, v) = self
            .put(&format!("/api/worksheets/{id}"), Some(token), body)
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v
    }

    /// The editor's save of the content, made from the version it loaded (`seen`).
    pub async fn save_content(&self, token: &str, id: i64, content: &Value, seen: &Value) -> Value {
        let body = json!({"content": content, "base_version_no": seen});
        self.save_worksheet(token, id, body).await
    }

    /// The printed sheet of a worksheet for one version and reader.
    pub async fn sheet(&self, token: &str, id: i64, level: &str, audience: &str) -> Value {
        let (s, v) = self
            .get(
                &format!("/api/worksheets/{id}/sheet?level={level}&audience={audience}"),
                Some(token),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v
    }

    /// One download of a worksheet (200): `format` docx or pdf, for one version and reader.
    pub async fn export_worksheet(
        &self,
        token: &str,
        id: i64,
        format: &str,
        level: &str,
        audience: &str,
    ) -> RawResponse {
        let r = self
            .get_raw(
                &format!(
                    "/api/worksheets/{id}/export?format={format}&level={level}&audience={audience}"
                ),
                token,
            )
            .await;
        assert_eq!(
            r.status,
            StatusCode::OK,
            "{format} {level} {audience}: {}",
            String::from_utf8_lossy(&r.body)
        );
        r
    }

    /// The document XML of a worksheet's DOCX download.
    pub async fn export_docx(&self, token: &str, id: i64, level: &str, audience: &str) -> String {
        let r = self
            .export_worksheet(token, id, "docx", level, audience)
            .await;
        fixtures::docx_xml(r.body)
    }

    pub async fn create_prep_session(&self, token: &str, body: Value) -> Value {
        let (s, v) = self.post("/api/prep-sessions", Some(token), body).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
        v
    }

    pub async fn create_lesson(&self, token: &str, unit_id: i64, title: &str) -> i64 {
        let (s, v) = self
            .post(
                &format!("/api/units/{unit_id}/lessons"),
                Some(token),
                json!({ "title": title }),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v["id"].as_i64().unwrap()
    }

    /// Gives a lesson its text in 逐步設計 (200): the saved SOP state.
    pub async fn set_lesson_text(
        &self,
        token: &str,
        lesson: i64,
        title: &str,
        text: &str,
    ) -> Value {
        let (s, v) = self
            .put(
                &format!("/api/lessons/{lesson}/sop/material"),
                Some(token),
                json!({ "title": title, "text": text }),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v
    }

    /// Saves a lesson's SOP content (200): the saved state.
    pub async fn save_sop(&self, token: &str, lesson: i64, content: Value) -> Value {
        let (s, v) = self
            .put(
                &format!("/api/lessons/{lesson}/sop"),
                Some(token),
                json!({ "content": content }),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v
    }

    /// A new class with its profile (200); returns its id.
    pub async fn create_class(&self, token: &str, name: &str, profile: &str) -> i64 {
        let (s, v) = self
            .post(
                "/api/classes",
                Some(token),
                json!({ "name": name, "class_profile": profile }),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v["id"].as_i64().unwrap()
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let name = self.db_name.clone();
        let role = self.reader_role.take();
        let opts = self.admin_opts.clone();
        // Drop the database from a separate runtime: Drop cannot await.
        let _ = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                if let Ok(mut conn) = sqlx::PgConnection::connect_with(&opts).await {
                    let _ =
                        sqlx::query(&format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"))
                            .execute(&mut conn)
                            .await;
                    if let Some(role) = role {
                        let _ = sqlx::query(&format!("DROP ROLE IF EXISTS {role}"))
                            .execute(&mut conn)
                            .await;
                    }
                    let _ = conn.close().await;
                }
            });
        })
        .join();
    }
}
