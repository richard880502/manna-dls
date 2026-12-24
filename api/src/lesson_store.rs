//! Lesson reads and soft deletion shared by the lesson, unit, prep and suggestion routes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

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

/// Makes `ids` the lesson's current links in `table`, keyed by `column` (both fixed names in the
/// code, never request text). A link left out is only marked removed, never deleted. `ids` must
/// not repeat an id.
pub async fn replace_lesson_links(
    db: &sqlx::PgPool,
    lesson_id: i64,
    table: &'static str,
    column: &'static str,
    ids: &[i64],
) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT id FROM lessons WHERE id = $1 FOR UPDATE")
        .bind(lesson_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(&format!(
        "UPDATE {table} SET removed_at = now()
          WHERE lesson_id = $1 AND removed_at IS NULL AND NOT ({column} = ANY($2))"
    ))
    .bind(lesson_id)
    .bind(ids)
    .execute(&mut *tx)
    .await?;
    sqlx::query(&format!(
        "INSERT INTO {table} (lesson_id, {column})
         SELECT $1, f FROM unnest($2::bigint[]) WITH ORDINALITY AS t(f, ord)
          WHERE NOT EXISTS (SELECT 1 FROM {table}
                             WHERE lesson_id = $1 AND {column} = t.f AND removed_at IS NULL)
          ORDER BY ord"
    ))
    .bind(lesson_id)
    .bind(ids)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LessonStep {
    pub position: i32,
    #[serde(default)]
    pub activity_type: String,
    pub icap_level: Option<String>,
    #[serde(default)]
    pub content: String,
    pub duration_min: Option<i32>,
    #[serde(default)]
    pub support_note: String,
    #[serde(default)]
    pub extension_note: String,
}

#[derive(Debug, Serialize)]
pub struct LessonVersion {
    pub id: i64,
    pub version_no: i32,
    pub objective: String,
    pub steps: Vec<LessonStep>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct VersionRow {
    pub(crate) id: i64,
    pub(crate) version_no: i32,
    pub(crate) objective: String,
    pub(crate) created_at: DateTime<Utc>,
}

/// Today's objective of a lesson: that of its newest version, or empty.
pub async fn latest_objective(db: &sqlx::PgPool, lesson_id: i64) -> sqlx::Result<String> {
    Ok(sqlx::query_scalar::<_, String>(
        "SELECT objective FROM lesson_versions WHERE lesson_id = $1
          ORDER BY version_no DESC LIMIT 1",
    )
    .bind(lesson_id)
    .fetch_optional(db)
    .await?
    .unwrap_or_default())
}

pub async fn latest_version(
    db: &sqlx::PgPool,
    lesson_id: i64,
) -> sqlx::Result<Option<LessonVersion>> {
    let row: Option<VersionRow> = sqlx::query_as(
        "SELECT id, version_no, objective, created_at FROM lesson_versions
          WHERE lesson_id = $1 ORDER BY version_no DESC LIMIT 1",
    )
    .bind(lesson_id)
    .fetch_optional(db)
    .await?;
    let Some(v) = row else { return Ok(None) };
    let steps = sqlx::query_as(
        "SELECT position, activity_type, icap_level, content, duration_min, support_note,
                extension_note
           FROM lesson_steps WHERE lesson_version_id = $1 ORDER BY position",
    )
    .bind(v.id)
    .fetch_all(db)
    .await?;
    Ok(Some(LessonVersion {
        id: v.id,
        version_no: v.version_no,
        objective: v.objective,
        steps,
        created_at: v.created_at,
    }))
}

pub async fn linked_focus_ids(db: &sqlx::PgPool, lesson_id: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT core_focus_id FROM lesson_core_links
          WHERE lesson_id = $1 AND removed_at IS NULL ORDER BY id",
    )
    .bind(lesson_id)
    .fetch_all(db)
    .await
}

pub async fn selected_siop_ids(db: &sqlx::PgPool, lesson_id: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT siop_feature_id FROM lesson_siop_focus
          WHERE lesson_id = $1 AND removed_at IS NULL ORDER BY id",
    )
    .bind(lesson_id)
    .fetch_all(db)
    .await
}
