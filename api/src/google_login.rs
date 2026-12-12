//! Google sign-in and open registration (issue #267, docs/API.md「Google 登入」).
//!
//! Everything happens on the server; the web app ends up with the same bearer session as
//! before, so no other endpoint changes:
//!
//! 1. `GET /api/auth/google/start?next=` puts state, nonce and the PKCE verifier in a signed
//!    10-minute cookie and redirects to Google.
//! 2. `GET /api/auth/google/callback` checks the state, trades the code (client secret + PKCE)
//!    for an ID token, checks `iss`, `aud`, `exp`, `nonce` and `email_verified`, and finds the
//!    account by `sub` ([`find_account`]). It leaves a one-time ticket in an HttpOnly cookie and
//!    redirects to the web app's `/login/google?next=`.
//! 3. `POST /api/auth/google/finish` turns a login ticket into `{ token, teacher }`, or answers
//!    `{ needs_registration: true }` for a registration ticket.
//! 4. `POST /api/auth/google/register` creates the account (`T-{year}-{nnn}`) and signs it in.
//!
//! Failures go back to `/login?error=<code>`: the URL carries only that code, never the Google
//! code, a token or an Email, and neither does the log.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use axum::extract::{Query, State};
use axum::http::header::{CACHE_CONTROL, LOCATION, REFERRER_POLICY, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::auth::{self, LoginResponse, Teacher, BOOTSTRAP_RESEARCH_ID};
use crate::error::{ApiJson, AppError, AppResult};
use crate::identity::{self, IdentityKey};
use crate::AppState;

pub const STATE_COOKIE: &str = "manna_google_state";
pub const TICKET_COOKIE: &str = "manna_google_ticket";
const STATE_COOKIE_PATH: &str = "/api/auth/google";
const TICKET_COOKIE_PATH: &str = "/api/auth/google/";
pub const STATE_MINUTES: i64 = 10;
pub const LOGIN_TICKET_MINUTES: i64 = 2;
pub const REGISTER_TICKET_MINUTES: i64 = 30;

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];
const SIGNING_LABEL: &str = "manna google sign-in state cookie v1";

/// The Google side of the configuration (`GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`,
/// `GOOGLE_REDIRECT_URI`). Only present when all three are set; then `IDENTITY_KEY` is too.
#[derive(Clone)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    /// The code → ID token trade; tests swap in [`FakeGoogle`].
    pub exchange: std::sync::Arc<dyn TokenExchange>,
}

impl std::fmt::Debug for GoogleConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleConfig")
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
}

impl GoogleConfig {
    pub fn new(client_id: String, client_secret: String, redirect_uri: String) -> Self {
        Self {
            client_id,
            client_secret,
            redirect_uri,
            exchange: std::sync::Arc::new(GoogleTokenEndpoint::new(TOKEN_URL)),
        }
    }
}

// ---------------------------------------------------------------- the code → ID token trade

/// What the callback sends to the token endpoint.
pub struct ExchangeRequest<'a> {
    pub code: &'a str,
    pub code_verifier: &'a str,
    pub client_id: &'a str,
    pub client_secret: &'a str,
    pub redirect_uri: &'a str,
}

/// The ID token's claims that matter here. The token comes straight from Google's token
/// endpoint over TLS, authenticated with the client secret, so its signature need not be
/// checked again (OpenID Connect Core §3.1.3.7); the claims themselves are checked in
/// [`verify_claims`].
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct IdClaims {
    pub iss: String,
    pub aud: Audience,
    pub exp: i64,
    pub sub: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub email_verified: Option<Verified>,
    #[serde(default)]
    pub nonce: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Audience {
    One(String),
    Many(Vec<String>),
}

impl Audience {
    fn contains(&self, client_id: &str) -> bool {
        match self {
            Self::One(aud) => aud == client_id,
            Self::Many(auds) => auds.iter().any(|aud| aud == client_id),
        }
    }
}

/// `email_verified` is a boolean in Google's ID tokens; older ones wrote it as a string.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Verified {
    Bool(bool),
    Text(String),
}

