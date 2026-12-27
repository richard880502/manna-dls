//! Google sign-in in tests: a [`FakeGoogle`] instead of Google's token endpoint, and the browser's
//! part of the redirect dance (cookies, Location headers).

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use manna_api::config::Config;
use manna_api::google_login::{Audience, FakeGoogle, GoogleConfig, IdClaims, Verified};
use manna_api::identity::IdentityKey;
use serde_json::{json, Value};

use super::{RawResponse, TestApp};

pub const CLIENT_ID: &str = "test-client.apps.googleusercontent.com";
pub const REDIRECT_URI: &str = "https://manna.test/api/auth/google/callback";
pub const KEY: [u8; 32] = [7; 32];
pub const TERMS_VERSION: &str = "2026-12-28";

/// The least a registration has to say.
pub fn registration() -> Value {
    json!({ "school_track": "general", "terms_version": TERMS_VERSION })
}

pub fn key() -> IdentityKey {
    IdentityKey::from_bytes(KEY)
}

/// Turns Google sign-in on with `fake` answering for Google.
pub fn configure(config: &mut Config, fake: &Arc<FakeGoogle>) {
    let mut google = GoogleConfig::new(CLIENT_ID.into(), "test-secret".into(), REDIRECT_URI.into());
    google.exchange = fake.clone();
    config.google = Some(google);
    config.identity_key = Some(key());
}

/// Claims Google would sign for this account after the `nonce` the server asked for.
pub fn claims(sub: &str, email: &str, nonce: &str) -> IdClaims {
    IdClaims {
        iss: "https://accounts.google.com".into(),
        aud: Audience::One(CLIENT_ID.into()),
        exp: chrono::Utc::now().timestamp() + 3600,
        sub: sub.into(),
        email: Some(email.into()),
        email_verified: Some(Verified::Bool(true)),
        nonce: Some(nonce.into()),
    }
}

/// The value a response sets for cookie `name` (`Some("")` when it clears it).
pub fn set_cookie(response: &RawResponse, name: &str) -> Option<String> {
    response
        .headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|v| {
            let first = v.split(';').next()?;
            let (key, value) = first.split_once('=')?;
            (key == name).then(|| value.to_string())
        })
}

/// The whole `Set-Cookie` line for cookie `name`.
pub fn set_cookie_line(response: &RawResponse, name: &str) -> String {
    response
        .headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with(&format!("{name}=")))
        .unwrap_or_default()
        .to_string()
}

