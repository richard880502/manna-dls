//! 請 Manna 配合新課文調整 (docs/COMMUNITY.md): after a worksheet is composed with `mode: adapt`,
//! Manna revises its blocks one at a time through the existing 「改這一區」 proposals
//! (`origin = 'compose_adapt'`) and applies each finished proposal itself.
//!
//! Compose (Part C) calls [`begin`] in its transaction and [`advance`] after commit; the engine
//! (Part D) fills these in. The signatures are fixed so both can be built at the same time.

use sqlx::{PgPool, Postgres, Transaction};

use crate::AppState;

/// Records that the worksheet's `pending` compose blocks are to be adapted.
pub async fn begin(
    _tx: &mut Transaction<'_, Postgres>,
    _worksheet_id: i64,
    _teacher_id: i64,
    _track: &str,
    _total: i32,
) -> sqlx::Result<()> {
    Ok(())
}

/// Starts the next block's proposal if none is running. Never fails (errors are logged) and may
/// be called any number of times.
pub async fn advance(_state: &AppState, _worksheet_id: i64) {}

/// Whether an adaptation is still running for the worksheet.
pub async fn is_adapting(_db: &PgPool, _worksheet_id: i64) -> sqlx::Result<bool> {
    Ok(false)
}
