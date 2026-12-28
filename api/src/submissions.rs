//! A creating request is answered once: when the answer is lost on the way (Wi-Fi drops) and
//! the teacher presses again, the web sends the same `Idempotency-Key` and gets the first answer
//! instead of a second copy. Done as a middleware so that no handler has to know.

use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::extract::{MatchedPath, Request, State};
use axum::http::{header, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sqlx::PgPool;
use tokio::time::{sleep, Instant};
use tracing::Instrument;

use crate::error::{AppError, AppResult};
use crate::AppState;

const HEADER: &str = "idempotency-key";

/// How long a repeat waits for the first one, and how often it looks.
const WAIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(250);

/// The routes it applies to. Other POSTs are safe to repeat, or their answer must not be
/// stored (the phone pairing code).
const ONCE: &[&str] = &[
    // 備課
    "/units",
    "/classes",
    "/classes/{id}/units",
    "/units/{id}/lessons",
    "/units/{id}/worksheets",
    "/lessons/{id}/versions",
    "/lessons/{id}/runs",
    "/prep-sessions",
    "/prep-sessions/{id}/turns",
    "/prep-sessions/{id}/images",
    "/worksheets/{id}/prep-session",
    "/draft-reviews",
    "/draft-reviews/{id}/versions",
    "/draft-reviews/{id}/convert",
    "/me/memories",
    // 學習單
    "/worksheets",
    "/worksheets/{id}/differentiate",
    "/worksheets/{id}/word-extras",
    "/worksheets/{id}/comments",
    "/worksheets/{id}/snapshots",
    "/worksheets/{id}/save-as-lesson",
    "/worksheets/{id}/blocks/{block_id}/undo",
    "/worksheets/{id}/blocks/{block_id}/pictures",
    "/worksheets/{id}/blocks/{block_id}/pictures/upload",
    "/worksheets/{id}/image-slots/{slot_id}/upload",
    "/worksheet-templates",
    "/worksheet-templates/{id}/copy",
    // 教材
    "/materials",
    "/materials/upload",
    "/materials/{id}/annotations",
    // 社群
    "/community/worksheets/{id}/remix",
    "/community/worksheets/{id}/template",
    "/community/compose",
    "/community/resources",
    "/community/resources/{id}/images",
    "/worksheets/{id}/share/images",
    "/community/teachers/{key}/report",
    "/community/worksheets/{id}/report",
    "/community/resources/{id}/report",
    // 後台
    "/admin/library",
    "/admin/library/templates",
    "/admin/announcements",
    "/admin/research-statements",
    "/admin/prompts",
    "/admin/core-examples",
    "/admin/blind-test/rounds",
];

/// One teacher's submission: the row in `submissions`.
struct Submission {
    db: PgPool,
    teacher_id: i64,
    path: String,
    key: String,
}

pub async fn answer_once(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let Some((key, token)) = submitted(&request) else {
        return next.run(request).await;
    };
    let Some(key) = key else {
        return AppError::bad_request("送出編號的格式不正確。").into_response();
    };
    let teacher = match crate::auth::authenticate(&state.db, &token).await {
        Ok(teacher) => teacher,
        Err(e) => return e.into_response(),
    };
    let submission = Submission {
        db: state.db,
        teacher_id: teacher.id(),
        // The router is nested, so this is the real path without `/api`: ids in it count.
        path: request.uri().path().to_string(),
        key,
    };
    // Its own task: a dropped connection drops this future, but the work is still finished and
    // its answer stored for the retry.
    let task = tokio::spawn(once(submission, request, next).in_current_span());
    match task.await {
        Ok(answer) => answer.into_response(),
        Err(e) => internal("submission task failed", e).into_response(),
    }
}

/// The key and the session token of a request this applies to; the key is `None` when it is
/// badly formed.
fn submitted(request: &Request) -> Option<(Option<String>, String)> {
    if request.method() != Method::POST {
        return None;
    }
    let pattern = request.extensions().get::<MatchedPath>()?.as_str();
    if !ONCE.contains(&pattern.strip_prefix("/api")?) {
        return None;
    }
    let key = request.headers().get(HEADER)?;
    let token = crate::auth::bearer_token(request.headers())?;
    let key = key
        .to_str()
        .ok()
        .filter(|k| (1..=100).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_graphic()));
    Some((key.map(str::to_string), token))
}

/// Does the work, or waits for and repeats the answer of whoever is doing it.
async fn once(submission: Submission, request: Request, next: Next) -> AppResult<Response> {
    let swept = sqlx::query("DELETE FROM submissions WHERE started_at < now() - interval '1 day'")
        .execute(&submission.db)
        .await;
    // Tidying up is not her problem: the next submission sweeps again.
    if let Err(e) = swept {
        tracing::warn!(error = %e, "could not sweep old submissions");
    }
    let deadline = Instant::now() + WAIT;
    loop {
        if submission.claim().await? {
            return submission.run(request, next).await;
        }
        match submission.stored().await? {
            // The first one failed and was forgotten: claim again.
            None => {}
            Some((Some(status), body)) => return replay(status, body.unwrap_or_default()),
            Some((None, _)) if Instant::now() < deadline => sleep(POLL).await,
            Some((None, _)) => {
                return Err(AppError::Unavailable(
                    "剛才送出的還在處理中，請過一會兒再試一次。".into(),
                ))
            }
        }
    }
}

