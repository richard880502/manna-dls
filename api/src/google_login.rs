//! The Google side of sign-in (issue #267): the configuration, the code → ID token trade
//! (client secret + PKCE), the ID token's claims and their checks, and the failures the login
//! page is sent back with. The endpoints that use them are in `routes::google_login`.

use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::auth;
use crate::identity;

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];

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
    pub email: Option<String>,
    pub email_verified: Option<Verified>,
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

pub(crate) fn random_hex() -> String {
    auth::new_token()
}

/// 43 characters of base64url (RFC 7636 §4.1: 43 to 128).
pub(crate) fn new_code_verifier() -> String {
    let mut buf = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

pub(crate) fn code_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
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
    fn pkce_challenge_is_s256() {
        // RFC 7636 appendix B
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let verifier = new_code_verifier();
        assert_eq!(verifier.len(), 43);
    }
}
