//! Unit designs and their class assignments, shared by the unit and class routes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::audit::log_usage;
use crate::error::AppResult;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Unit {
    pub id: i64,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub core_status: String,
    pub lesson_count: i64,
    pub prep_route: String,
    pub class_profile: String,
    /// Where the class profile came from when the unit was created (`teacher`, `previous_unit`,
    /// `preference`, `none`); NULL for units created before this was recorded.
    pub class_profile_source: Option<String>,
    /// 單元類型 key, used to pick a CoRe example of the same type; NULL until the teacher picks
    /// one.
    pub unit_type: Option<String>,
    /// How many of the eight CoRe questions are answered for the first learning focus of the
    /// latest pre-unit version (0–8), counted as the unit page counts them.
    pub core_filled: i64,
    /// The latest work on the unit: its creation, a CoRe answer, a lesson, a saved lesson plan,
    /// a worksheet or a class run. The home page orders its units by it.
    pub last_activity_at: DateTime<Utc>,
    /// The (non-archived) classes this unit design is assigned to, in the teacher's class order.
    pub classes: sqlx::types::Json<Vec<UnitClassRef>>,
}

/// A class that uses a unit design (docs/API.md Phase 1.4).
#[derive(Debug, Serialize, Deserialize)]
pub struct UnitClassRef {
    pub id: i64,
    pub name: String,
    pub course_label: String,
    pub class_profile: String,
    /// The per-class note of this assignment.
    pub note: String,
}

// `core_filled` trusts status 'filled': saving 單元想法 (`unit_core::rules::normalize_cell`)
// stores an answer that is only white space as blank. The latest version of a lesson is read by its
// (lesson_id, version_no) index, not by scanning every autosave.
pub(crate) const UNIT_SELECT: &str = "
    SELECT u.id, u.title, u.created_at,
           COALESCE((SELECT CASE WHEN cv.completed_at IS NOT NULL THEN 'completed' ELSE 'draft' END
                       FROM core_versions cv
                      WHERE cv.unit_id = u.id AND cv.phase = 'pre'
                      ORDER BY cv.version_no DESC LIMIT 1), 'none') AS core_status,
           (SELECT COUNT(*) FROM lessons l WHERE l.unit_id = u.id AND l.deleted_at IS NULL) AS lesson_count,
           (SELECT COUNT(*) FROM core_responses r
             WHERE r.status = 'filled'
               AND r.core_focus_id = (
                   SELECT f.id FROM core_focuses f
                    WHERE f.deleted_at IS NULL
                      AND f.core_version_id = (SELECT cv.id FROM core_versions cv
                                                WHERE cv.unit_id = u.id AND cv.phase = 'pre'
                                                ORDER BY cv.version_no DESC LIMIT 1)
                    ORDER BY f.position, f.id LIMIT 1)) AS core_filled,
           GREATEST(u.created_at,
                    (SELECT MAX(GREATEST(l.created_at,
                                (SELECT v.created_at FROM lesson_versions v WHERE v.lesson_id = l.id
                                  ORDER BY v.version_no DESC LIMIT 1),
                                (SELECT s.created_at FROM lesson_sop_versions s WHERE s.lesson_id = l.id
                                  ORDER BY s.version_no DESC LIMIT 1),
                                (SELECT MAX(w.updated_at) FROM worksheets w
                                  WHERE w.lesson_id = l.id AND w.deleted_at IS NULL),
                                (SELECT MAX(x.started_at) FROM lesson_runs x WHERE x.lesson_id = l.id)))
                       FROM lessons l WHERE l.unit_id = u.id AND l.deleted_at IS NULL),
                    (SELECT MAX(r.updated_at) FROM core_responses r
                       JOIN core_focuses f ON f.id = r.core_focus_id
                       JOIN core_versions cv ON cv.id = f.core_version_id
                      WHERE cv.unit_id = u.id AND f.deleted_at IS NULL)) AS last_activity_at,
           u.prep_route, u.class_profile, u.class_profile_source, u.unit_type,
           COALESCE((SELECT json_agg(json_build_object(
                                'id', c.id, 'name', c.name, 'course_label', c.course_label,
                                'class_profile', c.class_profile, 'note', cu.note) ORDER BY c.position, c.id)
                       FROM class_units cu JOIN classes c ON c.id = cu.class_id
                      WHERE cu.unit_id = u.id AND cu.removed_at IS NULL
                        AND c.archived_at IS NULL), '[]'::json) AS classes
      FROM units u
     WHERE u.teacher_id = $1 AND u.deleted_at IS NULL";

/// The teacher's units among `ids` (any order).
pub async fn load_many(db: &sqlx::PgPool, teacher_id: i64, ids: &[i64]) -> AppResult<Vec<Unit>> {
    Ok(sqlx::query_as(&format!("{UNIT_SELECT} AND u.id = ANY($2)"))
        .bind(teacher_id)
        .bind(ids)
        .fetch_all(db)
        .await?)
}

/// Assigns `unit_id` to `class_id` at the end of the class's order, inside `tx`. Already
/// assigned: nothing changes, except the note when one is given. Ownership is the caller's job.
pub async fn assign_unit(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    teacher_id: i64,
    class_id: i64,
    unit_id: i64,
    note: Option<&str>,
) -> AppResult<()> {
    // Serialize assignments to this class (position, the partial unique index).
    sqlx::query("SELECT id FROM classes WHERE id = $1 FOR UPDATE")
        .bind(class_id)
        .execute(&mut **tx)
        .await?;
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM class_units WHERE class_id = $1 AND unit_id = $2 AND removed_at IS NULL",
    )
    .bind(class_id)
    .bind(unit_id)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some(row_id) = existing {
        if let Some(note) = note {
            sqlx::query("UPDATE class_units SET note = $2 WHERE id = $1")
                .bind(row_id)
                .bind(note)
                .execute(&mut **tx)
                .await?;
        }
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO class_units (class_id, unit_id, note, position)
         VALUES ($1, $2, $3, COALESCE((SELECT MAX(position) FROM class_units
                                        WHERE class_id = $1 AND removed_at IS NULL), 0) + 1)",
    )
    .bind(class_id)
    .bind(unit_id)
    .bind(note.unwrap_or_default())
    .execute(&mut **tx)
    .await?;
    log_usage(
        &mut **tx,
        teacher_id,
        "class_unit_assigned",
        json!({ "class_id": class_id, "unit_id": unit_id }),
    )
    .await?;
    Ok(())
}
