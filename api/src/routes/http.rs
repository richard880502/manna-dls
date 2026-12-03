//! Shared pieces of the HTTP responses that hand out files (helpers only, no routes): private
//! bytes with ETag / 304 and the security headers, downloads, `Content-Disposition`, `Range` and
//! `If-None-Match`.

use std::future::Future;

use axum::body::Body;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
    ETAG, IF_NONE_MATCH, VARY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::response::Builder;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::error::{AppError, AppResult};
use crate::storage::ByteRange;
use crate::worksheet::images;
use crate::AppState;

/// The response can never run as a page of this site: the type comes from the server, sniffing
/// is off and a sandboxing CSP is set.
pub fn sandboxed(builder: Builder) -> Builder {
    builder
        .header(X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox")
}

/// A private file with a validator: 304 when `If-None-Match` names `etag`, otherwise 200 with
/// the bytes from `load` (which only runs then). `Vary: Authorization`, so a shared computer
/// never shows one account's file to the next.
pub async fn private_bytes<B: AsRef<[u8]> + Into<Body>>(
    request: &HeaderMap,
    content_type: &str,
    cache_control: String,
    etag: &str,
    load: impl Future<Output = AppResult<B>>,
) -> AppResult<Response> {
    let response = Response::builder()
        .header(CACHE_CONTROL, cache_control)
        .header(ETAG, etag)
        .header(VARY, "Authorization");
    let fresh = etag_matches(
        request.get(IF_NONE_MATCH).and_then(|v| v.to_str().ok()),
        etag,
    );
    if fresh {
        return response
            .status(StatusCode::NOT_MODIFIED)
            .body(Body::empty())
            .map_err(|e| AppError::Internal(e.into()));
    }
    let bytes = load.await?;
    sandboxed(response.status(StatusCode::OK))
        .header(CONTENT_TYPE, content_type)
        .header(CONTENT_LENGTH, bytes.as_ref().len())
        .body(bytes.into())
        .map_err(|e| AppError::Internal(e.into()))
}

/// How long a browser keeps a picture before asking again (`If-None-Match`). A picture never
/// changes: a new one has a new id.
const IMAGE_MAX_AGE_SECS: u32 = 3600;

/// A stored picture as a response (JPEG, ETag = its SHA-256, 304 on `If-None-Match`); the caller
/// has already checked who may read it.
pub async fn serve_image(
    state: &AppState,
    key: &str,
    sha: &str,
    headers: &HeaderMap,
) -> AppResult<Response> {
    image_response(
        state,
        key,
        sha,
        headers,
        format!("private, max-age={IMAGE_MAX_AGE_SECS}"),
    )
    .await
}

/// A picture of a community post: like [`serve_image`], but the browser asks again every time
/// (`no-cache`), because a post picture stops being readable as soon as its post is withdrawn or
/// hidden by the PI, or the owner removes it, and a cached copy must not outlive that. The ETag
/// keeps the question cheap (304, no bytes). The caller checks who may read it BEFORE this runs,
/// so a 304 only ever goes to someone who may still see the picture.
pub async fn serve_post_image(
    state: &AppState,
    key: &str,
    sha: &str,
    headers: &HeaderMap,
) -> AppResult<Response> {
    image_response(state, key, sha, headers, "private, no-cache".to_string()).await
}

async fn image_response(
    state: &AppState,
    key: &str,
    sha: &str,
    headers: &HeaderMap,
    cache_control: String,
) -> AppResult<Response> {
    private_bytes(
        headers,
        images::MIME,
        cache_control,
        &format!("\"{sha}\""),
        images::bytes_of(state, key),
    )
    .await
}

/// A generated file as a download named `name`.
pub fn download(name: &str, content_type: &str, bytes: Vec<u8>) -> Response {
    (
        [
            (CONTENT_TYPE, content_type.to_string()),
            (CONTENT_DISPOSITION, content_disposition("attachment", name)),
        ],
        bytes,
    )
        .into_response()
}

/// `filename*=UTF-8''…` (RFC 5987) plus an ASCII fallback that keeps the spaces.
pub fn content_disposition(disposition: &str, filename: &str) -> String {
    let ascii: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut encoded = String::new();
    for b in filename.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'~') {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("{disposition}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

/// Whether `If-None-Match` names this validator (or `*`).
pub fn etag_matches(header: Option<&str>, etag: &str) -> bool {
    header.is_some_and(|h| {
        h.split(',').any(|t| {
            let t = t.trim();
            t == "*" || t.strip_prefix("W/").unwrap_or(t) == etag
        })
    })
}

/// The requested range lies outside the file (HTTP 416).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsatisfiable;

/// `Range: bytes=a-b`, `a-` or `-n` for a file of `size` bytes. `Err` when it cannot be
/// satisfied; `Ok(None)` when there is no (usable single) range and the whole file is sent.
pub fn parse_range(header: Option<&str>, size: u64) -> Result<Option<ByteRange>, Unsatisfiable> {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Ok(None);
    };
    if spec.contains(',') {
        return Ok(None);
    }
    let Some((a, b)) = spec.split_once('-') else {
        return Err(Unsatisfiable);
    };
    let (a, b) = (a.trim(), b.trim());
    let range = if a.is_empty() {
        let n: u64 = b.parse().map_err(|_| Unsatisfiable)?;
        if n == 0 || size == 0 {
            return Err(Unsatisfiable);
        }
        ByteRange {
            start: size.saturating_sub(n),
            end: size - 1,
        }
    } else {
        let start: u64 = a.parse().map_err(|_| Unsatisfiable)?;
        let end = if b.is_empty() {
            size.saturating_sub(1)
        } else {
            b.parse::<u64>()
                .map_err(|_| Unsatisfiable)?
                .min(size.saturating_sub(1))
        };
        if start >= size || start > end {
            return Err(Unsatisfiable);
        }
        ByteRange { start, end }
    };
    Ok(Some(range))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let r = |h: &str| parse_range(Some(h), 1000);
        assert_eq!(parse_range(None, 1000), Ok(None));
        assert_eq!(r("bytes=0-99"), Ok(Some(ByteRange { start: 0, end: 99 })));
        assert_eq!(
            r("bytes=900-"),
            Ok(Some(ByteRange {
                start: 900,
                end: 999
            }))
        );
        assert_eq!(
            r("bytes=-100"),
            Ok(Some(ByteRange {
                start: 900,
                end: 999
            }))
        );
        assert_eq!(
            r("bytes=990-5000"),
            Ok(Some(ByteRange {
                start: 990,
                end: 999
            }))
        );
        assert_eq!(r("bytes=0-0"), Ok(Some(ByteRange { start: 0, end: 0 })));
        // Several ranges: the whole file is simpler than multipart/byteranges.
        assert_eq!(r("bytes=0-1,5-6"), Ok(None));
        assert_eq!(r("items=0-1"), Ok(None));
        for bad in [
            "bytes=1000-",
            "bytes=5-2",
            "bytes=abc-",
            "bytes=-0",
            "bytes=7",
        ] {
            assert_eq!(r(bad), Err(Unsatisfiable), "{bad}");
        }
        assert_eq!(parse_range(Some("bytes=0-"), 0), Err(Unsatisfiable));
    }

    #[test]
    fn download_names_survive_chinese_and_quotes() {
        let d = content_disposition("attachment", "第三課 閱讀~1.pdf");
        assert!(
            d.starts_with("attachment; filename=\"___ ___1.pdf\""),
            "{d}"
        );
        assert!(d.contains("filename*=UTF-8''%E7%AC%AC"), "{d}");
        assert!(d.contains("%E8%AA%B2%20%E9%96%B1%E8%AE%80~1.pdf"), "{d}");
        assert!(d.is_ascii());
    }

    #[test]
    fn if_none_match() {
        let tag = "\"ab12-w480\"";
        assert!(etag_matches(Some("\"ab12-w480\""), tag));
        assert!(etag_matches(Some("W/\"ab12-w480\""), tag));
        assert!(etag_matches(Some("\"x\", \"ab12-w480\""), tag));
        assert!(etag_matches(Some("*"), tag));
        assert!(!etag_matches(Some("\"ab12-w360\""), tag));
        assert!(!etag_matches(None, tag));
    }
}
