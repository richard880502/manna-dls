//! The lesson-run rules and queries. A run ends at `ended_at` or, if the teacher never ended it,
//! at its planned `auto_end_at`; that rule is written once here, as SQL the callers splice in.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::postgres::PgQueryResult;
use sqlx::{PgPool, Postgres, Transaction};

use super::sync::{RecordEvent, EVENT_COLS};
use crate::error::{AppError, AppResult};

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

pub(crate) use ended_at;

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

// ---------------------------------------------------------------- run rows

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct LessonRun {
    pub id: i64,
    pub lesson_id: i64,
    pub lesson_title: String,
    pub unit_id: i64,
    pub unit_title: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub auto_end_at: Option<DateTime<Utc>>,
    pub review_completed_at: Option<DateTime<Utc>>,
    pub good_count: i64,
    pub stuck_count: i64,
    /// The class this lesson was taught in; NULL for a run without a class.
    pub class_id: Option<i64>,
    pub class_name: Option<String>,
}

/// Runs whose lesson and unit still exist; callers add the ownership / id filters.
const RUN_SELECT: &str = "
    SELECT r.id, r.lesson_id, l.title AS lesson_title, l.unit_id, u.title AS unit_title,
           r.started_at, r.ended_at, r.auto_end_at, r.review_completed_at,
           (SELECT COUNT(*) FROM record_events e
             WHERE e.lesson_run_id = r.id AND e.deleted_at IS NULL AND e.polarity = 'good') AS good_count,
           (SELECT COUNT(*) FROM record_events e
             WHERE e.lesson_run_id = r.id AND e.deleted_at IS NULL AND e.polarity = 'stuck') AS stuck_count,
           r.class_id, c.name AS class_name
      FROM lesson_runs r
      JOIN lessons l ON l.id = r.lesson_id
      JOIN units u ON u.id = l.unit_id
      LEFT JOIN classes c ON c.id = r.class_id
     WHERE l.deleted_at IS NULL AND u.deleted_at IS NULL";

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PlanStepRef {
    pub id: i64,
    pub position: i32,
    pub activity_type: String,
    pub icap_level: Option<String>,
    pub content: String,
    pub duration_min: Option<i32>,
    pub support_note: String,
    pub extension_note: String,
}

#[derive(Debug, Serialize)]
pub struct RunPlan {
    pub lesson_version_id: i64,
    pub version_no: i32,
    pub objective: String,
    pub steps: Vec<PlanStepRef>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct RemoteDevice {
    pub id: i64,
    pub device_type: String,
    pub paired_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------- queries

#[derive(sqlx::FromRow)]
pub struct ReviewState {
    pub id: i64,
    pub deleted: bool,
    pub activity_step_id: Option<i64>,
    pub behaviors: Vec<String>,
    pub handling: Option<String>,
    pub followup_text: String,
}

/// The run if it belongs to one of the teacher's (non-deleted) lessons; otherwise 404.
pub async fn owned_run(db: &PgPool, run_id: i64, teacher_id: i64) -> AppResult<LessonRun> {
    expire_runs(db).await?;
    sqlx::query_as(&format!("{RUN_SELECT} AND r.id = $1 AND u.teacher_id = $2"))
        .bind(run_id)
        .bind(teacher_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found("找不到這節課的紀錄。"))
}

pub async fn load_run(db: &PgPool, run_id: i64) -> AppResult<LessonRun> {
    Ok(sqlx::query_as(&format!("{RUN_SELECT} AND r.id = $1"))
        .bind(run_id)
        .fetch_one(db)
        .await?)
}

pub async fn latest_plan(db: &PgPool, lesson_id: i64) -> sqlx::Result<Option<RunPlan>> {
    let version: Option<(i64, i32, String)> = sqlx::query_as(
        "SELECT id, version_no, objective FROM lesson_versions
          WHERE lesson_id = $1 ORDER BY version_no DESC LIMIT 1",
    )
    .bind(lesson_id)
    .fetch_optional(db)
    .await?;
    let Some((id, version_no, objective)) = version else {
        return Ok(None);
    };
    let steps = sqlx::query_as(
        "SELECT id, position, activity_type, icap_level, content, duration_min, support_note,
                extension_note
           FROM lesson_steps WHERE lesson_version_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    Ok(Some(RunPlan {
        lesson_version_id: id,
        version_no,
        objective,
        steps,
    }))
}

pub async fn list_mine(
    db: &PgPool,
    teacher_id: i64,
    class_id: Option<i64>,
) -> sqlx::Result<Vec<LessonRun>> {
    sqlx::query_as(&format!(
        "{RUN_SELECT} AND u.teacher_id = $1 AND ($2::bigint IS NULL OR r.class_id = $2)
          ORDER BY (r.ended_at IS NULL) DESC, r.started_at DESC, r.id DESC LIMIT 100"
    ))
    .bind(teacher_id)
    .bind(class_id)
    .fetch_all(db)
    .await
}

pub async fn list_for_lesson(
    db: &PgPool,
    lesson_id: i64,
    class_id: Option<i64>,
) -> sqlx::Result<Vec<LessonRun>> {
    sqlx::query_as(&format!(
        "{RUN_SELECT} AND r.lesson_id = $1 AND ($2::bigint IS NULL OR r.class_id = $2)
          ORDER BY r.started_at DESC, r.id DESC"
    ))
    .bind(lesson_id)
    .bind(class_id)
    .fetch_all(db)
    .await
}

pub async fn classes_using_unit(db: &PgPool, unit_id: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar(
        "SELECT c.id FROM class_units cu JOIN classes c ON c.id = cu.class_id
          WHERE cu.unit_id = $1 AND cu.removed_at IS NULL AND c.archived_at IS NULL
          ORDER BY c.position, c.id",
    )
    .bind(unit_id)
    .fetch_all(db)
    .await
}

pub async fn insert_run(
    db: &PgPool,
    lesson_id: i64,
    class_id: Option<i64>,
    minutes: i32,
) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "INSERT INTO lesson_runs (lesson_id, class_id, started_at, lesson_version_id,
                                  lesson_sop_version_id, auto_end_at)
         VALUES ($1, $2, now(),
                 (SELECT id FROM lesson_versions WHERE lesson_id = $1
                   ORDER BY version_no DESC LIMIT 1),
                 (SELECT id FROM lesson_sop_versions WHERE lesson_id = $1
                   ORDER BY version_no DESC LIMIT 1), now() + make_interval(mins => $3))
         ON CONFLICT (lesson_id, (COALESCE(class_id, 0))) WHERE ended_at IS NULL DO NOTHING
         RETURNING id",
    )
    .bind(lesson_id)
    .bind(class_id)
    .bind(minutes)
    .fetch_optional(db)
    .await
}

