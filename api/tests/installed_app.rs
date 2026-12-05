//! The installed app (docs/API.md「安裝成 app 與離線」): a session in use slides forward so the
//! teacher stays signed in, and the files that update the app are always revalidated.

#[macro_use]
mod common;

use axum::http::{Method, StatusCode};
use chrono::{DateTime, Utc};
use manna_api::auth::{sha256_hex, SESSION_DAYS, SESSION_MAX_DAYS};

use common::TestApp;

async fn expires_at(app: &TestApp, token: &str) -> DateTime<Utc> {
    sqlx::query_scalar("SELECT expires_at FROM sessions WHERE token_hash = $1")
        .bind(sha256_hex(token))
        .fetch_one(&app.db)
        .await
        .unwrap()
}

/// Moves the session's end to `hours` from now, as if time had passed since it was renewed.
async fn leave_hours(app: &TestApp, token: &str, hours: i32) {
    sqlx::query(
        "UPDATE sessions SET expires_at = now() + make_interval(hours => $2) WHERE token_hash = $1",
    )
    .bind(sha256_hex(token))
    .bind(hours)
    .execute(&app.db)
    .await
    .unwrap();
}

async fn me(app: &TestApp, token: &str) -> StatusCode {
    app.get("/api/me", Some(token)).await.0
}

fn hours_left(end: DateTime<Utc>) -> i64 {
    (end - Utc::now()).num_hours()
}

#[tokio::test]
async fn a_session_in_use_slides_forward_at_most_once_a_day() {
    let app = test_app!();
    let token = app.teacher("T-SLIDE-1", "general").await;
    let full = SESSION_DAYS * 24;

    let at_login = expires_at(&app, &token).await;
    assert_eq!(me(&app, &token).await, StatusCode::OK);
    assert_eq!(
        expires_at(&app, &token).await,
        at_login,
        "a new session is not written again"
    );

    // Less than a day since the last renewal: left alone.
    leave_hours(&app, &token, (full - 23) as i32).await;
    let recent = expires_at(&app, &token).await;
    assert_eq!(me(&app, &token).await, StatusCode::OK);
    assert_eq!(expires_at(&app, &token).await, recent);

    // Ten days left: using it gives the full term again.
    leave_hours(&app, &token, 240).await;
    assert_eq!(me(&app, &token).await, StatusCode::OK);
    let renewed = expires_at(&app, &token).await;
    assert!(
        hours_left(renewed) >= full - 1,
        "{} h left",
        hours_left(renewed)
    );
    assert_eq!(me(&app, &token).await, StatusCode::OK);
    assert_eq!(expires_at(&app, &token).await, renewed);
}

#[tokio::test]
async fn renewal_never_revives_a_session_and_ends_with_a_disabled_account() {
    let app = test_app!();

    let expired = app.teacher("T-SLIDE-2", "general").await;
    leave_hours(&app, &expired, -1).await;
    let ended = expires_at(&app, &expired).await;
    assert_eq!(me(&app, &expired).await, StatusCode::UNAUTHORIZED);
    assert_eq!(expires_at(&app, &expired).await, ended);

    let left = app.teacher("T-SLIDE-3", "general").await;
    leave_hours(&app, &left, 240).await;
    let before = expires_at(&app, &left).await;
    let (status, _) = app
        .post("/api/auth/logout", Some(&left), serde_json::json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me(&app, &left).await, StatusCode::UNAUTHORIZED);
    assert_eq!(expires_at(&app, &left).await, before);

    // Renewal no longer asks for an invite code (Google accounts have none, issue #267).
    let withdrawn = app.teacher("T-SLIDE-4", "general").await;
    leave_hours(&app, &withdrawn, 240).await;
    sqlx::query("UPDATE invite_codes SET revoked_at = now() WHERE research_id = 'T-SLIDE-4'")
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(me(&app, &withdrawn).await, StatusCode::OK);
    assert!(hours_left(expires_at(&app, &withdrawn).await) >= SESSION_DAYS * 24 - 1);

    // A disabled account: refused at once, and its session is not pushed back.
    let disabled = app.teacher("T-SLIDE-5", "general").await;
    leave_hours(&app, &disabled, 240).await;
    let fixed = expires_at(&app, &disabled).await;
    sqlx::query("UPDATE teachers SET disabled_at = now() WHERE research_id = 'T-SLIDE-5'")
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(me(&app, &disabled).await, StatusCode::UNAUTHORIZED);
    assert_eq!(expires_at(&app, &disabled).await, fixed);
}

