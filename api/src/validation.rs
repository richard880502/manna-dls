//! Length and id checks shared by the request and document validators. The messages are what a
//! teacher reads, so their wording lives here once.

use std::collections::HashSet;

use crate::error::{AppError, AppResult};

/// Upper bound for a free-text field of a document (an SOP field, a worksheet text).
pub const MAX_FIELD_CHARS: usize = 4_000;
/// Upper bound for an id a client makes (blocks, questions, slots).
pub const MAX_ID_CHARS: usize = 40;

/// `{what}最多 {max} 字。` when `s` has more than `max` characters.
pub fn max_chars(what: &str, s: &str, max: usize) -> Result<(), String> {
    if s.chars().count() > max {
        Err(format!("{what}最多 {max} 字。"))
    } else {
        Ok(())
    }
}

/// [`max_chars`] for a route: the message becomes a 400.
pub fn max_chars_400(what: &str, s: &str, max: usize) -> AppResult<()> {
    max_chars(what, s, max).map_err(AppError::bad_request)
}

/// Ids are made by the client; they only have to be present, short and unique in their list.
pub fn unique_ids<'a>(what: &str, ids: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = HashSet::new();
    for id in ids {
        if id.trim().is_empty() || id.chars().count() > MAX_ID_CHARS {
            return Err(format!("{what}的 id 需為 1 到 {MAX_ID_CHARS} 個字元。"));
        }
        if !seen.insert(id) {
            return Err(format!("{what}的 id「{id}」重複。"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_count_characters() {
        assert!(max_chars("標題", "字字字", 3).is_ok());
        assert_eq!(
            max_chars("標題", "字字字字", 3).unwrap_err(),
            "標題最多 3 字。"
        );
    }

    #[test]
    fn ids_are_present_short_and_unique() {
        assert!(unique_ids("題目", ["a", "b"].into_iter()).is_ok());
        assert_eq!(
            unique_ids("題目", ["a", " "].into_iter()).unwrap_err(),
            "題目的 id 需為 1 到 40 個字元。"
        );
        assert_eq!(
            unique_ids("題目", ["a", "a"].into_iter()).unwrap_err(),
            "題目的 id「a」重複。"
        );
    }
}