impl Verified {
    fn is_true(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Text(s) => s == "true",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExchangeError {
    /// Google could not be reached or answered 5xx.
    #[error("Google token endpoint unreachable: {0}")]
    Unreachable(String),
    /// Google refused the code (expired, used, wrong verifier or client).
    #[error("Google refused the authorization code (HTTP {0})")]
    Refused(u16),
    /// The answer had no readable ID token.
    #[error("Google's answer had no readable ID token")]
    BadToken,
}

#[async_trait]
pub trait TokenExchange: Send + Sync {
    async fn exchange(&self, request: &ExchangeRequest<'_>) -> Result<IdClaims, ExchangeError>;
}

/// The real token endpoint.
pub struct GoogleTokenEndpoint {
    http: reqwest::Client,
    url: String,
}

impl GoogleTokenEndpoint {
    pub fn new(url: &str) -> Self {
        Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .expect("HTTP client"),
            url: url.to_string(),
        }
    }
}

#[derive(Deserialize)]
struct TokenAnswer {
    id_token: Option<String>,
}

#[async_trait]
impl TokenExchange for GoogleTokenEndpoint {
    async fn exchange(&self, request: &ExchangeRequest<'_>) -> Result<IdClaims, ExchangeError> {
        let response = self
            .http
            .post(&self.url)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", request.code),
                ("code_verifier", request.code_verifier),
                ("client_id", request.client_id),
                ("client_secret", request.client_secret),
                ("redirect_uri", request.redirect_uri),
            ])
            .send()
            .await
            // without_url: the error text stays free of anything the request carried
            .map_err(|e| ExchangeError::Unreachable(e.without_url().to_string()))?;
        let status = response.status();
        if status.is_server_error() {
            return Err(ExchangeError::Unreachable(format!(
                "HTTP {}",
                status.as_u16()
            )));
        }
        if !status.is_success() {
            return Err(ExchangeError::Refused(status.as_u16()));
        }
        let answer: TokenAnswer = response.json().await.map_err(|_| ExchangeError::BadToken)?;
        decode_id_token(&answer.id_token.ok_or(ExchangeError::BadToken)?)
    }
}

/// The payload of a JWT, unverified (see [`IdClaims`] for why that is enough here).
pub fn decode_id_token(token: &str) -> Result<IdClaims, ExchangeError> {
    let payload = token.split('.').nth(1).ok_or(ExchangeError::BadToken)?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .map_err(|_| ExchangeError::BadToken)?;
    serde_json::from_slice(&bytes).map_err(|_| ExchangeError::BadToken)
}

/// Test stand-in for Google: each code a test registers answers once with the given claims.
#[derive(Default)]
pub struct FakeGoogle {
    codes: Mutex<HashMap<String, IdClaims>>,
    /// Requests seen, as `(code, code_verifier, redirect_uri)`.
    pub seen: Mutex<Vec<(String, String, String)>>,
}

impl FakeGoogle {
    pub fn add(&self, code: &str, claims: IdClaims) {
        self.codes.lock().unwrap().insert(code.to_string(), claims);
    }
}

#[async_trait]
impl TokenExchange for FakeGoogle {
    async fn exchange(&self, request: &ExchangeRequest<'_>) -> Result<IdClaims, ExchangeError> {
        self.seen.lock().unwrap().push((
            request.code.to_string(),
            request.code_verifier.to_string(),
            request.redirect_uri.to_string(),
        ));
        match request.code {
            "unreachable" => Err(ExchangeError::Unreachable("fake".into())),
            code => self
                .codes
                .lock()
                .unwrap()
                .remove(code)
                .ok_or(ExchangeError::Refused(400)),
        }
    }
}

// ---------------------------------------------------------------- failures

/// Why the callback sends the browser back to the login page (`/login?error=<code>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Google sign-in is not configured.
    Unavailable,
    /// The teacher pressed cancel at Google.
    Cancelled,
    /// Missing, expired or mismatched state (an old tab, a forged link).
    State,
    /// Google could not be reached.
    GoogleDown,
    /// Google refused the code, or the ID token failed a check.
    Token,
    /// Google has not verified this Email.
    Unverified,
    /// The account is disabled.
    Disabled,
    /// A new Google account while registration is closed.
    RegistrationClosed,
    /// Anything else (the detail is in the log).
    Server,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Cancelled => "cancelled",
            Self::State => "state",
            Self::GoogleDown => "google_unavailable",
            Self::Token => "token",
            Self::Unverified => "email_unverified",
            Self::Disabled => "disabled",
            Self::RegistrationClosed => "registration_closed",
            Self::Server => "server",
        }
    }
}

impl From<sqlx::Error> for Failure {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!(%error, "Google sign-in: database error");
        Self::Server
    }
}

// ---------------------------------------------------------------- small pieces

fn random_hex() -> String {
    auth::new_token()
}

