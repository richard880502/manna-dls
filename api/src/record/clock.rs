//! Finalizes elapsed classroom deadlines when a caller reads or updates a run.

use sqlx::PgPool;

pub const LESSON_MINUTES: i32 = 50;

/// Persist the planned cutoff, even if the server comes back online after it passed.
pub async fn expire_runs(db: &PgPool) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE lesson_runs SET ended_at = auto_end_at
          WHERE ended_at IS NULL AND auto_end_at <= now()",
    )
    .execute(db)
    .await?;
    Ok(())
}