impl Submission {
    /// Whether this request does the work: it is the first one, or the first one died with its
    /// server (unfinished for more than two minutes).
    async fn claim(&self) -> sqlx::Result<bool> {
        let claimed = sqlx::query(
            "INSERT INTO submissions (teacher_id, path, key) VALUES ($1, $2, $3)
             ON CONFLICT (teacher_id, path, key) DO UPDATE SET started_at = now()
              WHERE submissions.status IS NULL
                AND submissions.started_at < now() - interval '2 minutes'
             RETURNING TRUE",
        )
        .bind(self.teacher_id)
        .bind(&self.path)
        .bind(&self.key)
        .fetch_optional(&self.db)
        .await?;
        Ok(claimed.is_some())
    }

    async fn stored(&self) -> sqlx::Result<Option<(Option<i16>, Option<Vec<u8>>)>> {
        sqlx::query_as::<_, (Option<i16>, Option<Vec<u8>>)>(
            "SELECT status, body FROM submissions
              WHERE teacher_id = $1 AND path = $2 AND key = $3",
        )
        .bind(self.teacher_id)
        .bind(&self.path)
        .bind(&self.key)
        .fetch_optional(&self.db)
        .await
    }

    /// Runs the handler and keeps a successful answer. Anything else is forgotten, so that she
    /// can correct it and try again.
    async fn run(&self, request: Request, next: Next) -> AppResult<Response> {
        // Its own task: a panic in the handler is an error here, not a claim never finished.
        match tokio::spawn(next.run(request).in_current_span()).await {
            Ok(response) if response.status().is_success() => self.keep(response).await,
            Ok(response) => {
                self.forget().await;
                Ok(response)
            }
            Err(e) => {
                self.forget().await;
                Err(internal("handler task failed", e))
            }
        }
    }

    async fn keep(&self, response: Response) -> AppResult<Response> {
        let (parts, body) = response.into_parts();
        let bytes = match to_bytes(body, usize::MAX).await {
            Ok(bytes) => bytes,
            Err(e) => {
                self.forget().await;
                return Err(internal("reading the answer failed", e));
            }
        };
        let stored = sqlx::query(
            "UPDATE submissions SET status = $4, body = $5
              WHERE teacher_id = $1 AND path = $2 AND key = $3",
        )
        .bind(self.teacher_id)
        .bind(&self.path)
        .bind(&self.key)
        .bind(parts.status.as_u16() as i16)
        .bind(bytes.as_ref())
        .execute(&self.db)
        .await;
        // The work is done either way, so she still gets her answer.
        if let Err(e) = stored {
            tracing::error!(error = %e, "could not store a submission's answer");
        }
        Ok(Response::from_parts(parts, Body::from(bytes)))
    }

    async fn forget(&self) {
        let deleted =
            sqlx::query("DELETE FROM submissions WHERE teacher_id = $1 AND path = $2 AND key = $3")
                .bind(self.teacher_id)
                .bind(&self.path)
                .bind(&self.key)
                .execute(&self.db)
                .await;
        if let Err(e) = deleted {
            tracing::error!(error = %e, "could not forget a failed submission");
        }
    }
}

fn replay(status: i16, body: Vec<u8>) -> AppResult<Response> {
    let status = StatusCode::from_u16(status as u16)
        .map_err(|e| internal("stored status is not a status", e))?;
    Ok((status, [(header::CONTENT_TYPE, "application/json")], body).into_response())
}

fn internal(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::Internal(anyhow::anyhow!("{what}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::ONCE;

    /// Every listed route exists, and no route that creates something is left out of the list.
    #[test]
    fn every_creating_route_is_answered_once() {
        let routes = include_str!("routes/mod.rs");
        for pattern in ONCE {
            assert!(
                routes.contains(&format!("\"{pattern}\"")),
                "{pattern} is in ONCE but not a route"
            );
        }
        let creates = [
            "create", "add_", "copy", "upload", "remix", "compose", "convert",
        ];
        // Their names look like creating: the answer of one holds the pairing code, the other
        // only looks something up.
        let exceptions = ["create_pairing", "compose_availability"];
        let mut checked = 0;
        for piece in routes.split(".route(") {
            let Some(pattern) = piece.split('"').nth(1) else {
                continue;
            };
            for (at, _) in piece.match_indices("post(") {
                // Not the end of a longer name.
                if piece[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let path: String = piece[at + "post(".len()..]
                    .trim_start()
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
                    .collect();
                let name = path.rsplit("::").next().unwrap_or_default();
                if exceptions.contains(&name) || !creates.iter().any(|p| name.starts_with(p)) {
                    continue;
                }
                checked += 1;
                assert!(
                    ONCE.contains(&pattern),
                    "POST {pattern} ({path}) creates something: add it to ONCE"
                );
            }
        }
        assert!(checked > 0, "no creating route was read from routes/mod.rs");
    }
}
