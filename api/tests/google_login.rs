//! Google sign-in and open registration (issue #267, docs/API.md「Google 登入」): the redirect
//! dance with a fake Google, registration and research ids, every refusal, the PI's account
//! management (assign, unbind, disable) and the 開放註冊 switch.

#[macro_use]
mod common;

use std::sync::Arc;

use axum::http::StatusCode;
use manna_api::auth::sha256_hex;
use manna_api::google_login::{Audience, FakeGoogle, IdClaims, Verified, AUTH_URL};

type ClaimsChange = fn(&mut IdClaims);
use serde_json::{json, Value};
use sha2::Digest;

use common::google::{self, claims, set_cookie, set_cookie_line};
use common::{err_code, TestApp};

async fn google_app() -> Option<(TestApp, Arc<FakeGoogle>)> {
    let fake = Arc::new(FakeGoogle::default());
    let app = TestApp::new(|c| google::configure(c, &fake)).await?;
    Some((app, fake))
}

macro_rules! google_app {
    () => {
        match google_app().await {
            Some(pair) => pair,
            None => return,
        }
    };
}

async fn this_year(app: &TestApp) -> i32 {
    sqlx::query_scalar("SELECT EXTRACT(YEAR FROM now() AT TIME ZONE 'Asia/Taipei')::int")
        .fetch_one(&app.db)
        .await
        .unwrap()
}

async fn teacher_count(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM teachers")
        .fetch_one(&app.db)
        .await
        .unwrap()
}

fn account(accounts: &Value, id: i64) -> &Value {
    accounts
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .expect("account in the list")
}

async fn me(app: &TestApp, token: &str) -> StatusCode {
    app.get("/api/me", Some(token)).await.0
}

