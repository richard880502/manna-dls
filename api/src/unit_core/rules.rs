//! The rules of a CoRe cell and of a saved draft: what a request may hold, and what a cell stores.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use super::questions;
use crate::error::{AppError, AppResult};

const MAX_FOCUSES: usize = 3;

#[derive(Debug, Deserialize)]
pub struct DraftRequest {
    pub focuses: Vec<DraftFocus>,
}

#[derive(Debug, Deserialize)]
pub struct DraftFocus {
    pub id: Option<i64>,
    pub position: i32,
    #[serde(default)]
    pub big_idea: String,
    #[serde(default)]
    pub responses: HashMap<String, DraftResponse>,
}

fn default_source() -> String {
    "self".into()
}

#[derive(Debug, Deserialize)]
pub struct DraftResponse {
    #[serde(default)]
    pub answer: String,
    pub status: String,
    #[serde(default = "default_source")]
    pub content_source: String,
}

fn valid_status(s: &str) -> bool {
    matches!(s, "filled" | "blank" | "no_idea")
}

fn valid_content_source(s: &str) -> bool {
    matches!(
        s,
        "self" | "self_after_ai" | "modified_ai_example" | "adopted_ai_example"
    )
}

/// Normalizes a saved cell: 「目前沒有想法」 is a status only and stores no answer text
/// (spec §4.1); otherwise the status follows the text (empty → blank, else filled).
pub(crate) fn normalize_cell(answer: &str, status: &str) -> (String, &'static str) {
    if status == "no_idea" {
        (String::new(), "no_idea")
    } else if answer.trim().is_empty() {
        (String::new(), "blank")
    } else {
        (answer.to_string(), "filled")
    }
}

pub(crate) fn validate_draft(req: &DraftRequest) -> AppResult<()> {
    if req.focuses.len() > MAX_FOCUSES {
        return Err(AppError::bad_request("每個單元最多 3 個重要概念。"));
    }
    let mut ids = HashSet::new();
    for f in &req.focuses {
        if let Some(id) = f.id {
            if !ids.insert(id) {
                return Err(AppError::bad_request("同一個重要概念出現了兩次。"));
            }
        }
        for (qid, r) in &f.responses {
            if questions::find(qid).is_none() {
                return Err(AppError::bad_request(format!("題號 {qid} 不正確。")));
            }
            if !valid_status(&r.status) {
                return Err(AppError::bad_request(format!("{qid} 的狀態值不正確。")));
            }
            if !valid_content_source(&r.content_source) {
                return Err(AppError::bad_request(format!("{qid} 的內容來源不正確。")));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_idea_stores_no_text_and_status_follows_text() {
        assert_eq!(
            normalize_cell("something", "no_idea"),
            (String::new(), "no_idea")
        );
        assert_eq!(normalize_cell("  ", "filled"), (String::new(), "blank"));
        assert_eq!(
            normalize_cell("答案", "blank"),
            ("答案".to_string(), "filled")
        );
    }
}