pub async fn remote_devices(db: &PgPool, run_id: i64) -> sqlx::Result<Vec<RemoteDevice>> {
    sqlx::query_as(
        "SELECT id, device_type, created_at AS paired_at, last_seen_at FROM run_remotes
          WHERE lesson_run_id = $1 AND revoked_at IS NULL ORDER BY id",
    )
    .bind(run_id)
    .fetch_all(db)
    .await
}

pub async fn end_run(db: &PgPool, run_id: i64) -> sqlx::Result<PgQueryResult> {
    sqlx::query("UPDATE lesson_runs SET ended_at = COALESCE(ended_at, LEAST(now(), auto_end_at)) WHERE id = $1")
        .bind(run_id)
        .execute(db)
        .await
}

pub async fn mark_review_complete(db: &PgPool, run_id: i64) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE lesson_runs SET review_completed_at = COALESCE(review_completed_at, now())
          WHERE id = $1",
    )
    .bind(run_id)
    .execute(db)
    .await
}

pub async fn step_in_lesson(db: &PgPool, step_id: i64, lesson_id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM lesson_steps s
                              JOIN lesson_versions v ON v.id = s.lesson_version_id
                             WHERE s.id = $1 AND v.lesson_id = $2)",
    )
    .bind(step_id)
    .bind(lesson_id)
    .fetch_one(db)
    .await
}

pub async fn review_state(
    tx: &mut Transaction<'_, Postgres>,
    run_id: i64,
    device_event_id: &str,
) -> sqlx::Result<Option<ReviewState>> {
    sqlx::query_as(
        "SELECT id, deleted_at IS NOT NULL AS deleted, activity_step_id, icap_cues AS behaviors,
                handling, COALESCE(followup_text, '') AS followup_text
           FROM record_events WHERE lesson_run_id = $1 AND device_event_id = $2 FOR UPDATE",
    )
    .bind(run_id)
    .bind(device_event_id)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn update_review(
    tx: &mut Transaction<'_, Postgres>,
    event_id: i64,
    activity_step_id: Option<i64>,
    behaviors: &[String],
    handling: Option<&str>,
    followup_text: &str,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE record_events
                SET activity_step_id = $2, icap_cues = $3, handling = $4, followup_text = $5,
                    followup_at = now()
              WHERE id = $1",
    )
    .bind(event_id)
    .bind(activity_step_id)
    .bind(behaviors)
    .bind(handling)
    .bind(followup_text)
    .execute(&mut **tx)
    .await
}

pub async fn insert_review_revision(
    tx: &mut Transaction<'_, Postgres>,
    event_id: i64,
    before: &Value,
    after: &Value,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
            "INSERT INTO record_event_revisions (record_event_id, change_type, before_value, after_value, actor)
             VALUES ($1, 'review', $2, $3, 'teacher')",
        )
        .bind(event_id)
        .bind(before)
        .bind(after)
        .execute(&mut **tx)
        .await
}

pub async fn event_by_id(db: &PgPool, event_id: i64) -> sqlx::Result<RecordEvent> {
    sqlx::query_as(&format!(
        "SELECT {EVENT_COLS} FROM record_events e WHERE e.id = $1"
    ))
    .bind(event_id)
    .fetch_one(db)
    .await
}

