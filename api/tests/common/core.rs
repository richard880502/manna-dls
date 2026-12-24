//! Set-up for tests that need a pre-teaching CoRe.

use axum::http::StatusCode;
use serde_json::{json, Value};

use super::TestApp;

/// One answered cell of a CoRe draft, written by the teacher.
pub fn filled(answer: &str) -> Value {
    json!({ "answer": answer, "status": "filled", "content_source": "self" })
}

impl TestApp {
    /// Saves a CoRe draft with one focus (200); `answers` are (question, answer). Returns the
    /// focus id.
    pub async fn save_focus(
        &self,
        token: &str,
        unit: i64,
        big_idea: &str,
        answers: &[(&str, &str)],
    ) -> i64 {
        let responses: serde_json::Map<String, Value> = answers
            .iter()
            .map(|(q, a)| (q.to_string(), filled(a)))
            .collect();
        let (s, v) = self
            .put(
                &format!("/api/units/{unit}/core/draft"),
                Some(token),
                json!({ "focuses": [{ "position": 1, "big_idea": big_idea, "responses": responses }] }),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v["focuses"][0]["id"].as_i64().unwrap()
    }

    /// A new unit whose CoRe has one focus with these answers and is completed; returns the
    /// unit id.
    pub async fn completed_core_unit(
        &self,
        token: &str,
        title: &str,
        big_idea: &str,
        answers: &[(&str, &str)],
    ) -> i64 {
        let unit = self.create_unit(token, title).await;
        self.save_focus(token, unit, big_idea, answers).await;
        let (s, v) = self
            .post(
                &format!("/api/units/{unit}/core/complete"),
                Some(token),
                json!({}),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        unit
    }
}