/// 43 characters of base64url (RFC 7636 §4.1: 43 to 128).
fn new_code_verifier() -> String {
    let mut buf = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

fn code_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Only a path on this site: `/` then not `/` or `\` (both make a link to another host), no
/// control characters. Anything else is the home page.
pub fn safe_next(raw: Option<&str>) -> String {
    match raw {
        Some(next)
            if next.starts_with('/')
                && !next.starts_with("//")
                && !next.contains('\\')
                && !next.chars().any(char::is_control)
                && next.len() <= 1024 =>
        {
            next.to_string()
        }
        _ => "/".to_string(),
    }
}

fn path_with_query(path: &str, pairs: &[(&str, &str)]) -> String {
    let mut url = reqwest::Url::parse("http://manna.invalid").expect("static URL");
    url.set_path(path);
    url.query_pairs_mut().extend_pairs(pairs);
    format!("{}?{}", url.path(), url.query().unwrap_or_default())
}

fn cookie(name: &str, value: &str, path: &str, max_age_secs: i64) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{name}={value}; Max-Age={max_age_secs}; Path={path}; HttpOnly; Secure; SameSite=Lax"
    ))
    .expect("cookie values are base64url or hex")
}

fn clear_cookie(name: &str, path: &str) -> HeaderValue {
    cookie(name, "", path, 0)
}

/// A cookie's value from the request's `Cookie` header(s).
pub fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, value)| *key == name && !value.is_empty())
        .map(|(_, value)| value.to_string())
}

/// What the state cookie carries between start and callback.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Pending {
    state: String,
    nonce: String,
    verifier: String,
    next: String,
    /// Unix seconds.
    exp: i64,
}

fn sign(key: &[u8; 32], payload: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes a key of any size");
    mac.update(payload.as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

fn seal_pending(key: &[u8; 32], pending: &Pending) -> String {
    let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(pending).expect("serializable"));
    let signature = sign(key, &payload);
    format!("{payload}.{signature}")
}

fn open_pending(key: &[u8; 32], value: &str, now: i64) -> Option<Pending> {
    let (payload, signature) = value.split_once('.')?;
    if !same(&sign(key, payload), signature) {
        return None;
    }
    let pending: Pending = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
    (pending.exp > now).then_some(pending)
}

/// The account a signed-in Google user is: `(sub, email)` once every check passed.
pub fn verify_claims(
    claims: &IdClaims,
    client_id: &str,
    nonce: &str,
    now: i64,
) -> Result<(String, String), Failure> {
    let token_ok = ISSUERS.contains(&claims.iss.as_str())
        && claims.aud.contains(client_id)
        && claims.exp > now
        && claims.nonce.as_deref().is_some_and(|n| same(n, nonce))
        && !claims.sub.is_empty();
    if !token_ok {
        return Err(Failure::Token);
    }
    let email = claims
        .email
        .as_deref()
        .map(identity::normalize_email)
        .filter(|e| !e.is_empty());
    match (
        email,
        claims
            .email_verified
            .as_ref()
            .is_some_and(Verified::is_true),
    ) {
        (Some(email), true) => Ok((claims.sub.clone(), email)),
        _ => Err(Failure::Unverified),
    }
}

/// The key the state cookie is signed with, when Google sign-in is configured.
fn signing_key(state: &AppState) -> Option<([u8; 32], &GoogleConfig, &IdentityKey)> {
    let google = state.config.google.as_ref()?;
    let key = state.config.identity_key.as_ref()?;
    Some((key.derive(SIGNING_LABEL), google, key))
}

fn redirect(location: &str, mut headers: HeaderMap) -> Response {
    headers.insert(
        LOCATION,
        HeaderValue::from_str(location).expect("an encoded path"),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    (StatusCode::SEE_OTHER, headers).into_response()
}

fn to_login(failure: Failure, next: &str, headers: HeaderMap) -> Response {
    let mut pairs = vec![("error", failure.code())];
    if next != "/" {
        pairs.push(("next", next));
    }
    redirect(&path_with_query("/login", &pairs), headers)
}

// ---------------------------------------------------------------- endpoints

/// `GET /api/auth/config` (no sign-in): what the login page should offer.
pub async fn config(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({
        "google": signing_key(&state).is_some(),
        "registration_open": crate::settings::registration_open(&state.db).await?,
    })))
}

/// `GET /api/auth/google/start?next=`: to Google, with the state cookie set.
pub async fn start(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let next = safe_next(query.get("next").map(String::as_str));
    let Some((key, google, _)) = signing_key(&state) else {
        return to_login(Failure::Unavailable, &next, HeaderMap::new());
    };
    let pending = Pending {
        state: random_hex(),
        nonce: random_hex(),
        verifier: new_code_verifier(),
        next,
        exp: chrono::Utc::now().timestamp() + STATE_MINUTES * 60,
    };
    let mut url = reqwest::Url::parse(AUTH_URL).expect("static URL");
    url.query_pairs_mut()
        .append_pair("client_id", &google.client_id)
        .append_pair("redirect_uri", &google.redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", "openid email")
        .append_pair("state", &pending.state)
        .append_pair("nonce", &pending.nonce)
        .append_pair("code_challenge", &code_challenge(&pending.verifier))
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");
    let mut headers = HeaderMap::new();
    headers.insert(
        SET_COOKIE,
        cookie(
            STATE_COOKIE,
            &seal_pending(&key, &pending),
            STATE_COOKIE_PATH,
            STATE_MINUTES * 60,
        ),
    );
    redirect(url.as_str(), headers)
}

/// A ticket the callback leaves for finish / register.
enum Ticket {
    Login(i64),
    Register {
        sub_hash: String,
        email_enc: Vec<u8>,
    },
}

/// `GET /api/auth/google/callback`: Google's redirect back.
pub async fn callback(
    State(state): State<AppState>,
    request_headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    // The state cookie is single-use whatever happens next.
    let mut headers = HeaderMap::new();
    headers.append(SET_COOKIE, clear_cookie(STATE_COOKIE, STATE_COOKIE_PATH));
    let Some((key, google, identity_key)) = signing_key(&state) else {
        return to_login(Failure::Unavailable, "/", headers);
    };
    let now = chrono::Utc::now().timestamp();
    let Some(pending) = read_cookie(&request_headers, STATE_COOKIE)
        .and_then(|value| open_pending(&key, &value, now))
    else {
        let failure = match query.get("error").map(String::as_str) {
            Some("access_denied") => Failure::Cancelled,
            _ => Failure::State,
        };
        return to_login(failure, "/", headers);
    };
    let next = pending.next.clone();
    match sign_in(&state, google, identity_key, &pending, &query, now).await {
        Ok(ticket) => {
            let (kind, minutes) = match &ticket {
                Ticket::Login(_) => ("login", LOGIN_TICKET_MINUTES),
                Ticket::Register { .. } => ("register", REGISTER_TICKET_MINUTES),
            };
            match issue_ticket(&state.db, &ticket, minutes).await {
                Ok(value) => {
                    headers.append(
                        SET_COOKIE,
                        cookie(TICKET_COOKIE, &value, TICKET_COOKIE_PATH, minutes * 60),
                    );
                    tracing::info!(kind, "Google sign-in: ticket issued");
                    redirect(
                        &path_with_query("/login/google", &[("next", &next)]),
                        headers,
                    )
                }
                Err(error) => to_login(Failure::from(error), &next, headers),
            }
        }
        Err(failure) => {
            tracing::info!(reason = failure.code(), "Google sign-in refused");
            to_login(failure, &next, headers)
        }
    }
}

/// From Google's answer to a ticket: the state, the code trade, the claims, the account.
async fn sign_in(
    state: &AppState,
    google: &GoogleConfig,
    identity_key: &IdentityKey,
    pending: &Pending,
    query: &HashMap<String, String>,
    now: i64,
) -> Result<Ticket, Failure> {
    match query.get("error").map(String::as_str) {
        Some("access_denied") => return Err(Failure::Cancelled),
        Some(_) => return Err(Failure::GoogleDown),
        None => {}
    }
    let state_ok = query.get("state").is_some_and(|s| same(s, &pending.state));
    let code = query.get("code").filter(|c| !c.is_empty());
    let (true, Some(code)) = (state_ok, code) else {
        return Err(Failure::State);
    };
    let claims = google
        .exchange
        .exchange(&ExchangeRequest {
            code,
            code_verifier: &pending.verifier,
            client_id: &google.client_id,
            client_secret: &google.client_secret,
            redirect_uri: &google.redirect_uri,
        })
        .await
        .map_err(|error| {
            tracing::warn!(%error, "Google sign-in: code exchange failed");
            match error {
                ExchangeError::Unreachable(_) => Failure::GoogleDown,
                ExchangeError::Refused(_) | ExchangeError::BadToken => Failure::Token,
            }
        })?;
    let (sub, email) = verify_claims(&claims, &google.client_id, &pending.nonce, now)?;
    find_account(state, identity_key, &sub, &email).await
}

#[derive(sqlx::FromRow)]
struct Bound {
    id: i64,
    research_id: String,
    unusable: bool,
    email_enc: Option<Vec<u8>>,
}

/// The account for a verified Google user, in this order (docs/API.md「找帳號」):
/// 1. the account its `sub` is bound to (refused when disabled);
/// 2. an account the PI assigned this Email to, not bound yet: bound now;
/// 3. `ADMIN_BOOTSTRAP_EMAIL` while there is no `PI-001`: `PI-001` is created now;
/// 4. registration open: a registration ticket; closed: refused.
async fn find_account(
    state: &AppState,
    key: &IdentityKey,
    sub: &str,
    email: &str,
) -> Result<Ticket, Failure> {
    let db = &state.db;
    // Google accounts are looked up by the SHA-256 hex digest of their sub.
    let sub_hash = crate::auth::sha256_hex(sub);

    let bound: Option<Bound> = sqlx::query_as(
        "SELECT t.id, t.research_id,
                (t.disabled_at IS NOT NULL OR t.deleted_at IS NOT NULL) AS unusable, i.email_enc
           FROM identity_map i JOIN teachers t ON t.research_id = i.research_id
          WHERE i.google_sub_hash = $1",
    )
    .bind(&sub_hash)
    .fetch_optional(db)
    .await?;
    if let Some(bound) = bound {
        if bound.unusable {
            return Err(Failure::Disabled);
        }
        // Keep the Email Google has now (also re-seals it after a key change).
        let current = bound.email_enc.as_deref().and_then(|e| key.decrypt(e));
        if current.as_deref() != Some(email) {
            sqlx::query(
                "UPDATE identity_map SET email_enc = $2, updated_at = now() WHERE research_id = $1",
            )
            .bind(&bound.research_id)
            .bind(key.encrypt(email))
            .execute(db)
            .await?;
        }
        return Ok(Ticket::Login(bound.id));
    }

    // Few rows (only assignments nobody has used yet): decrypting each is fine.
    let assigned: Vec<(String, Vec<u8>, bool)> = sqlx::query_as(
        "SELECT i.research_id, i.assigned_email_enc, t.disabled_at IS NOT NULL
           FROM identity_map i JOIN teachers t ON t.research_id = i.research_id
          WHERE i.assigned_email_enc IS NOT NULL AND i.google_sub_hash IS NULL
            AND t.deleted_at IS NULL",
    )
    .fetch_all(db)
    .await?;
    let found = assigned
        .into_iter()
        .find(|(_, enc, _)| key.decrypt(enc).as_deref() == Some(email));
    if let Some((research_id, _, disabled)) = found {
        if disabled {
            return Err(Failure::Disabled);
        }
        let id: Option<i64> = sqlx::query_scalar(
            "WITH bound AS (
               UPDATE identity_map
                  SET google_sub_hash = $2, email_enc = $3, assigned_email_enc = NULL,
                      updated_at = now()
                WHERE research_id = $1 AND google_sub_hash IS NULL
                RETURNING research_id)
             SELECT t.id FROM teachers t JOIN bound b ON b.research_id = t.research_id",
        )
        .bind(&research_id)
        .bind(&sub_hash)
        .bind(key.encrypt(email))
        .fetch_optional(db)
        .await?;
        if let Some(id) = id {
            tracing::info!(
                account_id = id,
                "Google account bound to an assigned account"
            );
            return Ok(Ticket::Login(id));
        }
    }

    let bootstrap = state
        .config
        .admin_bootstrap_email
        .as_deref()
        .map(identity::normalize_email);
    if bootstrap.as_deref() == Some(email) {
        if let Some(id) = create_bootstrap_pi(db, key, &sub_hash, email).await? {
            tracing::info!(
                account_id = id,
                "created {BOOTSTRAP_RESEARCH_ID} from ADMIN_BOOTSTRAP_EMAIL"
            );
            return Ok(Ticket::Login(id));
        }
    }

    if crate::settings::registration_open(db).await? {
        Ok(Ticket::Register {
            sub_hash,
            email_enc: key.encrypt(email),
        })
    } else {
        Err(Failure::RegistrationClosed)
    }
}

/// `PI-001` (pi, general) for the bootstrap Email, unless any `PI-001` row exists already.
async fn create_bootstrap_pi(
    db: &PgPool,
    key: &IdentityKey,
    sub_hash: &str,
    email: &str,
) -> sqlx::Result<Option<i64>> {
    let mut tx = db.begin().await?;
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO teachers (research_id, school_track, role) VALUES ($1, 'general', 'pi')
         ON CONFLICT (research_id) DO NOTHING RETURNING id",
    )
    .bind(BOOTSTRAP_RESEARCH_ID)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(id) = id else {
        return Ok(None);
    };
    sqlx::query(
        "INSERT INTO identity_map (research_id, google_sub_hash, email_enc) VALUES ($1, $2, $3)",
    )
    .bind(BOOTSTRAP_RESEARCH_ID)
    .bind(sub_hash)
    .bind(key.encrypt(email))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(id))
}

/// Stores the ticket's hash and returns the ticket. Old tickets are swept on the way.
async fn issue_ticket(db: &PgPool, ticket: &Ticket, minutes: i64) -> sqlx::Result<String> {
    sqlx::query("DELETE FROM login_tickets WHERE expires_at < now() - interval '1 day'")
        .execute(db)
        .await?;
    let value = auth::new_token();
    let (kind, teacher_id, sub_hash, email_enc) = match ticket {
        Ticket::Login(id) => ("login", Some(*id), None, None),
        Ticket::Register {
            sub_hash,
            email_enc,
        } => (
            "register",
            None,
            Some(sub_hash.as_str()),
            Some(email_enc.as_slice()),
        ),
    };
    sqlx::query(
        "INSERT INTO login_tickets (token_hash, kind, teacher_id, google_sub_hash, email_enc,
                                    expires_at)
         VALUES ($1, $2, $3, $4, $5, now() + make_interval(mins => $6))",
    )
    .bind(auth::sha256_hex(&value))
    .bind(kind)
    .bind(teacher_id)
    .bind(sub_hash)
    .bind(email_enc)
    .bind(minutes as i32)
    .execute(db)
    .await?;
    Ok(value)
}

const TICKET_GONE: &str = "登入已逾時或已使用過，請重新用 Google 登入。";

fn ticket_gone() -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(SET_COOKIE, clear_cookie(TICKET_COOKIE, TICKET_COOKIE_PATH));
    (headers, AppError::Unauthorized(TICKET_GONE.into())).into_response()
}

fn signed_in(response: LoginResponse) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(SET_COOKIE, clear_cookie(TICKET_COOKIE, TICKET_COOKIE_PATH));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    (headers, Json(response)).into_response()
}

/// `POST /api/auth/google/finish`: a login ticket → `{ token, teacher }`; a registration ticket
/// → `{ needs_registration: true }` (the ticket stays for `/register`).
pub async fn finish(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    let Some(value) = read_cookie(&headers, TICKET_COOKIE) else {
        return Ok(ticket_gone());
    };
    let hash = auth::sha256_hex(&value);
    let kind: Option<String> = sqlx::query_scalar(
        "SELECT kind FROM login_tickets
          WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now()",
    )
    .bind(&hash)
    .fetch_optional(&state.db)
    .await?;
    match kind.as_deref() {
        Some("register") => {
            let mut headers = HeaderMap::new();
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            Ok((headers, Json(json!({ "needs_registration": true }))).into_response())
        }
        Some("login") => {
            let mut tx = state.db.begin().await?;
            let teacher_id: Option<i64> = sqlx::query_scalar(
                "UPDATE login_tickets SET used_at = now()
                  WHERE token_hash = $1 AND kind = 'login' AND used_at IS NULL
                    AND expires_at > now()
                  RETURNING teacher_id",
            )
            .bind(&hash)
            .fetch_optional(&mut *tx)
            .await?
            .flatten();
            let Some(teacher_id) = teacher_id else {
                return Ok(ticket_gone());
            };
            let teacher: Option<Teacher> = sqlx::query_as(&format!(
                "SELECT {} FROM teachers
                  WHERE id = $1 AND deleted_at IS NULL AND disabled_at IS NULL",
                auth::TEACHER_COLUMNS
            ))
            .bind(teacher_id)
            .fetch_optional(&mut *tx)
            .await?;
            let Some(teacher) = teacher else {
                tx.commit().await?;
                return Err(AppError::Forbidden(auth::DISABLED.into()));
            };
            let token = auth::create_session(&mut *tx, teacher.id).await?;
            tx.commit().await?;
            Ok(signed_in(LoginResponse::new(token, teacher)))
        }
        _ => Ok(ticket_gone()),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    #[serde(default)]
    pub school_track: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    /// 公開名稱, the name she shares under; optional.
    #[serde(default)]
    pub public_name: Option<String>,
}

/// `POST /api/auth/google/register { school_track, display_name?, public_name? }` with a registration ticket:
/// the account is created only here, in one transaction with its session.
pub async fn register(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(req): ApiJson<RegisterRequest>,
) -> AppResult<Response> {
    // Checked before the ticket is touched: a mistake in the form keeps the ticket.
    let track = req
        .school_track
        .as_deref()
        .filter(|t| auth::valid_track(t))
        .ok_or_else(|| AppError::bad_request("請選擇學校類型：一般、技職或綜高。"))?
        .to_string();
    let display_name = crate::home::clean_display_name(req.display_name.as_deref())?;
    let public_name = crate::home::clean_public_name(req.public_name.as_deref())?;
    let Some(value) = read_cookie(&headers, TICKET_COOKIE) else {
        return Ok(ticket_gone());
    };

    let mut tx = state.db.begin().await?;
    let claimed: Option<(String, Vec<u8>)> = sqlx::query_as(
        "UPDATE login_tickets SET used_at = now()
          WHERE token_hash = $1 AND kind = 'register' AND used_at IS NULL AND expires_at > now()
          RETURNING google_sub_hash, email_enc",
    )
    .bind(auth::sha256_hex(&value))
    .fetch_optional(&mut *tx)
    .await?;
    let Some((sub_hash, email_enc)) = claimed else {
        return Ok(ticket_gone());
    };
    // Returning before commit rolls the claim back: the ticket stays usable.
    if !crate::settings::registration_open(&state.db).await? {
        return Err(AppError::Forbidden(REGISTRATION_CLOSED.into()));
    }
    // One registration at a time, so two at once never get the same number; the same lock also
    // makes a second tab of the same Google account see the first one's account.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('teachers.research_id'))")
        .execute(&mut *tx)
        .await?;
    let taken: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM identity_map WHERE google_sub_hash = $1)")
            .bind(&sub_hash)
            .fetch_one(&mut *tx)
            .await?;
    if taken {
        return Err(AppError::Conflict(
            "這個 Google 帳戶已經有帳號了，請重新用 Google 登入。".into(),
        ));
    }
    let research_id = next_research_id(&mut tx).await?;
    let teacher: Teacher = sqlx::query_as(&format!(
        "INSERT INTO teachers (research_id, school_track, role, display_name, public_name)
         VALUES ($1, $2, 'teacher', $3, $4) RETURNING {}",
        auth::TEACHER_COLUMNS
    ))
    .bind(&research_id)
    .bind(&track)
    .bind(&display_name)
    .bind(&public_name)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO identity_map (research_id, google_sub_hash, email_enc) VALUES ($1, $2, $3)",
    )
    .bind(&research_id)
    .bind(&sub_hash)
    .bind(&email_enc)
    .execute(&mut *tx)
    .await?;
    let token = auth::create_session(&mut *tx, teacher.id).await?;
    tx.commit().await?;
    tracing::info!(account_id = teacher.id, "account registered with Google");
    Ok(signed_in(LoginResponse::new(token, teacher)))
}

pub const REGISTRATION_CLOSED: &str = "目前不開放註冊，請聯絡計畫團隊。";

/// `T-{year}-{nnn}`: this year's (Taiwan time) largest number plus one, three digits at least.
/// The caller holds the registration lock.
async fn next_research_id(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> sqlx::Result<String> {
    let year: i32 =
        sqlx::query_scalar("SELECT EXTRACT(YEAR FROM now() AT TIME ZONE 'Asia/Taipei')::int")
            .fetch_one(&mut **tx)
            .await?;
    let prefix = format!("T-{year}-");
    let largest: Option<i32> = sqlx::query_scalar(
        "SELECT max(substring(research_id FROM length($1) + 1)::int) FROM teachers
          WHERE starts_with(research_id, $1)
            AND substring(research_id FROM length($1) + 1) ~ '^[0-9]{1,9}$'",
    )
    .bind(&prefix)
    .fetch_one(&mut **tx)
    .await?;
    Ok(format!("{prefix}{:03}", largest.unwrap_or(0) + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims() -> IdClaims {
        IdClaims {
            iss: "https://accounts.google.com".into(),
            aud: Audience::One("client".into()),
            exp: 2_000,
            sub: "sub-1".into(),
            email: Some("Lin@Example.com".into()),
            email_verified: Some(Verified::Bool(true)),
            nonce: Some("n".into()),
        }
    }

    #[test]
    fn claims_are_checked() {
        assert_eq!(
            verify_claims(&claims(), "client", "n", 1_000),
            Ok(("sub-1".into(), "lin@example.com".into()))
        );
        let check = |c: IdClaims| verify_claims(&c, "client", "n", 1_000);
        assert_eq!(
            check(IdClaims {
                iss: "https://evil.example".into(),
                ..claims()
            }),
            Err(Failure::Token)
        );
        assert_eq!(
            check(IdClaims {
                aud: Audience::One("other".into()),
                ..claims()
            }),
            Err(Failure::Token)
        );
        assert!(check(IdClaims {
            aud: Audience::Many(vec!["x".into(), "client".into()]),
            ..claims()
        })
        .is_ok());
        assert_eq!(
            check(IdClaims {
                exp: 999,
                ..claims()
            }),
            Err(Failure::Token)
        );
        assert_eq!(
            check(IdClaims {
                nonce: Some("m".into()),
                ..claims()
            }),
            Err(Failure::Token)
        );
        assert_eq!(
            check(IdClaims {
                nonce: None,
                ..claims()
            }),
            Err(Failure::Token)
        );
        assert_eq!(
            check(IdClaims {
                sub: String::new(),
                ..claims()
            }),
            Err(Failure::Token)
        );
        assert_eq!(
            check(IdClaims {
                email_verified: Some(Verified::Bool(false)),
                ..claims()
            }),
            Err(Failure::Unverified)
        );
        assert_eq!(
            check(IdClaims {
                email_verified: None,
                ..claims()
            }),
            Err(Failure::Unverified)
        );
        assert_eq!(
            check(IdClaims {
                email: None,
                ..claims()
            }),
            Err(Failure::Unverified)
        );
        assert!(check(IdClaims {
            email_verified: Some(Verified::Text("true".into())),
            ..claims()
        })
        .is_ok());
        assert!(check(IdClaims {
            iss: "accounts.google.com".into(),
            ..claims()
        })
        .is_ok());
    }

    #[test]
    fn id_token_payloads_decode() {
        let payload = URL_SAFE_NO_PAD.encode(
            br#"{"iss":"https://accounts.google.com","aud":"c","exp":5,"sub":"s","email":"a@b.c","email_verified":true,"nonce":"n","name":"ignored"}"#,
        );
        let claims = decode_id_token(&format!("header.{payload}.signature")).unwrap();
        assert_eq!(claims.sub, "s");
        assert_eq!(claims.email.as_deref(), Some("a@b.c"));
        assert!(decode_id_token("not-a-jwt").is_err());
        assert!(decode_id_token("a.!!!.c").is_err());
    }

    #[test]
    fn next_stays_on_this_site() {
        assert_eq!(safe_next(Some("/dashboard")), "/dashboard");
        assert_eq!(
            safe_next(Some("/units/3?tab=core#x")),
            "/units/3?tab=core#x"
        );
        for bad in [
            None,
            Some(""),
            Some("dashboard"),
            Some("//evil.example"),
            Some("/\\evil.example"),
            Some("https://evil.example/"),
            Some("/a\nb"),
        ] {
            assert_eq!(safe_next(bad), "/", "{bad:?}");
        }
        assert_eq!(safe_next(Some(&format!("/{}", "a".repeat(2000)))), "/");
    }

    #[test]
    fn the_state_cookie_is_signed_and_expires() {
        let key = [3u8; 32];
        let pending = Pending {
            state: "s".into(),
            nonce: "n".into(),
            verifier: "v".into(),
            next: "/x".into(),
            exp: 100,
        };
        let sealed = seal_pending(&key, &pending);
        assert_eq!(open_pending(&key, &sealed, 99), Some(pending));
        assert_eq!(open_pending(&key, &sealed, 100), None, "expired");
        assert_eq!(open_pending(&[4u8; 32], &sealed, 99), None, "other key");
        let (payload, signature) = sealed.split_once('.').unwrap();
        let forged = URL_SAFE_NO_PAD
            .encode(br#"{"state":"s","nonce":"n","verifier":"v","next":"//evil","exp":100}"#);
        assert_eq!(
            open_pending(&key, &format!("{forged}.{signature}"), 99),
            None
        );
        assert_eq!(open_pending(&key, payload, 99), None);
    }

    #[test]
    fn pkce_challenge_is_s256() {
        // RFC 7636 appendix B
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let verifier = new_code_verifier();
        assert_eq!(verifier.len(), 43);
    }

    #[test]
    fn cookies_are_read_from_any_cookie_header() {
        let mut headers = HeaderMap::new();
        headers.append("cookie", "a=1; manna_google_ticket=abc".parse().unwrap());
        headers.append("cookie", "b=2".parse().unwrap());
        assert_eq!(read_cookie(&headers, TICKET_COOKIE).as_deref(), Some("abc"));
        assert_eq!(read_cookie(&headers, "b").as_deref(), Some("2"));
        assert_eq!(read_cookie(&headers, "c"), None);
        let set = cookie(TICKET_COOKIE, "abc", TICKET_COOKIE_PATH, 120);
        assert_eq!(
            set.to_str().unwrap(),
            "manna_google_ticket=abc; Max-Age=120; Path=/api/auth/google/; HttpOnly; Secure; SameSite=Lax"
        );
    }

    #[test]
    fn redirect_paths_are_encoded() {
        assert_eq!(
            path_with_query("/login/google", &[("next", "/units/3?tab=a&b=c")]),
            "/login/google?next=%2Funits%2F3%3Ftab%3Da%26b%3Dc"
        );
    }
}
