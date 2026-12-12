//! Class queries: the class list and detail rows, the units assigned to a class, and the writes
//! behind create, update, archive and the two reorderings. Handlers in `routes::classes` keep the
//! validation, permission checks, usage logging, transactions and responses; the functions that
//! run inside a handler's transaction take it as `&mut Transaction`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::postgres::PgQueryResult;
use sqlx::{PgPool, Postgres, Transaction};

/// The editable fields of a class, locked for update: name, grade, school_track, course_label,
/// class_profile, school_year, term.
pub type ClassFields = (String, String, String, String, String, String, String);

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ClassRow {
    pub id: i64,
    pub name: String,
    pub grade: String,
    pub school_track: String,
    pub course_label: String,
    pub class_profile: String,
    /// `teacher`, `preference` (P6, first class only), `migration` (legacy unit) or `none`.
    pub class_profile_source: String,
    pub school_year: String,
    pub term: String,
    pub position: i32,
    pub created_at: DateTime<Utc>,
    pub archived_at: Option<DateTime<Utc>>,
    /// Units currently assigned to the class.
    pub unit_count: i64,
}

const CLASS_SELECT: &str = "
    SELECT c.id, c.name, c.grade, c.school_track, c.course_label, c.class_profile,
           c.class_profile_source, c.school_year, c.term, c.position, c.created_at, c.archived_at,
           (SELECT COUNT(*) FROM class_units cu JOIN units u ON u.id = cu.unit_id
             WHERE cu.class_id = c.id AND cu.removed_at IS NULL AND u.deleted_at IS NULL) AS unit_count
      FROM classes c
     WHERE c.teacher_id = $1";

#[derive(sqlx::FromRow)]
pub struct OpenRunRow {
    pub class_id: i64,
    pub run_id: i64,
    pub lesson_id: i64,
    pub lesson_title: String,
    pub unit_id: i64,
    pub unit_title: String,
}

#[derive(sqlx::FromRow)]
pub struct NextRow {
    pub class_id: i64,
    pub unit_id: i64,
    pub unit_title: String,
    pub lesson_id: Option<i64>,
    pub lesson_title: Option<String>,
}

#[derive(sqlx::FromRow)]
pub struct ClassUnitRow {
    pub unit_id: i64,
    pub position: i32,
    pub note: String,
    pub assigned_at: DateTime<Utc>,
    pub lessons_total: i64,
    pub lessons_taught: i64,
    pub last_run_at: Option<DateTime<Utc>>,
    pub next_lesson_id: Option<i64>,
    pub next_lesson_title: Option<String>,
}

pub async fn open_runs(db: &PgPool, class_ids: &[i64]) -> sqlx::Result<Vec<OpenRunRow>> {
    sqlx::query_as(
        "SELECT DISTINCT ON (r.class_id)
                r.class_id, r.id AS run_id, l.id AS lesson_id, l.title AS lesson_title,
                u.id AS unit_id, u.title AS unit_title
           FROM lesson_runs r
           JOIN lessons l ON l.id = r.lesson_id
           JOIN units u ON u.id = l.unit_id
          WHERE r.class_id = ANY($1) AND r.ended_at IS NULL
            AND l.deleted_at IS NULL AND u.deleted_at IS NULL
          ORDER BY r.class_id, r.started_at DESC, r.id DESC",
    )
    .bind(class_ids)
    .fetch_all(db)
    .await
}

pub async fn next_units(db: &PgPool, class_ids: &[i64]) -> sqlx::Result<Vec<NextRow>> {
    sqlx::query_as(
        "SELECT DISTINCT ON (cu.class_id)
                cu.class_id, u.id AS unit_id, u.title AS unit_title,
                l.id AS lesson_id, l.title AS lesson_title
           FROM class_units cu
           JOIN units u ON u.id = cu.unit_id AND u.deleted_at IS NULL
           LEFT JOIN lessons l ON l.unit_id = u.id AND l.deleted_at IS NULL
          WHERE cu.class_id = ANY($1) AND cu.removed_at IS NULL
            AND (l.id IS NULL OR NOT EXISTS (
                    SELECT 1 FROM lesson_runs r
                     WHERE r.lesson_id = l.id AND r.class_id = cu.class_id))
          ORDER BY cu.class_id, cu.position, cu.id, l.lesson_date NULLS LAST, l.created_at, l.id",
    )
    .bind(class_ids)
    .fetch_all(db)
    .await
}

