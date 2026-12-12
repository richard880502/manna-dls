//! Bookmark sync engine: applies queued device operations for the teacher console and the
//! phone remote (spec §4.3; contract: docs/API.md「Phase 1.2」).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgExecutor, PgPool, Postgres, Transaction};

use super::runs::ended_at;
use super::{parse_op, remote_create_allowed, Actor, RecordOp, Rejection, MAX_OPS_PER_SYNC};
use crate::error::{AppError, AppResult};

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct RecordEvent {
    pub id: i64,
    pub device_event_id: String,
    pub device_ts: DateTime<Utc>,
    pub received_at: DateTime<Utc>,
    pub polarity: String,
    pub note: String,
    pub device_type: String,
    pub via: String,
    pub activity_step_id: Option<i64>,
    pub behaviors: Vec<String>,
    pub handling: Option<String>,
    pub followup_text: String,
    pub followup_at: Option<DateTime<Utc>>,
    pub revision_count: i64,
}

pub(crate) const EVENT_COLS: &str = "
    e.id, e.device_event_id, e.device_ts, e.received_at, e.polarity, e.note, e.device_type, e.via,
    e.activity_step_id, e.icap_cues AS behaviors, e.handling,
    COALESCE(e.followup_text, '') AS followup_text, e.followup_at,
    (SELECT COUNT(*) FROM record_event_revisions rv WHERE rv.record_event_id = e.id) AS revision_count";