/// Moves the login `days` back, with `hours` of the session left.
async fn logged_in_days_ago(app: &TestApp, token: &str, days: i64, hours: i32) {
    sqlx::query(
        "UPDATE sessions SET created_at = now() - make_interval(days => $2) WHERE token_hash = $1",
    )
    .bind(sha256_hex(token))
    .bind(days as i32)
    .execute(&app.db)
    .await
    .unwrap();
    leave_hours(app, token, hours).await;
}

async fn ends_at_the_cap(app: &TestApp, token: &str) -> bool {
    sqlx::query_scalar(
        "SELECT expires_at = created_at + make_interval(days => $2) FROM sessions WHERE token_hash = $1",
    )
    .bind(sha256_hex(token))
    .bind(SESSION_MAX_DAYS as i32)
    .fetch_one(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn use_never_takes_a_session_past_its_cap_and_it_can_be_ended_everywhere() {
    let app = test_app!();
    let token = app.teacher("T-SLIDE-5", "general").await;

    // Five days before the cap, with two left: renewed only as far as the cap.
    logged_in_days_ago(&app, &token, SESSION_MAX_DAYS - 5, 48).await;
    assert_eq!(me(&app, &token).await, StatusCode::OK);
    assert!(ends_at_the_cap(&app, &token).await);
    let last = expires_at(&app, &token).await;
    assert!((4 * 24..=5 * 24).contains(&hours_left(last)));
    assert_eq!(me(&app, &token).await, StatusCode::OK);
    assert_eq!(expires_at(&app, &token).await, last);

    // The statement in docs/API.md「保持登入」 signs the account out on every device at once.
    sqlx::query(
        "UPDATE sessions SET revoked_at = now()
          WHERE revoked_at IS NULL
            AND teacher_id = (SELECT id FROM teachers WHERE research_id = 'T-SLIDE-5')",
    )
    .execute(&app.db)
    .await
    .unwrap();
    assert_eq!(me(&app, &token).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_build_without_a_service_worker_retires_the_one_browsers_have() {
    let dir = std::env::temp_dir().join(format!("manna-pwa-{}", manna_api::auth::new_token()));
    std::fs::create_dir_all(&dir).unwrap();
    let static_dir = dir.clone();
    let app = test_app!(move |c: &mut manna_api::config::Config| c.static_dir = static_dir);

    // No frontend at all is a broken deploy, not a decision: installed apps keep their copy.
    let nothing = app.send_raw(Method::GET, "/sw.js", &[], Vec::new()).await;
    assert_eq!(nothing.status, StatusCode::NOT_FOUND);

    std::fs::write(dir.join("index.html"), "<html>manna-index</html>").unwrap();
    let retire = app.send_raw(Method::GET, "/sw.js", &[], Vec::new()).await;
    assert_eq!(retire.status, StatusCode::OK);
    assert!(retire.header("content-type").contains("javascript"));
    assert_eq!(retire.header("cache-control"), "no-cache");
    let script = String::from_utf8_lossy(&retire.body);
    assert!(script.contains("registration.unregister()"));
    assert!(script.contains("caches.delete"));

    std::fs::write(dir.join("sw.js"), "// built worker").unwrap();
    let built = app.send_raw(Method::GET, "/sw.js", &[], Vec::new()).await;
    assert_eq!(built.body, b"// built worker");
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn the_files_that_update_the_app_are_revalidated() {
    let dir = std::env::temp_dir().join(format!("manna-pwa-{}", manna_api::auth::new_token()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "<html>manna-index</html>").unwrap();
    std::fs::write(dir.join("sw.js"), "self.skipWaiting()").unwrap();
    std::fs::write(dir.join("manifest.webmanifest"), "{}").unwrap();
    std::fs::write(dir.join("assets/app-1a2b.js"), "console.log('app')").unwrap();
    let static_dir = dir.clone();
    let app = test_app!(move |c: &mut manna_api::config::Config| c.static_dir = static_dir);

    for path in [
        "/",
        "/index.html",
        "/sw.js",
        "/manifest.webmanifest",
        "/runs/7",
    ] {
        let response = app.send_raw(Method::GET, path, &[], Vec::new()).await;
        assert_eq!(response.status, StatusCode::OK, "{path}");
        assert_eq!(response.header("cache-control"), "no-cache", "{path}");
    }
    let manifest = app
        .send_raw(Method::GET, "/manifest.webmanifest", &[], Vec::new())
        .await;
    assert_eq!(manifest.header("content-type"), "application/manifest+json");
    let worker = app.send_raw(Method::GET, "/sw.js", &[], Vec::new()).await;
    assert!(worker.header("content-type").contains("javascript"));
    let asset = app
        .send_raw(Method::GET, "/assets/app-1a2b.js", &[], Vec::new())
        .await;
    assert_eq!(asset.header("cache-control"), "");
    std::fs::remove_dir_all(dir).ok();
}