pub async fn class_row(
    db: &PgPool,
    teacher_id: i64,
    class_id: i64,
) -> sqlx::Result<Option<ClassRow>> {
    sqlx::query_as(&format!("{CLASS_SELECT} AND c.id = $2"))
        .bind(teacher_id)
        .bind(class_id)
        .fetch_optional(db)
        .await
}

pub async fn class_unit_rows(db: &PgPool, class_id: i64) -> sqlx::Result<Vec<ClassUnitRow>> {
    sqlx::query_as(
        "SELECT cu.unit_id, cu.position, cu.note, cu.assigned_at,
                (SELECT COUNT(*) FROM lessons l
                  WHERE l.unit_id = cu.unit_id AND l.deleted_at IS NULL) AS lessons_total,
                (SELECT COUNT(DISTINCT r.lesson_id) FROM lesson_runs r
                   JOIN lessons l ON l.id = r.lesson_id
                  WHERE l.unit_id = cu.unit_id AND l.deleted_at IS NULL
                    AND r.class_id = cu.class_id) AS lessons_taught,
                (SELECT MAX(r.started_at) FROM lesson_runs r
                   JOIN lessons l ON l.id = r.lesson_id
                  WHERE l.unit_id = cu.unit_id AND l.deleted_at IS NULL
                    AND r.class_id = cu.class_id) AS last_run_at,
                nl.id AS next_lesson_id, nl.title AS next_lesson_title
           FROM class_units cu
           JOIN units u ON u.id = cu.unit_id AND u.deleted_at IS NULL
           LEFT JOIN LATERAL (
                SELECT l.id, l.title FROM lessons l
                 WHERE l.unit_id = cu.unit_id AND l.deleted_at IS NULL
                   AND NOT EXISTS (SELECT 1 FROM lesson_runs r
                                    WHERE r.lesson_id = l.id AND r.class_id = cu.class_id)
                 ORDER BY l.lesson_date NULLS LAST, l.created_at, l.id
                 LIMIT 1) nl ON true
          WHERE cu.class_id = $1 AND cu.removed_at IS NULL
          ORDER BY cu.position, cu.id",
    )
    .bind(class_id)
    .fetch_all(db)
    .await
}

pub async fn list_classes(
    db: &PgPool,
    teacher_id: i64,
    include_archived: bool,
) -> sqlx::Result<Vec<ClassRow>> {
    sqlx::query_as(&format!(
        "{CLASS_SELECT} AND ($2 OR c.archived_at IS NULL)
          ORDER BY (c.archived_at IS NOT NULL), c.position, c.id"
    ))
    .bind(teacher_id)
    .bind(include_archived)
    .fetch_all(db)
    .await
}

