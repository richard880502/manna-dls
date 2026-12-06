//! API error type. Every error leaves the server as
//! `{ "error": { "code": "...", "message": "給人看的中文訊息" } }` (docs/API.md).

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    /// A dependency this request needs is not there (file storage not configured or down).
    #[error("unavailable: {0}")]
    Unavailable(String),
    #[error("internal: {0:#}")]
    Internal(#[from] anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::BadRequest(msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }

    /// What the teacher may read; `None` for an internal error, whose detail stays in the log.
    pub fn user_message(&self) -> Option<&str> {
        match self {
            Self::BadRequest(m)
            | Self::Unauthorized(m)
            | Self::Forbidden(m)
            | Self::NotFound(m)
            | Self::Conflict(m)
            | Self::Unavailable(m) => Some(m),
            Self::Internal(_) => None,
        }
    }

    /// [`Self::user_message`] as a value, the error itself back when it is internal.
    pub fn into_user_message(self) -> Result<String, Self> {
        match self.user_message() {
            Some(m) => Ok(m.to_string()),
            None => Err(self),
        }
    }

    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::Unauthorized(_) => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::Forbidden(_) => (StatusCode::FORBIDDEN, "forbidden"),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Self::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            Self::Unavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        Self::Internal(anyhow::Error::new(e))
    }
}

impl From<JsonRejection> for AppError {
    fn from(r: JsonRejection) -> Self {
        Self::BadRequest(format!("請求內容格式不正確：{}", r.body_text()))
    }
}

impl From<PathRejection> for AppError {
    fn from(r: PathRejection) -> Self {
        Self::BadRequest(format!("網址參數不正確：{}", r.body_text()))
    }
}

impl From<QueryRejection> for AppError {
    fn from(r: QueryRejection) -> Self {
        Self::BadRequest(format!("查詢參數不正確：{}", r.body_text()))
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        let message = match self.user_message() {
            Some(m) => m.to_string(),
            None => {
                tracing::error!(error = %self, "internal error");
                "伺服器發生錯誤，請稍後再試。".to_string()
            }
        };
        (
            status,
            Json(json!({ "error": { "code": code, "message": message } })),
        )
            .into_response()
    }
}

/// `axum::Json` whose rejection uses the API error format. The escape `\u0000` is removed from the
/// body first, because PostgreSQL cannot store the NUL character.
pub struct ApiJson<T>(pub T);

impl<S: Send + Sync, T: serde::de::DeserializeOwned> axum::extract::FromRequest<S> for ApiJson<T> {
    type Rejection = AppError;

    async fn from_request(req: axum::extract::Request, state: &S) -> Result<Self, AppError> {
        let (parts, body) = req.into_parts();
        let body_req = axum::extract::Request::from_parts(parts.clone(), body);
        let bytes = axum::body::Bytes::from_request(body_req, state)
            .await
            .map_err(|r| AppError::bad_request(format!("請求內容格式不正確：{}", r.body_text())))?;
        let cleaned = strip_nul_escapes(&bytes);
        let body = match cleaned {
            std::borrow::Cow::Borrowed(_) => axum::body::Body::from(bytes),
            std::borrow::Cow::Owned(owned) => axum::body::Body::from(owned),
        };
        let req = axum::extract::Request::from_parts(parts, body);
        let axum::Json(value) = axum::Json::<T>::from_request(req, state).await?;
        Ok(Self(value))
    }
}

/// Removes every JSON escape `\u0000` (the six bytes `\`, `u`, `0`, `0`, `0`, `0`) from a request
/// body and nothing else: PostgreSQL cannot store the NUL character. Escapes are respected, so an
/// escaped backslash followed by the literal text `u0000` is kept as it is. A body without the
/// sequence is returned borrowed, so ordinary requests are not copied.
fn strip_nul_escapes(body: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if !body.windows(6).any(|w| w == b"\\u0000") {
        return std::borrow::Cow::Borrowed(body);
    }
    let mut out = Vec::with_capacity(body.len());
    let mut i = 0;
    while i < body.len() {
        if body[i] == b'\\' {
            if body[i + 1..].starts_with(b"u0000") {
                i += 6;
                continue;
            }
            out.push(b'\\');
            if let Some(&next) = body.get(i + 1) {
                out.push(next);
            }
            i += 2;
            continue;
        }
        out.push(body[i]);
        i += 1;
    }
    std::borrow::Cow::Owned(out)
}

/// `axum::extract::Path` whose rejection uses the API error format.
#[derive(axum::extract::FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(AppError))]
pub struct ApiPath<T>(pub T);

/// `axum::extract::Query` whose rejection uses the API error format.
#[derive(axum::extract::FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(AppError))]
pub struct ApiQuery<T>(pub T);

/// A JSON body that may be left out: an empty (or whitespace-only) body means `T::default()`.
pub struct ApiJsonOrDefault<T>(pub T);

impl<S: Send + Sync, T: serde::de::DeserializeOwned + Default> axum::extract::FromRequest<S>
    for ApiJsonOrDefault<T>
{
    type Rejection = AppError;

    async fn from_request(req: axum::extract::Request, state: &S) -> Result<Self, AppError> {
        let body = axum::body::Bytes::from_request(req, state)
            .await
            .map_err(|e| AppError::bad_request(format!("請求內容格式不正確：{e}")))?;
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(Self(T::default()));
        }
        serde_json::from_slice(&strip_nul_escapes(&body))
            .map(Self)
            .map_err(|e| AppError::bad_request(format!("請求內容格式不正確：{e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::strip_nul_escapes;

    #[test]
    fn nul_escapes_are_removed() {
        assert_eq!(
            strip_nul_escapes(br#"{"text":"a\u0000b\u0000"}"#).as_ref(),
            br#"{"text":"ab"}"#
        );
        assert_eq!(
            strip_nul_escapes(br#"{"a":"\u00001"}"#).as_ref(),
            br#"{"a":"1"}"#
        );
        assert_eq!(strip_nul_escapes(br#"\\\u0000"#).as_ref(), br#"\\"#);
        assert_eq!(strip_nul_escapes(br#""\u0000\u0000""#).as_ref(), br#""""#);
        assert_eq!(strip_nul_escapes(br#"\u0000"#).as_ref(), b"");
    }

    #[test]
    fn an_escaped_backslash_is_kept() {
        let body = br#"{"text":"keep \\u0000 literal"}"#;
        assert_eq!(strip_nul_escapes(body).as_ref(), body);
    }

    #[test]
    fn a_plain_body_is_not_copied() {
        assert!(matches!(
            strip_nul_escapes(br#"{"text":"plain"}"#),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn a_lone_backslash_does_not_panic() {
        assert_eq!(strip_nul_escapes(b"\\u0000\\").as_ref(), b"\\");
    }
}
