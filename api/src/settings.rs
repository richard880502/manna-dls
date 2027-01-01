//! Platform settings changed by the PI (`app_settings`, key → JSON value).

use serde_json::Value;
use sqlx::PgPool;

/// The limit while the PI has not set one: generous for a teacher's day (a worksheet is about
/// 4–8 calls, a conversation turn 1–3), small enough to cap one account's cost.
pub const DEFAULT_DAILY_AI_CALLS: i64 = 200;

pub const ROUTE_CHOICE_ENABLED: &str = "route_choice_enabled";
pub const WIDE_MEMORY_DETECTION: &str = "teacher_memory_wide_detection";
pub const TEACHER_MEMORY_ENABLED: &str = "teacher_memory_enabled";
/// 社群 (docs/COMMUNITY.md): teachers may share worksheets with each other. Default off.
pub const COMMUNITY_ENABLED: &str = "community_enabled";
/// 社群's second switch: every free-text part (notes, links, pictures, 資源 posts). Default ON (no stored row);
/// only meaningful while `community_enabled` is on.
pub const COMMUNITY_RESOURCES_ENABLED: &str = "community_resources_enabled";
/// The PI's override of the text model: `{provider, model, effort, timeout_secs}`. Absent: the
/// environment's `AI_*` values apply.
pub const AI_TEXT_MODEL: &str = "ai_text_model";
/// 開放註冊: any Google account may create its own account (issue #267). Default ON (no stored
/// row); when off, only accounts that exist or that the PI assigned an Email to can sign in.
pub const REGISTRATION_OPEN: &str = "registration_open";
/// 每日 AI 用量上限: model calls a `teacher` account may make per day (Taiwan time). 0 = no limit;
/// no stored row = [`DEFAULT_DAILY_AI_CALLS`].
pub const AI_DAILY_LIMIT: &str = "ai_daily_limit";

/// A boolean switch; `default` applies while it is unset or not a boolean.
async fn flag(db: &PgPool, key: &str, default: bool) -> sqlx::Result<bool> {
    Ok(get(db, key)
        .await?
        .and_then(|v| v.as_bool())
        .unwrap_or(default))
}

pub async fn wide_memory_detection(db: &PgPool) -> sqlx::Result<bool> {
    flag(db, WIDE_MEMORY_DETECTION, false).await
}

pub async fn teacher_memory_enabled(db: &PgPool) -> sqlx::Result<bool> {
    flag(db, TEACHER_MEMORY_ENABLED, false).await
}

pub async fn community_enabled(db: &PgPool) -> sqlx::Result<bool> {
    flag(db, COMMUNITY_ENABLED, false).await
}

/// The second switch as the PI set it (what the admin page shows), whatever the first one says.
pub async fn community_resources_switch(db: &PgPool) -> sqlx::Result<bool> {
    flag(db, COMMUNITY_RESOURCES_ENABLED, true).await
}

/// Whether notes, links, pictures and 資源 posts are open: both community switches are on.
pub async fn community_resources_enabled(db: &PgPool) -> sqlx::Result<bool> {
    Ok(community_enabled(db).await? && community_resources_switch(db).await?)
}

/// The day's limit of model calls per teacher account; 0 means no limit.
pub async fn ai_daily_limit(db: &PgPool) -> sqlx::Result<i64> {
    Ok(get(db, AI_DAILY_LIMIT)
        .await?
        .and_then(|v| v.as_i64())
        .filter(|n| *n >= 0)
        .unwrap_or(DEFAULT_DAILY_AI_CALLS))
}

/// Whether a new Google account may register (default true).
pub async fn registration_open(db: &PgPool) -> sqlx::Result<bool> {
    flag(db, REGISTRATION_OPEN, true).await
}

/// D1: whether teachers may choose among the four prep routes (default true).
pub async fn route_choice_enabled(db: &PgPool) -> sqlx::Result<bool> {
    flag(db, ROUTE_CHOICE_ENABLED, true).await
}

/// Body of a PUT that flips one switch.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnabledSwitch {
    pub enabled: bool,
}

async fn get(db: &PgPool, key: &str) -> sqlx::Result<Option<Value>> {
    sqlx::query_scalar("SELECT value FROM app_settings WHERE key = $1")
        .bind(key)
        .fetch_optional(db)
        .await
}

/// A stored setting with who changed it (the PI's research id, never a name) and when.
pub struct Stored {
    pub value: Value,
    pub updated_by: Option<String>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

pub async fn get_stored(db: &PgPool, key: &str) -> sqlx::Result<Option<Stored>> {
    let row: Option<(Value, Option<String>, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT s.value, t.research_id, s.updated_at FROM app_settings s
           LEFT JOIN teachers t ON t.id = s.updated_by WHERE s.key = $1",
    )
    .bind(key)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(value, updated_by, updated_at)| Stored {
        value,
        updated_by,
        updated_at,
    }))
}

/// Removes a setting and returns the value it had (None when it was unset).
pub async fn delete(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    key: &str,
) -> sqlx::Result<Option<Value>> {
    sqlx::query_scalar("DELETE FROM app_settings WHERE key = $1 RETURNING value")
        .bind(key)
        .fetch_optional(&mut **tx)
        .await
}

/// Upserts a setting and returns the previous value (None when it was unset).
pub async fn set(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    key: &str,
    value: &Value,
    updated_by: i64,
) -> sqlx::Result<Option<Value>> {
    let previous: Option<Value> =
        sqlx::query_scalar("SELECT value FROM app_settings WHERE key = $1 FOR UPDATE")
            .bind(key)
            .fetch_optional(&mut **tx)
            .await?;
    sqlx::query(
        "INSERT INTO app_settings (key, value, updated_by, updated_at) VALUES ($1, $2, $3, now())
         ON CONFLICT (key) DO UPDATE
           SET value = EXCLUDED.value, updated_by = EXCLUDED.updated_by, updated_at = now()",
    )
    .bind(key)
    .bind(value)
    .bind(updated_by)
    .execute(&mut **tx)
    .await?;
    Ok(previous)
}

/// [`set`], and a `setting_changed` row in `usage_logs` (`key`, `from`, `to`, and the fields of
/// `extra`) only when the value actually changed. Returns the previous value.
pub async fn set_logged(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    key: &str,
    value: &Value,
    teacher_id: i64,
    extra: Value,
) -> sqlx::Result<Option<Value>> {
    let previous = set(tx, key, value, teacher_id).await?;
    if previous.as_ref() != Some(value) {
        let mut payload = serde_json::json!({ "key": key, "from": previous, "to": value });
        if let (Some(payload), Value::Object(extra)) = (payload.as_object_mut(), extra) {
            payload.extend(extra);
        }
        crate::audit::log_usage(&mut **tx, teacher_id, "setting_changed", payload).await?;
    }
    Ok(previous)
}
