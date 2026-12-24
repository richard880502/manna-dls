use std::time::Duration;

use axum::http::StatusCode;
use serde_json::{json, Value};
use tokio::time::{sleep_until, timeout_at, Instant};

use super::TestApp;

const DEADLINE: Duration = Duration::from_secs(60);
const INTERVAL: Duration = Duration::from_millis(25);

impl TestApp {
    /// Wait for a job to reach the requested state without hiding HTTP errors.
    pub async fn poll_until(
        &self,
        path: &str,
        token: &str,
        done: impl Fn(&Value) -> bool,
        what: &str,
    ) -> Value {
        let deadline = Instant::now() + DEADLINE;
        let mut last = Value::Null;
        while Instant::now() < deadline {
            let Ok((status, body)) = timeout_at(deadline, self.get(path, Some(token))).await else {
                break;
            };
            assert_eq!(status, StatusCode::OK, "{what}: GET {path}: {body}");
            if done(&body) {
                return body;
            }
            last = body;
            sleep_until((Instant::now() + INTERVAL).min(deadline)).await;
        }
        panic!("timed out waiting for {what}: GET {path}; last response: {last}");
    }

    /// Starts generation of a worksheet (202) and returns the response.
    pub async fn start_generate(&self, token: &str, id: i64) -> Value {
        let (s, v) = self
            .post(
                &format!("/api/worksheets/{id}/generate"),
                Some(token),
                json!({}),
            )
            .await;
        assert_eq!(s, StatusCode::ACCEPTED, "{v}");
        v
    }

    /// Starts generation of a worksheet and waits for its jobs to finish.
    pub async fn generate_and_wait(&self, token: &str, id: i64) -> Value {
        self.start_generate(token, id).await;
        self.wait_worksheet(token, id).await
    }

    /// Regenerates one block (202), waits for the jobs and returns the worksheet.
    pub async fn regenerate_block(&self, token: &str, id: i64, block: &str) -> Value {
        let (s, v) = self
            .post(
                &format!("/api/worksheets/{id}/blocks/{block}/regenerate"),
                Some(token),
                json!({}),
            )
            .await;
        assert_eq!(s, StatusCode::ACCEPTED, "{v}");
        self.wait_worksheet(token, id).await
    }

    /// Takes back the last change of one block (200) and returns the worksheet.
    pub async fn undo_block(&self, token: &str, id: i64, block: &str) -> Value {
        let (s, v) = self
            .post(
                &format!("/api/worksheets/{id}/blocks/{block}/undo"),
                Some(token),
                json!({}),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v
    }

    /// Makes the other two versions (202), waits for the jobs and returns the worksheet.
    pub async fn differentiate(&self, token: &str, id: i64) -> Value {
        let (s, v) = self
            .post(
                &format!("/api/worksheets/{id}/differentiate"),
                Some(token),
                json!({}),
            )
            .await;
        assert_eq!(s, StatusCode::ACCEPTED, "{v}");
        self.wait_worksheet(token, id).await
    }

    pub async fn wait_session(&self, token: &str, id: i64) -> Value {
        self.poll_until(
            &format!("/api/prep-sessions/{id}"),
            token,
            |v| v["running"] == false,
            "prep session",
        )
        .await
    }

    /// Sends a turn (202), waits for it and returns the session.
    pub async fn add_turn(&self, token: &str, session: i64, body: Value) -> Value {
        let (s, v) = self
            .post(
                &format!("/api/prep-sessions/{session}/turns"),
                Some(token),
                body,
            )
            .await;
        assert_eq!(s, StatusCode::ACCEPTED, "{v}");
        self.wait_session(token, session).await
    }

    pub async fn wait_worksheet_jobs(&self, token: &str, id: i64) -> Value {
        self.poll_until(
            &format!("/api/worksheets/{id}/jobs"),
            token,
            |v| v["running"] == false,
            "worksheet jobs",
        )
        .await
    }

    pub async fn wait_worksheet(&self, token: &str, id: i64) -> Value {
        self.wait_worksheet_jobs(token, id).await;
        let (status, state) = self
            .get(&format!("/api/worksheets/{id}"), Some(token))
            .await;
        assert_eq!(status, StatusCode::OK, "finished worksheet {id}: {state}");
        state
    }

    pub async fn wait_images(&self, token: &str, id: i64) -> Value {
        self.poll_until(
            &format!("/api/worksheets/{id}/images"),
            token,
            |v| {
                !v["slots"]
                    .as_array()
                    .expect("worksheet image slots")
                    .iter()
                    .any(|slot| matches!(slot["status"].as_str(), Some("queued" | "running")))
            },
            "worksheet pictures",
        )
        .await
    }

    pub async fn wait_template(&self, token: &str, id: i64) -> Value {
        self.poll_until(
            &format!("/api/worksheet-templates/{id}"),
            token,
            |v| matches!(v["status"].as_str(), Some("ready" | "failed")),
            "template extraction",
        )
        .await
    }

    pub async fn wait_sop_job(&self, token: &str, id: i64) -> Value {
        self.poll_until(
            &format!("/api/sop-jobs/{id}"),
            token,
            |v| v["status"] == "done",
            "SOP job",
        )
        .await
    }
}
