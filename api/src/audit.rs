//! Shared research usage events and scaffold references; independent of HTTP handlers.

use sqlx::PgPool;

/// Events and payload fields used by the personal homepage aggregates.
pub mod events {
    pub const PREP_TURN_CREATED: &str = "prep_turn_created";
    pub const WORKSHEET_CREATED: &str = "worksheet_created";
    pub const LESSON_CREATED: &str = "lesson_created";
    pub const DRAFT_REVIEW_CHECK_STARTED: &str = "draft_review_check_started";
    pub const WORKSHEET_BLOCK_REVISE_STARTED: &str = "worksheet_block_revise_started";
    pub const WORKSHEET_EXPORTED: &str = "worksheet_exported";
    pub const WORKSHEET_BUNDLE_EXPORTED: &str = "worksheet_bundle_exported";
    pub const KEY_KIND: &str = "kind";
    pub const KEY_TEMPLATE_ID: &str = "template_id";
    pub const KEY_PREP_SESSION_ID: &str = "prep_session_id";
    pub const KEY_OUTPUT: &str = "output";
    pub const KEY_ENTRY: &str = "entry";
}

/// Record an event that belongs to neither a teacher nor a worksheet.
pub async fn log_system(db: &PgPool, event: &str, payload: serde_json::Value) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO usage_logs (event, payload) VALUES ($1, $2)")
        .bind(event)
        .bind(payload)
        .execute(db)
        .await?;
    Ok(())
}

/// Latest version of a scaffold by code.
pub async fn scaffold_id(db: &PgPool, code: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM scaffolds WHERE scaffold_code = $1 ORDER BY version DESC LIMIT 1",
    )
    .bind(code)
    .fetch_optional(db)
    .await
}

/// Appends a `usage_logs` row. A `worksheet_id` in the payload also goes to the row's
/// `worksheet_id` column, so that a worksheet's 製作歷程 can list its events (#131); an event
/// about several worksheets (`worksheet_ids`) or none leaves it empty.
pub async fn log_usage<'e, E>(
    executor: E,
    teacher_id: i64,
    event: &str,
    payload: serde_json::Value,
) -> sqlx::Result<()>
where
    E: sqlx::PgExecutor<'e>,
{
    sqlx::query(
        "INSERT INTO usage_logs (teacher_id, event, payload, worksheet_id)
         VALUES ($1, $2, $3, (SELECT id FROM worksheets WHERE id = $4))",
    )
    .bind(teacher_id)
    .bind(event)
    .bind(&payload)
    .bind(worksheet_of(&payload))
    .execute(executor)
    .await?;
    Ok(())
}

/// The worksheet an event payload names (`worksheet_id`, a number).
fn worksheet_of(payload: &serde_json::Value) -> Option<i64> {
    payload
        .get("worksheet_id")
        .and_then(serde_json::Value::as_i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_worksheet_of_an_event_is_its_worksheet_id() {
        assert_eq!(
            worksheet_of(&json!({ "worksheet_id": 7, "version_no": 2 })),
            Some(7)
        );
        assert_eq!(worksheet_of(&json!({ "worksheet_ids": [7, 8] })), None);
        assert_eq!(worksheet_of(&json!({ "worksheet_id": null })), None);
        assert_eq!(worksheet_of(&json!({ "worksheet_id": "7" })), None);
        assert_eq!(worksheet_of(&json!({})), None);
    }
}
