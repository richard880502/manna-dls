//! Soft deletion of lessons and their worksheets, shared by the lesson, unit and prep routes.

/// Hides the lessons and the teacher's worksheets linked to them (`deleted_at`), inside `tx`;
/// returns the worksheets hidden. Nothing else is touched: plan and SOP versions, CoRe links,
/// runs and their bookmarks, AI interactions and teacher decisions stay as they are for the
/// research record (#131); every read path already leaves out deleted lessons.
pub async fn soft_delete_lessons(
    tx: &mut sqlx::PgConnection,
    teacher_id: i64,
    lesson_ids: &[i64],
) -> sqlx::Result<Vec<i64>> {
    sqlx::query("UPDATE lessons SET deleted_at = now() WHERE id = ANY($1) AND deleted_at IS NULL")
        .bind(lesson_ids)
        .execute(&mut *tx)
        .await?;
    hide_worksheets_of(tx, teacher_id, lesson_ids).await
}

/// Hides the teacher's worksheets linked to these lessons, inside `tx`; returns them.
pub async fn hide_worksheets_of(
    tx: &mut sqlx::PgConnection,
    teacher_id: i64,
    lesson_ids: &[i64],
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "UPDATE worksheets SET deleted_at = now()
          WHERE lesson_id = ANY($1) AND teacher_id = $2 AND deleted_at IS NULL
          RETURNING id",
    )
    .bind(lesson_ids)
    .bind(teacher_id)
    .fetch_all(&mut *tx)
    .await
}

/// Counts what [`soft_delete_lessons`] would hide for these lessons: (worksheets, runs).
pub async fn count_dependents(
    db: &sqlx::PgPool,
    teacher_id: i64,
    lesson_ids: &[i64],
) -> sqlx::Result<(i64, i64)> {
    sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM worksheets
                  WHERE lesson_id = ANY($1) AND teacher_id = $2 AND deleted_at IS NULL),
                (SELECT COUNT(*) FROM lesson_runs WHERE lesson_id = ANY($1))",
    )
    .bind(lesson_ids)
    .bind(teacher_id)
    .fetch_one(db)
    .await
}