/// Locks the teacher's row, then reads how many classes they have and the last position.
pub async fn lock_and_count_classes(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
) -> sqlx::Result<(i64, Option<i32>)> {
    sqlx::query("SELECT id FROM teachers WHERE id = $1 FOR UPDATE")
        .bind(teacher_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query_as("SELECT COUNT(*), MAX(position) FROM classes WHERE teacher_id = $1")
        .bind(teacher_id)
        .fetch_one(&mut **tx)
        .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_class(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
    name: &str,
    grade: &str,
    track: &str,
    course_label: &str,
    class_profile: &str,
    source: &str,
    school_year: &str,
    term: &str,
    position: i32,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO classes (teacher_id, name, grade, school_track, course_label, class_profile,
                              class_profile_source, school_year, term, position)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id",
    )
    .bind(teacher_id)
    .bind(name)
    .bind(grade)
    .bind(track)
    .bind(course_label)
    .bind(class_profile)
    .bind(source)
    .bind(school_year)
    .bind(term)
    .bind(position)
    .fetch_one(&mut **tx)
    .await
}

pub async fn class_fields_for_update(
    tx: &mut Transaction<'_, Postgres>,
    class_id: i64,
    teacher_id: i64,
) -> sqlx::Result<Option<ClassFields>> {
    sqlx::query_as(
        "SELECT name, grade, school_track, course_label, class_profile, school_year, term
           FROM classes WHERE id = $1 AND teacher_id = $2 FOR UPDATE",
    )
    .bind(class_id)
    .bind(teacher_id)
    .fetch_optional(&mut **tx)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn update_class(
    tx: &mut Transaction<'_, Postgres>,
    class_id: i64,
    name: &Option<String>,
    grade: &Option<String>,
    school_track: &Option<String>,
    course_label: &Option<String>,
    class_profile: &Option<String>,
    school_year: &Option<String>,
    term: &Option<String>,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE classes
                SET name = COALESCE($2, name), grade = COALESCE($3, grade),
                    school_track = COALESCE($4, school_track),
                    course_label = COALESCE($5, course_label),
                    class_profile = COALESCE($6, class_profile),
                    school_year = COALESCE($7, school_year), term = COALESCE($8, term),
                    updated_at = now()
              WHERE id = $1",
    )
    .bind(class_id)
    .bind(name)
    .bind(grade)
    .bind(school_track)
    .bind(course_label)
    .bind(class_profile)
    .bind(school_year)
    .bind(term)
    .execute(&mut **tx)
    .await
}

pub async fn set_archived(
    tx: &mut Transaction<'_, Postgres>,
    class_id: i64,
    archived: bool,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE classes
            SET archived_at = CASE WHEN $2 THEN COALESCE(archived_at, now()) END, updated_at = now()
          WHERE id = $1 AND (archived_at IS NOT NULL) <> $2",
    )
    .bind(class_id)
    .bind(archived)
    .execute(&mut **tx)
    .await
}

pub async fn class_ids_for_update(
    tx: &mut Transaction<'_, Postgres>,
    teacher_id: i64,
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT id FROM classes WHERE teacher_id = $1 ORDER BY position, id FOR UPDATE",
    )
    .bind(teacher_id)
    .fetch_all(&mut **tx)
    .await
}

pub async fn set_class_position(
    tx: &mut Transaction<'_, Postgres>,
    class_id: i64,
    position: i32,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query("UPDATE classes SET position = $2 WHERE id = $1")
        .bind(class_id)
        .bind(position)
        .execute(&mut **tx)
        .await
}

pub async fn active_classes(db: &PgPool, teacher_id: i64) -> sqlx::Result<Vec<ClassRow>> {
    sqlx::query_as(&format!(
        "{CLASS_SELECT} AND c.archived_at IS NULL ORDER BY c.position, c.id"
    ))
    .bind(teacher_id)
    .fetch_all(db)
    .await
}

pub async fn set_unit_note(
    db: &PgPool,
    class_id: i64,
    unit_id: i64,
    note: &str,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE class_units SET note = $3
          WHERE class_id = $1 AND unit_id = $2 AND removed_at IS NULL",
    )
    .bind(class_id)
    .bind(unit_id)
    .bind(note)
    .execute(db)
    .await
}

pub async fn remove_class_unit(
    tx: &mut Transaction<'_, Postgres>,
    class_id: i64,
    unit_id: i64,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE class_units SET removed_at = now()
          WHERE class_id = $1 AND unit_id = $2 AND removed_at IS NULL",
    )
    .bind(class_id)
    .bind(unit_id)
    .execute(&mut **tx)
    .await
}

pub async fn assigned_unit_ids(
    tx: &mut Transaction<'_, Postgres>,
    class_id: i64,
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT unit_id FROM class_units WHERE class_id = $1 AND removed_at IS NULL
          ORDER BY position, id FOR UPDATE",
    )
    .bind(class_id)
    .fetch_all(&mut **tx)
    .await
}

pub async fn set_unit_position(
    tx: &mut Transaction<'_, Postgres>,
    class_id: i64,
    unit_id: i64,
    position: i32,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE class_units SET position = $3
              WHERE class_id = $1 AND unit_id = $2 AND removed_at IS NULL",
    )
    .bind(class_id)
    .bind(unit_id)
    .bind(position)
    .execute(&mut **tx)
    .await
}