#[tokio::test]
async fn a_new_google_account_registers_and_comes_back_to_the_same_account() {
    let (app, fake) = google_app!();

    let (s, v) = app.get("/api/auth/config", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, json!({ "google": true, "registration_open": true }));

    // Start: to Google with PKCE, a nonce and the account chooser; a signed short cookie.
    let started = app.google_start(Some("/units?tab=1")).await;
    assert!(
        started.location.starts_with(AUTH_URL),
        "{}",
        started.location
    );
    let param = |name| google::query_param(&started.location, name).unwrap_or_default();
    assert_eq!(param("client_id"), google::CLIENT_ID);
    assert_eq!(param("redirect_uri"), google::REDIRECT_URI);
    assert_eq!(param("response_type"), "code");
    assert_eq!(param("scope"), "openid email");
    assert_eq!(param("prompt"), "select_account");
    assert_eq!(param("code_challenge_method"), "S256");
    assert!(!started.state.is_empty() && !started.nonce.is_empty());
    let line = set_cookie_line(&started.response, "manna_google_state");
    for part in [
        "HttpOnly",
        "Secure",
        "SameSite=Lax",
        "Path=/api/auth/google;",
        "Max-Age=600",
    ] {
        assert!(line.contains(part), "{part} in {line}");
    }

    // Google answers; the callback leaves a registration ticket and goes to the web app.
    fake.add(
        "code-new",
        claims("sub-new", "New.Teacher@Example.com", &started.nonce),
    );
    let called = app.google_callback(&started, "code-new").await;
    assert_eq!(called.location, "/login/google?next=%2Funits%3Ftab%3D1");
    let ticket = called.ticket.clone().expect("ticket cookie");
    let line = set_cookie_line(&called.response, "manna_google_ticket");
    for part in [
        "HttpOnly",
        "Secure",
        "SameSite=Lax",
        "Path=/api/auth/google/;",
        "Max-Age=1800",
    ] {
        assert!(line.contains(part), "{part} in {line}");
    }
    assert_eq!(
        set_cookie(&called.response, "manna_google_state").as_deref(),
        Some("")
    );
    // PKCE: the verifier sent to Google matches the challenge the browser carried.
    let (code, verifier, redirect) = fake.seen.lock().unwrap()[0].clone();
    assert_eq!(
        (code.as_str(), redirect.as_str()),
        ("code-new", google::REDIRECT_URI)
    );
    let challenge = base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        sha2::Sha256::digest(verifier.as_bytes()),
    );
    assert_eq!(param("code_challenge"), challenge);

    // Finish: not an account yet.
    let (s, v) = app.google_finish(Some(&ticket)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v, json!({ "needs_registration": true }));
    assert_eq!(
        teacher_count(&app).await,
        0,
        "nothing is created before registering"
    );

    // A school type is required; a mistake keeps the ticket.
    for body in [json!({}), json!({ "school_track": "elementary" })] {
        let (s, v) = app.google_register(Some(&ticket), body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    }
    let (s, _) = app
        .google_register(
            Some(&ticket),
            json!({ "school_track": "general", "display_name": "a\nb" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, v) = app
        .google_register(
            Some(&ticket),
            json!({ "school_track": "vocational", "display_name": " 林老師 " }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let year = this_year(&app).await;
    let teacher = &v["teacher"];
    assert_eq!(teacher["research_id"], format!("T-{year}-001"));
    assert_eq!(teacher["role"], "teacher");
    assert_eq!(teacher["school_track"], "vocational");
    assert_eq!(teacher["display_name"], "林老師");
    assert_eq!(teacher["capabilities"], json!(["use_materials"]));
    let token = v["token"].as_str().unwrap().to_string();
    assert_eq!(me(&app, &token).await, StatusCode::OK);
    let (_, me_body) = app.get("/api/me", Some(&token)).await;
    assert!(
        !me_body.to_string().to_lowercase().contains("example.com"),
        "{me_body}"
    );

    // What is stored: the sub's hash, the Email sealed, consent pending.
    let (sub_hash, email_enc, assigned): (Option<String>, Vec<u8>, Option<Vec<u8>>) =
        sqlx::query_as(
            "SELECT google_sub_hash, email_enc, assigned_email_enc FROM identity_map
              WHERE research_id = $1",
        )
        .bind(format!("T-{year}-001"))
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(sub_hash.as_deref(), Some(sha256_hex("sub-new").as_str()));
    assert!(!String::from_utf8_lossy(&email_enc).contains("xample"));
    assert_eq!(
        google::key().decrypt(&email_enc).as_deref(),
        Some("new.teacher@example.com")
    );
    assert!(assigned.is_none());
    let consent: String =
        sqlx::query_scalar("SELECT consent_scope FROM teachers WHERE research_id = $1")
            .bind(format!("T-{year}-001"))
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(consent, "pending");
    // Nothing about the Email reached the research tables.
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM usage_logs WHERE payload::text ILIKE '%example.com%'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(logged, 0);

    // The ticket is spent.
    let (s, v) = app
        .google_register(Some(&ticket), json!({ "school_track": "general" }))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{v}");

    // The same Google account again: the same account, straight in (a login ticket, 2 minutes).
    let called = app
        .google_sign_in(&fake, "sub-new", "new.teacher@example.com")
        .await;
    assert_eq!(called.location, "/login/google?next=%2F");
    assert!(set_cookie_line(&called.response, "manna_google_ticket").contains("Max-Age=120"));
    let (s, v) = app.google_finish(called.ticket.as_deref()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["teacher"]["id"], teacher["id"]);
    assert_eq!(teacher_count(&app).await, 1);

    // Google's Email changed: the stored one follows.
    app.google_login(&fake, "sub-new", "Renamed@Example.org")
        .await;
    let email_enc: Vec<u8> =
        sqlx::query_scalar("SELECT email_enc FROM identity_map WHERE google_sub_hash = $1")
            .bind(sha256_hex("sub-new"))
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(
        google::key().decrypt(&email_enc).as_deref(),
        Some("renamed@example.org")
    );
}

#[tokio::test]
async fn research_ids_count_up_within_the_year_without_collisions() {
    let (app, fake) = google_app!();
    let year = this_year(&app).await;
    // An older numbering and other formats do not get in the way.
    for id in [
        format!("T-{year}-007"),
        format!("T-{}-050", year - 1),
        "T-OLD-900".into(),
    ] {
        sqlx::query("INSERT INTO teachers (research_id, school_track) VALUES ($1, 'general')")
            .bind(id)
            .execute(&app.db)
            .await
            .unwrap();
    }
    let (_, first) = app.google_teacher(&fake, "sub-a", "a@example.com").await;
    assert_eq!(first["research_id"], format!("T-{year}-008"));

    // Two registrations at the same moment.
    let b = app
        .google_sign_in(&fake, "sub-b", "b@example.com")
        .await
        .ticket
        .unwrap();
    let c = app
        .google_sign_in(&fake, "sub-c", "c@example.com")
        .await
        .ticket
        .unwrap();
    let body = json!({ "school_track": "comprehensive" });
    let ((sb, vb), (sc, vc)) = tokio::join!(
        app.google_register(Some(&b), body.clone()),
        app.google_register(Some(&c), body.clone())
    );
    assert_eq!((sb, sc), (StatusCode::OK, StatusCode::OK), "{vb} {vc}");
    let mut ids = vec![
        vb["teacher"]["research_id"].as_str().unwrap().to_string(),
        vc["teacher"]["research_id"].as_str().unwrap().to_string(),
    ];
    ids.sort();
    assert_eq!(ids, [format!("T-{year}-009"), format!("T-{year}-010")]);
}

#[tokio::test]
async fn the_callback_refuses_bad_state_nonce_audience_and_unverified_emails() {
    let (app, fake) = google_app!();
    let refused = |called: &common::google::Called| {
        assert!(called.ticket.is_none(), "{}", called.location);
        assert!(!called.location.contains("code"), "{}", called.location);
        assert!(!called.location.contains("example"), "{}", called.location);
        called.error().unwrap_or_default()
    };

    // A state that does not match the cookie, or no cookie at all.
    let started = app.google_start(Some("/dashboard")).await;
    fake.add("c1", claims("s", "x@example.com", &started.nonce));
    let called = app
        .google_callback_raw("state=forged&code=c1", Some(&started.cookie))
        .await;
    assert_eq!(refused(&called), "state");
    assert_eq!(
        google::query_param(&called.location, "next").as_deref(),
        Some("/dashboard")
    );
    let called = app
        .google_callback_raw(&format!("state={}&code=c1", started.state), None)
        .await;
    assert_eq!(refused(&called), "state");
    let called = app
        .google_callback_raw(
            &format!("state={}&code=c1", started.state),
            Some("tampered.cookie"),
        )
        .await;
    assert_eq!(refused(&called), "state");

    // Cancelled at Google.
    let started = app.google_start(None).await;
    let called = app
        .google_callback_raw(
            &format!("state={}&error=access_denied", started.state),
            Some(&started.cookie),
        )
        .await;
    assert_eq!(refused(&called), "cancelled");

    // Google unreachable; Google refusing the code.
    let started = app.google_start(None).await;
    assert_eq!(
        refused(&app.google_callback(&started, "unreachable").await),
        "google_unavailable"
    );
    let started = app.google_start(None).await;
    assert_eq!(
        refused(&app.google_callback(&started, "never-issued").await),
        "token"
    );

    // ID token checks: each case changes one claim of a good answer.
    let cases: [(&str, ClaimsChange); 5] = [
        ("token", |c| c.nonce = Some("another-nonce".into())),
        ("token", |c| {
            c.aud = Audience::One("someone-else.apps.googleusercontent.com".into())
        }),
        ("token", |c| c.iss = "https://evil.example".into()),
        ("token", |c| c.exp = 1),
        ("email_unverified", |c| {
            c.email_verified = Some(Verified::Bool(false))
        }),
    ];
    for (expected, change) in cases {
        let started = app.google_start(None).await;
        let mut answer = claims("s", "x@example.com", &started.nonce);
        change(&mut answer);
        fake.add("checked", answer);
        assert_eq!(
            refused(&app.google_callback(&started, "checked").await),
            expected
        );
    }
    // Every callback clears the state cookie.
    let started = app.google_start(None).await;
    fake.add("once", claims("s", "x@example.com", &started.nonce));
    let first = app.google_callback(&started, "once").await;
    assert!(first.ticket.is_some());
    assert_eq!(
        set_cookie(&first.response, "manna_google_state").as_deref(),
        Some("")
    );
    assert_eq!(teacher_count(&app).await, 0);
}

#[tokio::test]
async fn tickets_are_single_use_and_expire() {
    let (app, fake) = google_app!();
    let (_, teacher) = app.google_teacher(&fake, "sub-t", "t@example.com").await;

    let ticket = app
        .google_sign_in(&fake, "sub-t", "t@example.com")
        .await
        .ticket
        .unwrap();
    let (s, v) = app.google_finish(Some(&ticket)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["teacher"]["id"], teacher["id"]);
    let (s, v) = app.google_finish(Some(&ticket)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{v}");
    assert_eq!(err_code(&v), "unauthorized");
    let (s, _) = app.google_finish(None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = app.google_finish(Some("not-a-ticket")).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Expired login and registration tickets.
    let login = app
        .google_sign_in(&fake, "sub-t", "t@example.com")
        .await
        .ticket
        .unwrap();
    let register = app
        .google_sign_in(&fake, "sub-u", "u@example.com")
        .await
        .ticket
        .unwrap();
    sqlx::query("UPDATE login_tickets SET expires_at = now() - interval '1 second'")
        .execute(&app.db)
        .await
        .unwrap();
    let (s, _) = app.google_finish(Some(&login)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = app.google_finish(Some(&register)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = app
        .google_register(Some(&register), json!({ "school_track": "general" }))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // A login ticket cannot register, and only hashes are stored.
    let login = app
        .google_sign_in(&fake, "sub-t", "t@example.com")
        .await
        .ticket
        .unwrap();
    let (s, _) = app
        .google_register(Some(&login), json!({ "school_track": "general" }))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM login_tickets WHERE token_hash = $1")
            .bind(&login)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(stored, 0);
}

#[tokio::test]
async fn next_only_goes_to_a_page_of_this_site() {
    let (app, fake) = google_app!();
    for (next, expected) in [
        ("https://evil.example/x", "/login/google?next=%2F"),
        ("//evil.example", "/login/google?next=%2F"),
        ("/\\evil.example", "/login/google?next=%2F"),
        ("/dashboard", "/login/google?next=%2Fdashboard"),
    ] {
        let started = app.google_start(Some(next)).await;
        fake.add("n", claims("sub-n", "n@example.com", &started.nonce));
        let called = app.google_callback(&started, "n").await;
        assert_eq!(called.location, expected, "{next}");
    }
}

#[tokio::test]
async fn closed_registration_refuses_new_accounts_but_not_existing_ones() {
    let (app, fake) = google_app!();
    let pi = app.pi_token().await;
    let (_, existing) = app
        .google_teacher(&fake, "sub-old", "old@example.com")
        .await;
    // A registration that started while it was open.
    let pending = app
        .google_sign_in(&fake, "sub-late", "late@example.com")
        .await
        .ticket
        .unwrap();

    let (s, v) = app
        .put(
            "/api/admin/settings",
            Some(&pi),
            json!({ "registration_open": false }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["registration_open"], false);
    assert_eq!(
        v["route_choice_enabled"], true,
        "the other switch is untouched"
    );
    let (_, v) = app.get("/api/auth/config", None).await;
    assert_eq!(v, json!({ "google": true, "registration_open": false }));
    // Not research data: no usage_logs row for this switch.
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM usage_logs WHERE payload->>'key' = 'registration_open'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(logged, 0);

    let called = app
        .google_sign_in(&fake, "sub-new", "new@example.com")
        .await;
    assert_eq!(called.error().as_deref(), Some("registration_closed"));
    assert!(called.ticket.is_none());
    let (s, v) = app
        .google_register(Some(&pending), json!({ "school_track": "general" }))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");

    let (_, again) = app.google_login(&fake, "sub-old", "old@example.com").await;
    assert_eq!(again["id"], existing["id"]);

    // Open again: the pending registration still works (the refusal did not spend it).
    app.put(
        "/api/admin/settings",
        Some(&pi),
        json!({ "registration_open": true }),
    )
    .await;
    let (s, v) = app
        .google_register(Some(&pending), json!({ "school_track": "general" }))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");

    // Teachers cannot flip it; an empty change is refused.
    let (token, _) = app.google_login(&fake, "sub-old", "old@example.com").await;
    let (s, _) = app
        .put(
            "/api/admin/settings",
            Some(&token),
            json!({ "registration_open": false }),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app.put("/api/admin/settings", Some(&pi), json!({})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_assigned_email_binds_the_google_account_to_the_existing_account() {
    let (app, fake) = google_app!();
    let pi = app.pi_token().await;
    let (old_token, old_id) = app.teacher_with_id("T-OLD-1", "vocational").await;
    let (_, other_id) = app.teacher_with_id("T-OLD-2", "general").await;

    let path = format!("/api/admin/accounts/{old_id}/google-email");
    let (s, _) = app
        .put(&path, Some(&pi), json!({ "email": "not an email" }))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, v) = app
        .put(
            &path,
            Some(&pi),
            json!({ "email": " Old.Teacher@Example.com " }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["assigned_email"], "old.teacher@example.com");
    assert_eq!(v["email"], Value::Null);
    assert_eq!(v["google_linked"], false);
    // The same Email cannot wait on two accounts.
    let (s, v) = app
        .put(
            &format!("/api/admin/accounts/{other_id}/google-email"),
            Some(&pi),
            json!({ "email": "OLD.teacher@example.com" }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");

    // Its first Google sign-in (any capitalisation) lands on the existing account.
    let before = teacher_count(&app).await;
    let (token, teacher) = app
        .google_login(&fake, "sub-old-1", "old.TEACHER@example.COM")
        .await;
    assert_eq!(teacher["id"], old_id);
    assert_eq!(teacher["research_id"], "T-OLD-1");
    assert_eq!(teacher["school_track"], "vocational");
    assert_eq!(teacher_count(&app).await, before, "no new account");
    assert_eq!(me(&app, &token).await, StatusCode::OK);
    assert_eq!(
        me(&app, &old_token).await,
        StatusCode::OK,
        "the invite session lives on"
    );

    let (_, accounts) = app.get("/api/admin/accounts", Some(&pi)).await;
    let row = account(&accounts, old_id);
    assert_eq!(row["google_linked"], true);
    assert_eq!(row["email"], "old.teacher@example.com");
    assert_eq!(row["assigned_email"], Value::Null);
    // Bound now: assigning again needs an unbind first; its Email cannot go elsewhere.
    let (s, _) = app
        .put(&path, Some(&pi), json!({ "email": "x@example.com" }))
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, _) = app
        .put(
            &format!("/api/admin/accounts/{other_id}/google-email"),
            Some(&pi),
            json!({ "email": "old.teacher@example.com" }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    // Signing in again: the same account.
    let (_, again) = app
        .google_login(&fake, "sub-old-1", "old.teacher@example.com")
        .await;
    assert_eq!(again["id"], old_id);
}

#[tokio::test]
async fn disabling_ends_sessions_and_blocks_sign_in_until_restored() {
    let (app, fake) = google_app!();
    let pi = app.pi_token().await;
    let (token, teacher) = app.google_teacher(&fake, "sub-d", "d@example.com").await;
    let id = teacher["id"].as_i64().unwrap();

    let path = format!("/api/admin/accounts/{id}/disabled");
    let (s, v) = app.put(&path, Some(&pi), json!({ "disabled": true })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["disabled"], true);
    assert_eq!(
        me(&app, &token).await,
        StatusCode::UNAUTHORIZED,
        "sessions end at once"
    );
    let called = app.google_sign_in(&fake, "sub-d", "d@example.com").await;
    assert_eq!(called.error().as_deref(), Some("disabled"));
    // A login ticket issued before the account was disabled no longer works either.
    let (s, v) = app
        .put(&path, Some(&pi), json!({ "disabled": false }))
        .await;
    assert_eq!((s, &v["disabled"]), (StatusCode::OK, &json!(false)));
    let ticket = app
        .google_sign_in(&fake, "sub-d", "d@example.com")
        .await
        .ticket
        .unwrap();
    app.put(&path, Some(&pi), json!({ "disabled": true })).await;
    let (s, _) = app.google_finish(Some(&ticket)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // Content stays.
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM teachers WHERE id = $1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(kept, 1);

    // The invite login of a disabled account is refused too.
    let (s, invite) = app
        .post(
            "/api/admin/invites",
            Some(&pi),
            json!({ "research_id": "T-DIS-1", "school_track": "general" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{invite}");
    let code = invite["code"].as_str().unwrap();
    let (invite_token, invite_teacher) = app.login(code).await;
    let invite_id = invite_teacher["id"].as_i64().unwrap();
    app.put(
        &format!("/api/admin/accounts/{invite_id}/disabled"),
        Some(&pi),
        json!({ "disabled": true }),
    )
    .await;
    assert_eq!(me(&app, &invite_token).await, StatusCode::UNAUTHORIZED);
    let (s, v) = app
        .post("/api/auth/login", None, json!({ "code": code }))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");

    // Restored: signs in again.
    app.put(&path, Some(&pi), json!({ "disabled": false }))
        .await;
    let (token, again) = app.google_login(&fake, "sub-d", "d@example.com").await;
    assert_eq!(again["id"], id);
    assert_eq!(me(&app, &token).await, StatusCode::OK);

    // Not one's own account.
    let pi_id = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    let (s, v) = app
        .put(
            &format!("/api/admin/accounts/{pi_id}/disabled"),
            Some(&pi),
            json!({ "disabled": true }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    let (s, _) = app
        .put(
            "/api/admin/accounts/999999/disabled",
            Some(&pi),
            json!({ "disabled": true }),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_disabled_pi_no_longer_counts_or_acts() {
    let (app, fake) = google_app!();
    let pi = app.pi_token().await;
    let (second, second_teacher) = app
        .google_teacher(&fake, "sub-pi2", "pi2@example.com")
        .await;
    let second_id = second_teacher["id"].as_i64().unwrap();
    app.patch(
        &format!("/api/admin/accounts/{second_id}"),
        Some(&pi),
        json!({ "role": "pi" }),
    )
    .await;
    let pi_id = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    // PI-001 disables the second PI; the second PI's sessions end, so it cannot act back.
    let (s, _) = app
        .put(
            &format!("/api/admin/accounts/{second_id}/disabled"),
            Some(&pi),
            json!({ "disabled": true }),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = app
        .put(
            &format!("/api/admin/accounts/{pi_id}/disabled"),
            Some(&second),
            json!({ "disabled": true }),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = app.get("/api/admin/accounts", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK, "PI-001 is still in");
}

#[tokio::test]
async fn unbinding_ends_sessions_and_makes_room_for_another_email() {
    let (app, fake) = google_app!();
    let pi = app.pi_token().await;
    let (token, teacher) = app.google_teacher(&fake, "sub-x", "x@example.com").await;
    let id = teacher["id"].as_i64().unwrap();

    let (s, v) = app
        .delete(&format!("/api/admin/accounts/{id}/google"), Some(&pi))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["google_linked"], false);
    assert_eq!(v["email"], Value::Null);
    assert_eq!(me(&app, &token).await, StatusCode::UNAUTHORIZED);
    let (hash, email): (Option<String>, Option<Vec<u8>>) = sqlx::query_as(
        "SELECT google_sub_hash, email_enc FROM identity_map WHERE research_id = $1",
    )
    .bind(teacher["research_id"].as_str().unwrap())
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(hash.is_none() && email.is_none());

    // The teacher's new Google account, assigned by the PI, now lands on the same account.
    let (s, v) = app
        .put(
            &format!("/api/admin/accounts/{id}/google-email"),
            Some(&pi),
            json!({ "email": "x.new@example.com" }),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, again) = app
        .google_login(&fake, "sub-x-new", "x.new@example.com")
        .await;
    assert_eq!(again["id"], id);

    // Not one's own.
    let pi_id = app.get("/api/me", Some(&pi)).await.1["id"]
        .as_i64()
        .unwrap();
    let (s, _) = app
        .delete(&format!("/api/admin/accounts/{pi_id}/google"), Some(&pi))
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
}

#[tokio::test]
async fn account_management_is_for_the_pi_and_so_are_emails() {
    let (app, fake) = google_app!();
    let (token, teacher) = app.google_teacher(&fake, "sub-m", "m@example.com").await;
    let id = teacher["id"].as_i64().unwrap();

    let (s, _) = app.get("/api/admin/accounts", Some(&token)).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app
        .put(
            &format!("/api/admin/accounts/{id}/google-email"),
            Some(&token),
            json!({ "email": "z@example.com" }),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app
        .delete(&format!("/api/admin/accounts/{id}/google"), Some(&token))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app
        .put(
            &format!("/api/admin/accounts/{id}/disabled"),
            Some(&token),
            json!({ "disabled": true }),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = app.get("/api/admin/accounts", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    let pi = app.pi_token().await;
    let (s, accounts) = app.get("/api/admin/accounts", Some(&pi)).await;
    assert_eq!(s, StatusCode::OK);
    let row = account(&accounts, id);
    assert_eq!(row["email"], "m@example.com");
    assert_eq!(row["google_linked"], true);
    assert_eq!(row["disabled"], false);
}

#[tokio::test]
async fn the_bootstrap_email_becomes_pi_001_while_there_is_none() {
    let fake = Arc::new(FakeGoogle::default());
    let Some(app) = TestApp::new(|c| {
        google::configure(c, &fake);
        c.admin_bootstrap_code = None;
        c.admin_bootstrap_email = Some("pi@example.com".into());
    })
    .await
    else {
        return;
    };
    // Straight in, no registration form, even with registration closed.
    sqlx::query("INSERT INTO app_settings (key, value) VALUES ('registration_open', 'false')")
        .execute(&app.db)
        .await
        .unwrap();
    let (token, teacher) = app.google_login(&fake, "sub-pi", "PI@Example.com").await;
    assert_eq!(teacher["research_id"], "PI-001");
    assert_eq!(teacher["role"], "pi");
    assert_eq!(teacher["school_track"], "general");
    let (s, _) = app.get("/api/admin/accounts", Some(&token)).await;
    assert_eq!(s, StatusCode::OK);
    let (_, again) = app.google_login(&fake, "sub-pi", "pi@example.com").await;
    assert_eq!(again["id"], teacher["id"]);

    // Once PI-001 exists the setting does nothing: another account with that Email is new.
    sqlx::query("DELETE FROM app_settings WHERE key = 'registration_open'")
        .execute(&app.db)
        .await
        .unwrap();
    let called = app
        .google_sign_in(&fake, "sub-pi-other", "pi@example.com")
        .await;
    let (s, v) = app.google_finish(called.ticket.as_deref()).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, json!({ "needs_registration": true }));
}

#[tokio::test]
async fn without_configuration_google_sign_in_is_off() {
    let app = test_app!();
    let (s, v) = app.get("/api/auth/config", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v, json!({ "google": false, "registration_open": true }));
    let started = app.google_start(Some("/dashboard")).await;
    assert_eq!(
        started.location,
        "/login?error=unavailable&next=%2Fdashboard"
    );
    assert!(started.cookie.is_empty());
    let pi = app.pi_token().await;
    let (_, id) = app.teacher_with_id("T-NOKEY", "general").await;
    let (s, v) = app
        .put(
            &format!("/api/admin/accounts/{id}/google-email"),
            Some(&pi),
            json!({ "email": "a@example.com" }),
        )
        .await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE, "{v}");
}
