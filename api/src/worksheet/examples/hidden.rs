//! Corpus sentences a knowledge-base manager hid: never found again, though sheets that have
//! one keep it.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgPool;

use super::corpus;
use crate::error::{AppError, AppResult};
use crate::worksheet::RealSource;

const MSG_UNKNOWN: &str = "找不到這個例句。";

#[derive(Debug, Serialize)]
pub struct Hidden {
    pub key: String,
    pub text: String,
    pub source: RealSource,
    pub hidden_at: DateTime<Utc>,
}

/// The keys of the hidden sentences.
pub(super) async fn keys(db: &PgPool) -> sqlx::Result<HashSet<String>> {
    let keys: Vec<String> = sqlx::query_scalar("SELECT key FROM hidden_examples")
        .fetch_all(db)
        .await?;
    Ok(keys.into_iter().collect())
}

/// Newest first.
pub async fn list(db: &PgPool) -> AppResult<Vec<Hidden>> {
    let rows: Vec<(String, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT key, text, created_at FROM hidden_examples ORDER BY created_at DESC, key",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(key, text, hidden_at)| Hidden {
            source: corpus::source_of(&key),
            key,
            text,
            hidden_at,
        })
        .collect())
}

/// Hides a sentence or shows it again; doing either twice changes nothing. One hidden before
/// the data changed can still be shown.
pub async fn set(db: &PgPool, key: &str, hide: bool, teacher: i64) -> AppResult<()> {
    let owned = key.to_string();
    let text = super::off_thread(move || corpus::text_of(&owned)).await?;
    if !hide {
        let removed = sqlx::query("DELETE FROM hidden_examples WHERE key = $1")
            .bind(key)
            .execute(db)
            .await?
            .rows_affected();
        return match text {
            None if removed == 0 => Err(AppError::not_found(MSG_UNKNOWN)),
            _ => Ok(()),
        };
    }
    let text = text.ok_or_else(|| AppError::not_found(MSG_UNKNOWN))?;
    sqlx::query(
        "INSERT INTO hidden_examples (key, text, hidden_by) VALUES ($1, $2, $3)
         ON CONFLICT (key) DO NOTHING",
    )
    .bind(key)
    .bind(text)
    .bind(teacher)
    .execute(db)
    .await?;
    Ok(())
}