#[derive(Debug, Serialize)]
pub struct SyncOpResult {
    pub op_id: String,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SyncResponse {
    pub results: Vec<SyncOpResult>,
    pub events: Vec<RecordEvent>,
    pub ended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct SyncRequest {
    pub ops: Vec<Value>,
}

/// Latest state of the run's bookmarks (deleted ones hidden), in device-time order. With
/// `remote_id`, only the bookmarks that remote created.
pub async fn run_events<'e, E: PgExecutor<'e>>(
    executor: E,
    run_id: i64,
    remote_id: Option<i64>,
) -> sqlx::Result<Vec<RecordEvent>> {
    sqlx::query_as(&format!(
        "SELECT {EVENT_COLS} FROM record_events e
          WHERE e.lesson_run_id = $1 AND e.deleted_at IS NULL
            AND ($2::bigint IS NULL OR e.remote_id = $2)
          ORDER BY e.device_ts, e.id"
    ))
    .bind(run_id)
    .bind(remote_id)
    .fetch_all(executor)
    .await
}

enum Outcome {
    Applied,
    Duplicate,
    Rejected(Rejection),
}

fn op_result(op_id: String, outcome: Outcome) -> SyncOpResult {
    match outcome {
        Outcome::Applied => SyncOpResult {
            op_id,
            status: "applied",
            code: None,
            message: None,
        },
        Outcome::Duplicate => SyncOpResult {
            op_id,
            status: "duplicate",
            code: None,
            message: None,
        },
        Outcome::Rejected(r) => SyncOpResult {
            op_id,
            status: "rejected",
            code: Some(r.code),
            message: Some(r.message),
        },
    }
}

/// Applies queued device operations in order, in one transaction. Every op is idempotent:
/// creates by `(run, device_event_id)`, changes by `op_id`. Invalid ops are rejected one by one
/// so they never block the rest of the queue.
pub async fn sync_ops(
    db: &PgPool,
    run_id: i64,
    actor: Actor,
    ops: &[Value],
) -> AppResult<(Vec<SyncOpResult>, Option<DateTime<Utc>>)> {
    if ops.len() > MAX_OPS_PER_SYNC {
        return Err(AppError::bad_request(format!(
            "一次最多同步 {MAX_OPS_PER_SYNC} 個操作。"
        )));
    }
    let mut tx = db.begin().await?;
    // Holds off a concurrent 結束本節課 until this batch is in.
    let (ended_at, auto_end_at): (Option<DateTime<Utc>>, Option<DateTime<Utc>>) =
        sqlx::query_as(concat!(
            "SELECT ",
            ended_at!(""),
            ",
                               auto_end_at
                          FROM lesson_runs WHERE id = $1 FOR SHARE"
        ))
        .bind(run_id)
        .fetch_one(&mut *tx)
        .await?;
    let mut results = Vec::with_capacity(ops.len());
    for raw in ops {
        let op = match parse_op(raw) {
            Ok(op) => op,
            Err((op_id, rejection)) => {
                results.push(op_result(op_id, Outcome::Rejected(rejection)));
                continue;
            }
        };
        let outcome = match &op {
            RecordOp::Create { .. } => {
                apply_create(&mut tx, run_id, ended_at, auto_end_at, actor, &op).await?
            }
            _ => apply_change(&mut tx, run_id, ended_at, actor, &op).await?,
        };
        results.push(op_result(op.op_id().to_string(), outcome));
    }
    tx.commit().await?;
    Ok((results, ended_at))
}

async fn apply_create(
    tx: &mut Transaction<'_, Postgres>,
    run_id: i64,
    ended_at: Option<DateTime<Utc>>,
    auto_end_at: Option<DateTime<Utc>>,
    actor: Actor,
    op: &RecordOp,
) -> AppResult<Outcome> {
    let RecordOp::Create {
        device_event_id,
        device_ts,
        polarity,
        note,
        device_type,
        via,
        ..
    } = op
    else {
        unreachable!("apply_create called with {op:?}");
    };
    // Use the tap's timestamp, not the reconnect time. Old runs have no automatic cutoff.
    let cutoff = auto_end_at.map(|deadline| ended_at.map_or(deadline, |end| end.min(deadline)));
    let after_cutoff = cutoff.is_some_and(|cutoff| *device_ts >= cutoff);
    let remote_late = matches!(actor, Actor::Remote { .. })
        && !remote_create_allowed(ended_at, *device_ts, Utc::now());
    if after_cutoff || remote_late {
        // An acknowledged tap stays idempotent even when its retry arrives after the deadline.
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM record_events
                             WHERE lesson_run_id = $1 AND device_event_id = $2)",
        )
        .bind(run_id)
        .bind(device_event_id)
        .fetch_one(&mut **tx)
        .await?;
        return Ok(if exists {
            Outcome::Duplicate
        } else {
            Outcome::Rejected(Rejection::new(
                "run_ended",
                "本節課已結束，結束後按的書籤不會記錄。",
            ))
        });
    }
    let (via, remote_id) = match actor {
        Actor::Teacher => (via.as_deref().unwrap_or("console"), None),
        Actor::Remote { remote_id } => ("remote", Some(remote_id)),
    };
    let inserted: Option<i64> = sqlx::query_scalar(
        "INSERT INTO record_events (lesson_run_id, device_event_id, device_ts, polarity, note,
                                    device_type, via, remote_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (lesson_run_id, device_event_id) DO NOTHING
         RETURNING id",
    )
    .bind(run_id)
    .bind(device_event_id)
    .bind(device_ts)
    .bind(polarity)
    .bind(note.trim())
    .bind(device_type)
    .bind(via)
    .bind(remote_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(if inserted.is_some() {
        Outcome::Applied
    } else {
        // Already stored by an earlier attempt: the original is kept as-is.
        Outcome::Duplicate
    })
}

#[derive(sqlx::FromRow)]
struct EventState {
    id: i64,
    polarity: String,
    note: String,
    deleted: bool,
    remote_id: Option<i64>,
}

async fn apply_change(
    tx: &mut Transaction<'_, Postgres>,
    run_id: i64,
    ended_at: Option<DateTime<Utc>>,
    actor: Actor,
    op: &RecordOp,
) -> AppResult<Outcome> {
    if matches!(actor, Actor::Remote { .. })
        && matches!(op, RecordOp::Edit { .. } | RecordOp::Delete { .. })
    {
        return Ok(Outcome::Rejected(Rejection::new(
            "forbidden",
            "遙控器只能新增書籤與復原自己按的書籤，其他修改請在電腦上進行。",
        )));
    }
    let ev: Option<EventState> = sqlx::query_as(
        "SELECT id, polarity, note, deleted_at IS NOT NULL AS deleted, remote_id
           FROM record_events WHERE lesson_run_id = $1 AND device_event_id = $2 FOR UPDATE",
    )
    .bind(run_id)
    .bind(op.device_event_id())
    .fetch_optional(&mut **tx)
    .await?;
    let Some(ev) = ev else {
        return Ok(Outcome::Rejected(Rejection::new(
            "not_found",
            "找不到這個書籤。",
        )));
    };
    let seen: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM record_event_revisions
                         WHERE record_event_id = $1 AND client_op_id = $2)",
    )
    .bind(ev.id)
    .bind(op.op_id())
    .fetch_one(&mut **tx)
    .await?;
    if seen {
        return Ok(Outcome::Duplicate);
    }
    if let Actor::Remote { remote_id } = actor {
        if ev.remote_id != Some(remote_id) {
            return Ok(Outcome::Rejected(Rejection::new(
                "forbidden",
                "遙控器只能復原自己按的書籤。",
            )));
        }
        if ended_at.is_some() {
            return Ok(Outcome::Rejected(Rejection::new(
                "run_ended",
                "本節課已結束，請在電腦上修改書籤。",
            )));
        }
    }

    let before = json!({ "polarity": ev.polarity, "note": ev.note, "deleted": ev.deleted });
    let (change_type, at) = match op {
        RecordOp::Edit {
            polarity, note, at, ..
        } => {
            if ev.deleted {
                return Ok(Outcome::Rejected(Rejection::new(
                    "deleted",
                    "這個書籤已刪除，不能再修改。",
                )));
            }
            let polarity = polarity.clone().unwrap_or_else(|| ev.polarity.clone());
            let note = note
                .as_deref()
                .map(|n| n.trim().to_string())
                .unwrap_or_else(|| ev.note.clone());
            if polarity == ev.polarity && note == ev.note {
                return Ok(Outcome::Applied);
            }
            sqlx::query("UPDATE record_events SET polarity = $2, note = $3 WHERE id = $1")
                .bind(ev.id)
                .bind(&polarity)
                .bind(&note)
                .execute(&mut **tx)
                .await?;
            insert_revision(
                tx,
                ev.id,
                "edit",
                &before,
                &json!({ "polarity": polarity, "note": note, "deleted": false }),
                actor,
                op.op_id(),
                *at,
            )
            .await?;
            return Ok(Outcome::Applied);
        }
        RecordOp::Undo { at, .. } => ("undo", *at),
        RecordOp::Delete { at, .. } => ("delete", *at),
        RecordOp::Create { .. } => unreachable!("creates are handled by apply_create"),
    };
    if ev.deleted {
        // Already gone: nothing changes, nothing to record.
        return Ok(Outcome::Applied);
    }
    sqlx::query("UPDATE record_events SET deleted_at = now() WHERE id = $1")
        .bind(ev.id)
        .execute(&mut **tx)
        .await?;
    insert_revision(
        tx,
        ev.id,
        change_type,
        &before,
        &json!({ "polarity": ev.polarity, "note": ev.note, "deleted": true }),
        actor,
        op.op_id(),
        at,
    )
    .await?;
    Ok(Outcome::Applied)
}

#[allow(clippy::too_many_arguments)]
async fn insert_revision(
    tx: &mut Transaction<'_, Postgres>,
    event_id: i64,
    change_type: &str,
    before: &Value,
    after: &Value,
    actor: Actor,
    op_id: &str,
    device_ts: Option<DateTime<Utc>>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO record_event_revisions
           (record_event_id, change_type, before_value, after_value, actor, client_op_id, device_ts)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(event_id)
    .bind(change_type)
    .bind(before)
    .bind(after)
    .bind(actor.as_str())
    .bind(op_id)
    .bind(device_ts)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
