//! The lesson-run rules and queries. A run ends at `ended_at` or, if the teacher never ended it,
//! at its planned `auto_end_at`; that rule is written once here, as SQL the callers splice in.

use sqlx::PgPool;

/// SQL for a run's effective end time: `ended_at`, or `auto_end_at` once it has passed.
/// The argument is the table alias prefix as a string literal (`"r."` or `""`).
macro_rules! ended_at {
    ($prefix:literal) => {
        concat!(
            "COALESCE(",
            $prefix,
            "ended_at, CASE WHEN ",
            $prefix,
            "auto_end_at <= now() THEN ",
            $prefix,
            "auto_end_at END)"
        )
    };
}

/// SQL boolean: has the run ended, by `ended_at` or by a passed `auto_end_at`?
/// The argument is the table alias prefix as a string literal (`"r."` or `""`).
macro_rules! has_ended {
    ($prefix:literal) => {
        concat!(
            "(",
            $prefix,
            "ended_at IS NOT NULL OR COALESCE(",
            $prefix,
            "auto_end_at <= now(), false))"
        )
    };
}

pub(crate) use {ended_at, has_ended};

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

#[cfg(test)]
mod tests {
    #[test]
    fn ended_at_expands_to_the_old_sql() {
        assert_eq!(
            ended_at!(""),
            "COALESCE(ended_at, CASE WHEN auto_end_at <= now() THEN auto_end_at END)"
        );
        assert_eq!(
            ended_at!("r."),
            "COALESCE(r.ended_at, CASE WHEN r.auto_end_at <= now() THEN r.auto_end_at END)"
        );
    }

    #[test]
    fn has_ended_expands_to_the_old_sql() {
        assert_eq!(
            has_ended!(""),
            "(ended_at IS NOT NULL OR COALESCE(auto_end_at <= now(), false))"
        );
        assert_eq!(
            has_ended!("r."),
            "(r.ended_at IS NOT NULL OR COALESCE(r.auto_end_at <= now(), false))"
        );
    }
}
