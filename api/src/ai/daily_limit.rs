//! 每日 AI 用量上限 (docs/API.md「每日 AI 用量上限」): with open registration anyone can use the
//! AI features, so a `teacher` account gets at most [`settings::ai_daily_limit`] model calls per
//! day (Taiwan time). Other roles (pi, kb_manager, ra, rater, engineer) are accounts the PI made
//! and are not limited.
//!
//! What is counted is the account's own `ai_interactions` rows of the day, i.e. text-model calls
//! (one worksheet is several), retries included. The check runs right before a call is sent
//! ([`super::execution::call_recorded`] and the 備課對話 calls), so every feature is covered,
//! queued or not. A call over the limit is not sent: its row is closed as an error starting with
//! `daily_limit:` and does not count. Pictures, OCR and the memory index have their own limits and
//! are not counted.
//!
//! [`settings::ai_daily_limit`]: crate::settings::ai_daily_limit

use sqlx::PgPool;

/// The limit while the PI has not set one: generous for a teacher's day (a worksheet is about
/// 4–8 calls, a conversation turn 1–3), small enough to cap one account's cost.
pub const DEFAULT_CALLS: i64 = 200;

/// Rows that are not a teacher's own request to the text model.
pub const NOT_COUNTED: [&str; 5] = [
    crate::worksheet::images::MODULE,
    crate::materials::ocr::MODULE,
    "teacher_memory_extract",
    "memory_graph_extract",
    "memory_graph_embedding",
];

/// Where today began in Taiwan, as a timestamp (SQL).
pub const TODAY_START: &str =
    "(date_trunc('day', now() AT TIME ZONE 'Asia/Taipei') AT TIME ZONE 'Asia/Taipei')";

/// The account's counted calls today, leaving out row `except` (the call being checked).
pub async fn used_today(db: &PgPool, teacher_id: i64, except: Option<i64>) -> sqlx::Result<i64> {
    sqlx::query_scalar(&format!(
        "SELECT count(*) FROM ai_interactions
          WHERE teacher_id = $1 AND created_at >= {TODAY_START}
            AND id IS DISTINCT FROM $2
            AND module <> ALL($3)
            AND (error_detail IS NULL OR error_detail NOT LIKE 'daily_limit:%')"
    ))
    .bind(teacher_id)
    .bind(except)
    .bind(&NOT_COUNTED[..])
    .fetch_one(db)
    .await
}

/// Whether the call in row `interaction_id` must not be sent: the account is a `teacher`, a
/// limit is set, and its other calls today already reach it.
pub async fn reached(db: &PgPool, teacher_id: i64, interaction_id: i64) -> sqlx::Result<bool> {
    let limit = crate::settings::ai_daily_limit(db).await?;
    if limit == 0 {
        return Ok(false);
    }
    let role: Option<String> = sqlx::query_scalar("SELECT role FROM teachers WHERE id = $1")
        .bind(teacher_id)
        .fetch_optional(db)
        .await?;
    if role.as_deref() != Some("teacher") {
        return Ok(false);
    }
    Ok(used_today(db, teacher_id, Some(interaction_id)).await? >= limit)
}

/// Teachers whose call was held back by the limit today (for the PI's settings card).
pub async fn reached_today(db: &PgPool) -> sqlx::Result<i64> {
    sqlx::query_scalar(&format!(
        "SELECT count(DISTINCT teacher_id) FROM ai_interactions
          WHERE created_at >= {TODAY_START} AND error_detail LIKE 'daily_limit:%'"
    ))
    .fetch_one(db)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{ErrorKind, ProviderError};

    #[test]
    fn a_held_back_call_reads_as_its_own_kind() {
        let error = ProviderError::DailyLimit;
        assert!(error.to_string().starts_with("daily_limit:"));
        let kind = ErrorKind::of(&error);
        assert_eq!(kind, ErrorKind::DailyLimit);
        assert_eq!(kind.status(), "daily_limit");
        assert_eq!(kind.message("other"), crate::ai::pipeline::MSG_DAILY_LIMIT);
    }

    #[test]
    fn pictures_ocr_and_memory_are_not_counted() {
        for module in ["worksheet_image", "material_ocr", "teacher_memory_extract"] {
            assert!(NOT_COUNTED.contains(&module), "{module}");
        }
        assert!(!NOT_COUNTED.contains(&"core_assist"));
    }
}