pub async fn revoke_unused_pairings(
    tx: &mut Transaction<'_, Postgres>,
    run_id: i64,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE run_pairings SET revoked_at = now()
          WHERE lesson_run_id = $1 AND used_at IS NULL AND revoked_at IS NULL",
    )
    .bind(run_id)
    .execute(&mut **tx)
    .await
}

pub async fn insert_pairing(
    tx: &mut Transaction<'_, Postgres>,
    run_id: i64,
    code_hash: &str,
    minutes: i32,
) -> sqlx::Result<(i64, DateTime<Utc>)> {
    sqlx::query_as(
        "INSERT INTO run_pairings (lesson_run_id, code_hash, expires_at)
         VALUES ($1, $2, now() + make_interval(mins => $3))
         RETURNING id, expires_at",
    )
    .bind(run_id)
    .bind(code_hash)
    .bind(minutes)
    .fetch_one(&mut **tx)
    .await
}

pub async fn revoke_remotes(
    tx: &mut Transaction<'_, Postgres>,
    run_id: i64,
) -> sqlx::Result<PgQueryResult> {
    sqlx::query(
        "UPDATE run_remotes SET revoked_at = now() WHERE lesson_run_id = $1 AND revoked_at IS NULL",
    )
    .bind(run_id)
    .execute(&mut **tx)
    .await
}

// ---------------------------------------------------------------- phone remote

#[derive(sqlx::FromRow)]
pub struct RemoteRow {
    pub remote_id: i64,
    pub run_id: i64,
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
pub struct PairingRow {
    pub id: i64,
    pub run_id: i64,
    pub expired: bool,
    pub used: bool,
    pub revoked: bool,
    pub ended: bool,
}

pub async fn remote_by_token(db: &PgPool, token_hash: &str) -> sqlx::Result<Option<RemoteRow>> {
    sqlx::query_as(concat!(
        "SELECT rr.id AS remote_id, rr.lesson_run_id AS run_id,
                    ",
        ended_at!("r."),
        " AS ended_at
               FROM run_remotes rr
               JOIN lesson_runs r ON r.id = rr.lesson_run_id
               JOIN lessons l ON l.id = r.lesson_id
               JOIN units u ON u.id = l.unit_id
               JOIN teachers t ON t.id = u.teacher_id
              WHERE rr.token_hash = $1 AND rr.revoked_at IS NULL
                AND l.deleted_at IS NULL AND u.deleted_at IS NULL AND t.deleted_at IS NULL"
    ))
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn touch_remote(db: &PgPool, remote_id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE run_remotes SET last_seen_at = now() WHERE id = $1")
        .bind(remote_id)
        .execute(db)
        .await?;
    Ok(())
}

/// A run's lesson title, start, effective end and planned end.
pub type RunHead = (
    String,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
);

pub async fn run_head(db: &PgPool, run_id: i64) -> sqlx::Result<RunHead> {
    sqlx::query_as(concat!(
        "SELECT l.title, r.started_at,
                    ",
        ended_at!("r."),
        ",
                    r.auto_end_at
               FROM lesson_runs r JOIN lessons l ON l.id = r.lesson_id WHERE r.id = $1"
    ))
    .bind(run_id)
    .fetch_one(db)
    .await
}

pub async fn pairing_by_code(
    tx: &mut Transaction<'_, Postgres>,
    code_hash: &str,
) -> sqlx::Result<Option<PairingRow>> {
    sqlx::query_as(concat!(
        "SELECT p.id, p.lesson_run_id AS run_id, p.expires_at <= now() AS expired,
                p.used_at IS NOT NULL AS used, p.revoked_at IS NOT NULL AS revoked,
                ",
        has_ended!("r."),
        " AS ended
           FROM run_pairings p
           JOIN lesson_runs r ON r.id = p.lesson_run_id
           JOIN lessons l ON l.id = r.lesson_id
           JOIN units u ON u.id = l.unit_id
           JOIN teachers t ON t.id = u.teacher_id
          WHERE p.code_hash = $1
            AND l.deleted_at IS NULL AND u.deleted_at IS NULL AND t.deleted_at IS NULL
          FOR UPDATE OF p"
    ))
    .bind(code_hash)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn insert_remote(
    tx: &mut Transaction<'_, Postgres>,
    run_id: i64,
    pairing_id: i64,
    token_hash: &str,
    device_type: &str,
) -> sqlx::Result<i64> {
    sqlx::query("UPDATE run_pairings SET used_at = now() WHERE id = $1")
        .bind(pairing_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query_scalar(
        "INSERT INTO run_remotes (lesson_run_id, pairing_id, token_hash, device_type, last_seen_at)
         VALUES ($1, $2, $3, $4, now()) RETURNING id",
    )
    .bind(run_id)
    .bind(pairing_id)
    .bind(token_hash)
    .bind(device_type)
    .fetch_one(&mut **tx)
    .await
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