pub fn query_param(location: &str, name: &str) -> Option<String> {
    let url = reqwest::Url::parse(&format!("http://x{location}"))
        .or_else(|_| reqwest::Url::parse(location))
        .ok()?;
    url.query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

/// Where `/api/auth/google/start` sent the browser, and the state cookie it set.
pub struct Started {
    pub location: String,
    pub state: String,
    pub nonce: String,
    pub cookie: String,
    pub response: RawResponse,
}

/// The callback's redirect and the ticket cookie it left (if any).
pub struct Called {
    pub location: String,
    pub ticket: Option<String>,
    pub response: RawResponse,
}

impl Called {
    pub fn error(&self) -> Option<String> {
        self.location
            .starts_with("/login?")
            .then(|| query_param(&self.location, "error"))
            .flatten()
    }
}

impl TestApp {
    pub async fn google_start(&self, next: Option<&str>) -> Started {
        let path = match next {
            Some(next) => format!("/api/auth/google/start?next={}", url_encode(next)),
            None => "/api/auth/google/start".to_string(),
        };
        let response = self.send_raw(Method::GET, &path, &[], Vec::new()).await;
        assert_eq!(response.status, StatusCode::SEE_OTHER);
        let location = response.header("location").to_string();
        Started {
            state: query_param(&location, "state").unwrap_or_default(),
            nonce: query_param(&location, "nonce").unwrap_or_default(),
            cookie: set_cookie(&response, "manna_google_state").unwrap_or_default(),
            location,
            response,
        }
    }

    /// Google's redirect back with `query` (e.g. `state=…&code=…`), sending `cookie` as the
    /// state cookie.
    pub async fn google_callback_raw(&self, query: &str, cookie: Option<&str>) -> Called {
        let cookie_header = cookie.map(|c| format!("manna_google_state={c}"));
        let headers: Vec<(&str, &str)> = cookie_header
            .as_deref()
            .map(|c| vec![("cookie", c)])
            .unwrap_or_default();
        let response = self
            .send_raw(
                Method::GET,
                &format!("/api/auth/google/callback?{query}"),
                &headers,
                Vec::new(),
            )
            .await;
        assert_eq!(response.status, StatusCode::SEE_OTHER);
        Called {
            location: response.header("location").to_string(),
            ticket: set_cookie(&response, "manna_google_ticket").filter(|t| !t.is_empty()),
            response,
        }
    }

    /// Google sends the browser back with `code` after a normal start.
    pub async fn google_callback(&self, started: &Started, code: &str) -> Called {
        self.google_callback_raw(
            &format!("state={}&code={}", started.state, url_encode(code)),
            Some(&started.cookie),
        )
        .await
    }

    pub async fn google_finish(&self, ticket: Option<&str>) -> (StatusCode, Value) {
        self.ticket_post("/api/auth/google/finish", ticket, json!({}))
            .await
    }

    pub async fn google_register(&self, ticket: Option<&str>, body: Value) -> (StatusCode, Value) {
        self.ticket_post("/api/auth/google/register", ticket, body)
            .await
    }

    async fn ticket_post(
        &self,
        path: &str,
        ticket: Option<&str>,
        body: Value,
    ) -> (StatusCode, Value) {
        let cookie = ticket.map(|t| format!("manna_google_ticket={t}"));
        let mut headers = vec![("content-type", "application/json")];
        if let Some(cookie) = cookie.as_deref() {
            headers.push(("cookie", cookie));
        }
        let response = self
            .send_raw(Method::POST, path, &headers, body.to_string().into_bytes())
            .await;
        let value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, value)
    }

    /// Start → Google says `sub`/`email` → callback. The ticket cookie, if any.
    pub async fn google_sign_in(&self, fake: &FakeGoogle, sub: &str, email: &str) -> Called {
        let started = self.google_start(None).await;
        let code = format!("code-{}", manna_api::auth::new_token());
        fake.add(&code, claims(sub, email, &started.nonce));
        self.google_callback(&started, &code).await
    }

    /// A Google account that registers (general) and is signed in: its token and teacher.
    pub async fn google_teacher(
        &self,
        fake: &FakeGoogle,
        sub: &str,
        email: &str,
    ) -> (String, Value) {
        let called = self.google_sign_in(fake, sub, email).await;
        let ticket = called.ticket.expect("a ticket");
        let (status, body) = self.google_finish(Some(&ticket)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body, json!({ "needs_registration": true }));
        let (status, body) = self.google_register(Some(&ticket), registration()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        (
            body["token"].as_str().unwrap().to_string(),
            body["teacher"].clone(),
        )
    }

    /// An existing account signs in with Google: its token and teacher.
    pub async fn google_login(&self, fake: &FakeGoogle, sub: &str, email: &str) -> (String, Value) {
        let called = self.google_sign_in(fake, sub, email).await;
        let ticket = called
            .ticket
            .unwrap_or_else(|| panic!("no ticket, sent to {}", called.location));
        let (status, body) = self.google_finish(Some(&ticket)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        (
            body["token"].as_str().expect("a token").to_string(),
            body["teacher"].clone(),
        )
    }
}

pub fn url_encode(value: &str) -> String {
    let mut url = reqwest::Url::parse("http://x/").unwrap();
    url.query_pairs_mut().append_pair("v", value);
    url.query().unwrap().trim_start_matches("v=").to_string()
}
