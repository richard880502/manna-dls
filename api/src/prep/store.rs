//! Reading and writing prep sessions and their turns. Deleting a session is a hard delete
//! (turns go with it); worksheets made in it stay and only lose the link.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json;
use sqlx::PgPool;

use super::run::Queued;
use super::selfcheck::{self, SiopCheck};
use super::{
    kit_error, ActivityPlan, SessionOptions, TurnKind, KIND_KIT, STATUS_DONE, STATUS_FAILED,
    STATUS_RUNNING,
};
use crate::error::{AppError, AppResult};
use crate::materials::exam_files::{self, MaterialExam};
use crate::progress::{self, Progress, RunStatus, Step, StepStatus, Stored};
use crate::queue::handlers::{REF_PREP_TURN, REF_WORKSHEET, REF_WORKSHEET_TEMPLATE};
use crate::text::collapse_ws;
use crate::worksheet::ai as ws_ai;
use crate::worksheet::store as ws_store;
use crate::worksheet::template::extract as tpl_extract;
use crate::worksheet::template::store as tpl_store;
use crate::AppState;

pub const MSG_NOT_FOUND: &str = "找不到這個備課對話。";
pub const MSG_BUSY: &str = "Manna 還在處理上一個請求，好了之後再送出。";
pub const MSG_STALE: &str = "這次處理中斷了（可能是系統剛更新）。請按「再試一次」。";
const MSG_KIT_NO_WORKSHEET: &str = "差異化學習單沒有建立起來。請按「再試一次」。";
const MSG_KIT_NO_ITEMS: &str =
    "差異化學習單沒有產生任何題目。可以打開學習單按「產生」再試一次，或按「再試一次」。";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SessionRow {
    pub id: i64,
    pub teacher_id: i64,
    pub title: String,
    pub material_id: Option<i64>,
    pub topic: Option<String>,
    pub class_id: Option<i64>,
    pub template_id: Option<i64>,
    pub options: Json<SessionOptions>,
    /// The worksheet the conversation was opened for (用對話修改 on a worksheet made outside a
    /// conversation); `None` for a conversation that makes its own.
    pub source_worksheet_id: Option<i64>,
    /// The unit it is about, if the teacher said: its 單元想法 goes into the worksheets made here.
    pub unit_id: Option<i64>,
}

const SESSION_COLS: &str = "id, teacher_id, title, material_id, topic, class_id, template_id, \
     options, source_worksheet_id, unit_id";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TurnRow {
    pub id: i64,
    pub session_id: i64,
    pub seq: i32,
    #[sqlx(try_from = "String")]
    pub kind: TurnKind,
    pub request: String,
    pub status: String,
    pub error: Option<String>,
    pub worksheet_id: Option<i64>,
    pub result: Option<Value>,
    pub interaction_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    /// `worksheet` turns: the template the turn follows (the session's when it started).
    pub template_id: Option<i64>,
    /// The steps the turn runs itself ([`progress::Stored`]; NULL for the other kinds and for
    /// turns made before progress was kept).
    pub progress: Option<Value>,
    /// `chat` turns: what puts the turn's changes back ([`super::chat`]).
    pub chat_undo: Option<Value>,
    /// 課堂活動與教學套件: when the teacher last edited the plan (#351); NULL until then.
    pub plan_edited_at: Option<DateTime<Utc>>,
    /// 模型盲測 (#615): the compared model this turn ran with; `None` when it ran outside one.
    pub blind_model_id: Option<i64>,
}

const TURN_COLS: &str = "id, session_id, seq, kind, request, status, error, worksheet_id, result,
    interaction_id, created_at, finished_at, template_id, progress, chat_undo, plan_edited_at,
    blind_model_id";

impl TurnRow {
    /// The activity plan in the turn's result (課堂活動 and 教學套件), when it holds one.
    pub fn plan(&self) -> Option<ActivityPlan> {
        self.result
            .clone()
            .and_then(|r| serde_json::from_value(r).ok())
    }
}

/// The session if it exists, is not deleted and belongs to `teacher_id`; otherwise 404 (no
/// existence leak).
pub async fn owned(db: &PgPool, id: i64, teacher_id: i64) -> AppResult<SessionRow> {
    sqlx::query_as(&format!(
        "SELECT {SESSION_COLS} FROM prep_sessions
          WHERE id = $1 AND teacher_id = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(teacher_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

/// A session by id (no owner check: for background work on a turn already checked).
pub async fn session_row(db: &PgPool, id: i64) -> AppResult<SessionRow> {
    sqlx::query_as(&format!(
        "SELECT {SESSION_COLS} FROM prep_sessions WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

pub const MSG_TURN_NOT_FOUND: &str = "找不到這一輪。";

/// A turn by id (no owner check: for background work on a turn already checked).
pub async fn turn(db: &PgPool, id: i64) -> AppResult<TurnRow> {
    sqlx::query_as(&format!("SELECT {TURN_COLS} FROM prep_turns WHERE id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::not_found(MSG_TURN_NOT_FOUND))
}

/// The turn `id`, its row locked until the transaction ends.
pub async fn lock_turn(conn: &mut sqlx::PgConnection, id: i64) -> AppResult<TurnRow> {
    sqlx::query_as(&format!(
        "SELECT {TURN_COLS} FROM prep_turns WHERE id = $1 FOR UPDATE"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_TURN_NOT_FOUND))
}

pub struct NewSession<'a> {
    pub teacher_id: i64,
    pub title: &'a str,
    pub material_id: Option<i64>,
    pub topic: Option<&'a str>,
    pub class_id: Option<i64>,
    pub template_id: Option<i64>,
    pub options: &'a SessionOptions,
    /// The page that started the conversation (`home` or `create`), when the client said.
    pub entry: Option<&'static str>,
    /// The worksheet the conversation is opened for ([`open_for_worksheet`]).
    pub source_worksheet_id: Option<i64>,
    /// The teacher's unit it is about (the caller checks that it is theirs).
    pub unit_id: Option<i64>,
}

pub async fn insert(
    db: impl sqlx::PgExecutor<'_>,
    new: NewSession<'_>,
) -> sqlx::Result<SessionRow> {
    sqlx::query_as(&format!(
        "INSERT INTO prep_sessions
             (teacher_id, title, material_id, topic, class_id, template_id, options, entry,
              source_worksheet_id, unit_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING {SESSION_COLS}"
    ))
    .bind(new.teacher_id)
    .bind(new.title)
    .bind(new.material_id)
    .bind(new.topic)
    .bind(new.class_id)
    .bind(new.template_id)
    .bind(Json(new.options))
    .bind(new.entry)
    .bind(new.source_worksheet_id)
    .bind(new.unit_id)
    .fetch_one(db)
    .await
}

/// Sets the fields of a PATCH (each `None` is left as it is; `options` replaces them all).
pub async fn update(
    db: &PgPool,
    id: i64,
    title: Option<&str>,
    class_id: Option<Option<i64>>,
    template_id: Option<Option<i64>>,
    options: Option<&SessionOptions>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE prep_sessions
            SET title = COALESCE($2, title),
                class_id = CASE WHEN $3 THEN $4 ELSE class_id END,
                template_id = CASE WHEN $5 THEN $6 ELSE template_id END,
                options = COALESCE($7, options),
                updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(title)
    .bind(class_id.is_some())
    .bind(class_id.flatten())
    .bind(template_id.is_some())
    .bind(template_id.flatten())
    .bind(options.map(Json))
    .execute(db)
    .await?;
    Ok(())
}

/// 刪除備課: hides the session and every worksheet made in it from the teacher (404 from then
/// on) and keeps them, with the turns, for the research record. The rows of the attached pictures
/// go (their files must be gone already: [`crate::request_images::purge_session`]). Logged as
/// `prep_session_deleted`. Returns the ids of the worksheets deleted with the session.
pub async fn delete(db: &PgPool, id: i64, teacher_id: i64) -> sqlx::Result<Vec<i64>> {
    let mut tx = db.begin().await?;
    sqlx::query("UPDATE prep_sessions SET deleted_at = now() WHERE id = $1 AND deleted_at IS NULL")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let worksheets: Vec<i64> = sqlx::query_scalar(
        "UPDATE worksheets SET deleted_at = now()
          WHERE prep_session_id = $1 AND deleted_at IS NULL
          RETURNING id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM prep_images WHERE session_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    crate::audit::log_usage(
        &mut *tx,
        teacher_id,
        "prep_session_deleted",
        serde_json::json!({ "session_id": id, "worksheet_ids": worksheets }),
    )
    .await?;
    tx.commit().await?;
    Ok(worksheets)
}

// ---------------------------------------------------------------- turns

/// Opens a turn (`running`). 409 while another turn of the session runs. `template_id`: the
/// template a `worksheet` turn follows (ignored when it was deleted meanwhile).
pub async fn start_turn(
    db: &PgPool,
    session_id: i64,
    kind: TurnKind,
    request: &str,
    template_id: Option<i64>,
    queue: Option<QueueTurn<'_>>,
) -> AppResult<TurnRow> {
    let mut tx = db.begin().await?;
    let teacher_id: Option<i64> =
        sqlx::query_scalar("SELECT teacher_id FROM prep_sessions WHERE id = $1 FOR UPDATE")
            .bind(session_id)
            .fetch_optional(&mut *tx)
            .await?;
    let running: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM prep_turns WHERE session_id = $1 AND status = 'running'",
    )
    .bind(session_id)
    .fetch_one(&mut *tx)
    .await?;
    if running > 0 {
        return Err(AppError::Conflict(MSG_BUSY.to_string()));
    }
    let row: TurnRow = sqlx::query_as(&format!(
        "INSERT INTO prep_turns (session_id, seq, kind, request, status, template_id)
         VALUES ($1, (SELECT COALESCE(MAX(seq), 0) + 1 FROM prep_turns WHERE session_id = $1),
                 $2, $3, '{STATUS_RUNNING}',
                 (SELECT id FROM worksheet_templates WHERE id = $4))
         RETURNING {TURN_COLS}"
    ))
    .bind(session_id)
    .bind(kind.as_str())
    .bind(request)
    .bind(template_id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE prep_sessions SET updated_at = now() WHERE id = $1")
        .bind(session_id)
        .execute(&mut *tx)
        .await?;
    // The turn and its queue entry are one commit: an accepted turn is never without its job.
    if let (Some(q), Some(teacher_id)) = (queue, teacher_id) {
        let queued = Queued {
            turn_id: row.id,
            track: q.track.to_string(),
            worksheet_id: q.worksheet_id,
            worksheet_error: None,
        };
        crate::queue::enqueue_tx(
            &mut tx,
            queued.job(teacher_id, q.ai_settings.clone()),
            q.max_queued,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(row)
}

/// Where a turn that runs through the AI queue gets its job (see [`start_turn`]).
pub struct QueueTurn<'a> {
    pub max_queued: usize,
    pub track: &'a str,
    /// `chat`: the worksheet to work on.
    pub worksheet_id: Option<i64>,
    /// The text model the turn runs with.
    pub ai_settings: crate::ai::AiSettings,
}

pub async fn set_worksheet(db: &PgPool, turn_id: i64, worksheet_id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE prep_turns SET worksheet_id = $2 WHERE id = $1")
        .bind(turn_id)
        .bind(worksheet_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Closes a running turn: `Ok((result, interaction_id))` → `done`, `Err(message)` → `failed`.
/// Nothing happens when the turn is gone (session deleted) or already closed.
///
/// A turn of a kind with a SIOP 自我檢核 that closes `done` opens its first check in the same
/// transaction (so the page never sees the output without it): its id is returned, and the
/// caller starts it with [`selfcheck::spawn`].
pub async fn finish(
    db: &PgPool,
    turn_id: i64,
    outcome: Result<(Option<Value>, Option<i64>), String>,
) -> sqlx::Result<Option<i64>> {
    finish_at(db, turn_id, outcome, None).await
}

/// [`finish`], at the time the work really ended when that is known.
async fn finish_at(
    db: &PgPool,
    turn_id: i64,
    outcome: Result<(Option<Value>, Option<i64>), String>,
    ended: Option<DateTime<Utc>>,
) -> sqlx::Result<Option<i64>> {
    let (status, error, result, interaction_id) = match outcome {
        Ok((result, interaction_id)) => (STATUS_DONE, None, result, interaction_id),
        Err(message) => (STATUS_FAILED, Some(message), None, None),
    };
    let mut tx = db.begin().await?;
    let closed: Option<(i64, String)> = sqlx::query_as(
        "UPDATE prep_turns
            SET status = $2, error = $3, result = $4, interaction_id = $5,
                finished_at = COALESCE($6, now())
          WHERE id = $1 AND status = 'running'
        RETURNING session_id, kind",
    )
    .bind(turn_id)
    .bind(status)
    .bind(error)
    .bind(result)
    .bind(interaction_id)
    .bind(ended)
    .fetch_optional(&mut *tx)
    .await?;
    let check = after_close(&mut tx, turn_id, closed, status).await?;
    tx.commit().await?;
    Ok(check)
}

/// What closing a turn also does, in its transaction: the session is touched, and a `done`
/// turn of a checked kind opens its first SIOP check (its id returned).
async fn after_close(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    turn_id: i64,
    closed: Option<(i64, String)>,
    status: &str,
) -> sqlx::Result<Option<i64>> {
    let Some((session_id, kind)) = closed else {
        return Ok(None);
    };
    sqlx::query("UPDATE prep_sessions SET updated_at = now() WHERE id = $1")
        .bind(session_id)
        .execute(&mut **tx)
        .await?;
    if status == STATUS_DONE && TurnKind::parse(&kind).is_some_and(selfcheck::is_checked) {
        selfcheck::open(tx, turn_id).await
    } else {
        Ok(None)
    }
}

// ---------------------------------------------------------------- 教學套件
//
// A kit turn has two parts: the activity plan (one model call, in a spawned task) and the tiered
// worksheet (its generation, like a worksheet turn). The plan's outcome is recorded on the
// running turn as soon as it is known (`result` and `interaction_id`, or its failure in
// `error`, which the API only shows once the turn is closed); the turn is closed by whichever
// of the two finishes last: the plan's task, or [`refresh`] once the generation is over.

/// Records the activity plan's outcome on a running kit turn: `Ok((result, interaction_id))`,
/// or `Err(message)`.
pub async fn record_plan(
    db: &PgPool,
    turn_id: i64,
    outcome: &Result<(Option<Value>, Option<i64>), String>,
) -> sqlx::Result<()> {
    let (result, interaction_id, error) = match outcome {
        Ok((result, interaction_id)) => (result.clone(), *interaction_id, None),
        Err(message) => (None, None, Some(message.clone())),
    };
    sqlx::query(
        "UPDATE prep_turns SET result = $2, interaction_id = $3, error = $4
          WHERE id = $1 AND status = 'running'",
    )
    .bind(turn_id)
    .bind(result)
    .bind(interaction_id)
    .bind(error)
    .execute(db)
    .await?;
    Ok(())
}

/// Closes a running kit turn with the plan's outcome when its worksheet could not be made or
/// started (`worksheet_error`): `failed`, the plan (when there is one) kept.
pub async fn close_kit_without_worksheet(
    db: &PgPool,
    turn_id: i64,
    outcome: &Result<(Option<Value>, Option<i64>), String>,
    worksheet_error: &str,
) -> sqlx::Result<()> {
    let (result, interaction_id, plan_error) = match outcome {
        Ok((result, interaction_id)) => (result.clone(), *interaction_id, None),
        Err(message) => (None, None, Some(message.as_str())),
    };
    // Always `failed`: no SIOP check is opened.
    close_kit_turn(
        db,
        turn_id,
        Some((result, interaction_id)),
        kit_error(plan_error, Some(worksheet_error)),
    )
    .await
    .map(|_| ())
}

/// Closes the turn: `done` without an error, `failed` with one. `plan` replaces the recorded
/// plan; `None` keeps it. A kit closed `done` opens its first SIOP check (see [`finish`]).
async fn close_kit_turn(
    db: &PgPool,
    turn_id: i64,
    plan: Option<(Option<Value>, Option<i64>)>,
    error: Option<String>,
) -> sqlx::Result<Option<i64>> {
    let replace = plan.is_some();
    let (result, interaction_id) = plan.unwrap_or_default();
    let status = if error.is_none() {
        STATUS_DONE
    } else {
        STATUS_FAILED
    };
    let mut tx = db.begin().await?;
    let closed: Option<(i64, String)> = sqlx::query_as(&format!(
        "UPDATE prep_turns
            SET status = $6,
                error = $2,
                result = CASE WHEN $3 THEN $4 ELSE result END,
                interaction_id = CASE WHEN $3 THEN $5 ELSE interaction_id END,
                finished_at = now()
          WHERE id = $1 AND status = '{STATUS_RUNNING}'
        RETURNING session_id, kind"
    ))
    .bind(turn_id)
    .bind(error)
    .bind(replace)
    .bind(result)
    .bind(interaction_id)
    .bind(status)
    .fetch_optional(&mut *tx)
    .await?;
    let check = after_close(&mut tx, turn_id, closed, status).await?;
    tx.commit().await?;
    Ok(check)
}

/// Starts the SIOP self-check of a turn that was just closed, with the model settings the turn
/// started with (`check` is its id), and lets go of that pin.
pub fn start_selfcheck(state: &AppState, turn_id: i64, check: i64) {
    state.ai.in_turn(turn_id, || selfcheck::spawn(state, check));
    state.ai.forget_turn(turn_id);
}

/// Closes a running kit turn once both parts are over: the plan's outcome is recorded and the
/// worksheet's generation has ended. `done` when the plan was made and the worksheet has
/// questions; otherwise `failed` with what went wrong, whatever succeeded staying visible.
/// Nothing happens while a part is still running (or when the turn is already closed).
pub async fn close_kit(state: &AppState, turn_id: i64) -> AppResult<()> {
    let db = &state.db;
    let row: Option<(Option<Value>, Option<String>, Option<i64>)> = sqlx::query_as(&format!(
        "SELECT result, error, worksheet_id FROM prep_turns
          WHERE id = $1 AND kind = $2 AND status = '{STATUS_RUNNING}'"
    ))
    .bind(turn_id)
    .bind(KIND_KIT)
    .fetch_optional(db)
    .await?;
    let Some((result, plan_error, worksheet_id)) = row else {
        return Ok(());
    };
    if result.is_none() && plan_error.is_none() {
        return Ok(());
    }
    let worksheet_error = match worksheet_id {
        None => Some(MSG_KIT_NO_WORKSHEET),
        Some(ws) => {
            if ws_ai::is_running(state, ws).await? {
                return Ok(());
            }
            let content = ws_store::latest(db, ws).await?.content;
            let items: usize = content.blocks.iter().map(|b| b.items.len()).sum();
            (items == 0).then_some(MSG_KIT_NO_ITEMS)
        }
    };
    if let Some(check) = close_kit_turn(
        db,
        turn_id,
        None,
        kit_error(plan_error.as_deref(), worksheet_error),
    )
    .await?
    {
        start_selfcheck(state, turn_id, check);
    }
    Ok(())
}

pub async fn turns(db: &PgPool, session_id: i64) -> sqlx::Result<Vec<TurnRow>> {
    sqlx::query_as(&format!(
        "SELECT {TURN_COLS} FROM prep_turns WHERE session_id = $1 ORDER BY seq"
    ))
    .bind(session_id)
    .fetch_all(db)
    .await
}

/// The last `n` turns before `seq`, in order.
pub async fn recent_turns(
    db: &PgPool,
    session_id: i64,
    seq: i32,
    n: usize,
) -> sqlx::Result<Vec<TurnRow>> {
    let mut rows: Vec<TurnRow> = sqlx::query_as(&format!(
        "SELECT {TURN_COLS} FROM prep_turns WHERE session_id = $1 AND seq < $2
          ORDER BY seq DESC LIMIT $3"
    ))
    .bind(session_id)
    .bind(seq)
    .bind(i64::try_from(n).unwrap_or(i64::MAX))
    .fetch_all(db)
    .await?;
    rows.reverse();
    Ok(rows)
}

/// A turn of this session; otherwise 404.
pub async fn turn_of(db: &PgPool, session_id: i64, turn_id: i64) -> AppResult<TurnRow> {
    sqlx::query_as(&format!(
        "SELECT {TURN_COLS} FROM prep_turns WHERE id = $1 AND session_id = $2"
    ))
    .bind(turn_id)
    .bind(session_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_TURN_NOT_FOUND))
}

/// Seconds after which a running turn is reported as failed (its calls must have timed out).
pub fn stale_after(state: &AppState) -> f64 {
    (state.ai.longest_timeout_secs() * 8 + 60) as f64
}

/// Brings the turns of a session up to date: a turn that only makes a worksheet is done once its
/// worksheet's generation started and finished (even when a block failed: the block's `message`
/// says so), a kit is closed once both its parts are over ([`close_kit`]), and a turn left open
/// by a restart fails, unless its work had already finished.
pub async fn refresh(state: &AppState, session_id: i64) -> AppResult<()> {
    let db = &state.db;
    // An extraction that died with the server is reported as failed (its turn then fails too).
    let teacher_id: Option<i64> =
        sqlx::query_scalar("SELECT teacher_id FROM prep_sessions WHERE id = $1")
            .bind(session_id)
            .fetch_optional(db)
            .await?;
    if let Some(teacher_id) = teacher_id {
        tpl_extract::expire_stale(state, teacher_id).await?;
    }
    let open: Vec<(i64, i64)> = sqlx::query_as(&format!(
        "SELECT id, worksheet_id FROM prep_turns
          WHERE session_id = $1 AND status = '{STATUS_RUNNING}'
            AND kind = ANY($2) AND worksheet_id IS NOT NULL
            -- A run too old that made nothing died with its server: the stale rule below fails it.
            AND (created_at >= now() - make_interval(secs => $3)
                 OR (SELECT w.generated FROM worksheets w
                      WHERE w.id = prep_turns.worksheet_id))"
    ))
    .bind(session_id)
    .bind(TurnKind::names_where(TurnKind::is_worksheet_only))
    .bind(stale_after(state))
    .fetch_all(db)
    .await?;
    for (turn_id, worksheet_id) in open {
        let (jobs, running) = ws_ai::jobs(state, worksheet_id).await?;
        // No job yet: the worksheet was made but its generation is still being started (a
        // start that fails closes the turn itself).
        if !jobs.is_empty() && !running {
            let ended = jobs.iter().filter_map(|j| j.finished_at).max();
            if let Some(check) = finish_at(db, turn_id, Ok((None, None)), ended).await? {
                start_selfcheck(state, turn_id, check);
            }
        }
    }
    let kits: Vec<i64> = sqlx::query_scalar(&format!(
        "SELECT id FROM prep_turns
          WHERE session_id = $1 AND status = '{STATUS_RUNNING}' AND kind = $2
            AND worksheet_id IS NOT NULL"
    ))
    .bind(session_id)
    .bind(KIND_KIT)
    .fetch_all(db)
    .await?;
    for turn_id in kits {
        close_kit(state, turn_id).await?;
    }
    // What is finished was closed above, however late it is read; only what is left can be stale.
    // A turn that waited for its template's sample to be read by OCR counts from when the
    // extraction proper started (the waiting template keeps `extract_started_at` current).
    sqlx::query(&format!(
        "UPDATE prep_turns p SET status = '{STATUS_FAILED}', error = $2, finished_at = now()
          WHERE p.session_id = $1 AND p.status = '{STATUS_RUNNING}'
            AND GREATEST(p.created_at,
                         COALESCE((SELECT t.extract_started_at FROM worksheet_templates t
                                    WHERE t.id = p.template_id), p.created_at))
                < now() - make_interval(secs => $3)
            -- A turn whose job waits in the AI queue (or runs) is not stale: the queue's
            -- leases tell whether its server is alive.
            -- (Only while the queue is on: jobs left in it by an earlier run do not count.)
            AND NOT ($4 AND EXISTS (SELECT 1 FROM ai_jobs j
                             WHERE j.status IN ('queued', 'running')
                               AND ((j.ref_kind = '{REF_PREP_TURN}' AND j.ref_id = p.id)
                                 OR (j.ref_kind = '{REF_WORKSHEET}' AND j.ref_id = p.worksheet_id)
                                 OR (j.ref_kind = '{REF_WORKSHEET_TEMPLATE}'
                                     AND j.ref_id = p.template_id))))"
    ))
    .bind(session_id)
    .bind(MSG_STALE)
    .bind(stale_after(state))
    .bind(state.config.ai_queue_enabled)
    .execute(db)
    .await?;
    Ok(())
}

/// The worksheet a `chat` turn works on: the one of the latest turn that made a
/// worksheet (any kind: worksheet, assessment, comprehension, tiered or kit), if it still exists;
/// otherwise the worksheet the conversation was opened for, if it still exists.
pub async fn revise_target(db: &PgPool, session_id: i64) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT COALESCE(
                (SELECT t.worksheet_id FROM prep_turns t
                   JOIN worksheets w ON w.id = t.worksheet_id AND w.deleted_at IS NULL
                  WHERE t.session_id = $1
                    AND t.kind = ANY($2)
                  ORDER BY t.seq DESC LIMIT 1),
                (SELECT w.id FROM prep_sessions s
                   JOIN worksheets w ON w.id = s.source_worksheet_id AND w.deleted_at IS NULL
                  WHERE s.id = $1))",
    )
    .bind(session_id)
    .bind(TurnKind::names_where(TurnKind::is_worksheet))
    .fetch_one(db)
    .await
}

/// What [`open_for_worksheet`] answers: the conversation, and whether it was made just now.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Opened {
    pub session_id: i64,
    pub created: bool,
}

/// What a conversation opened for a worksheet starts with, read from the worksheet.
pub struct ForWorksheet<'a> {
    pub teacher_id: i64,
    pub worksheet_id: i64,
    pub title: &'a str,
    /// The worksheet's library material, if the teacher can still read it.
    pub material_id: Option<i64>,
    /// The worksheet's class, if it is still the teacher's.
    pub class_id: Option<i64>,
    /// The worksheet's unit ([`crate::unit_core::unit_of_worksheet`]), so that what is made from
    /// it in the conversation reads the same 單元想法.
    pub unit_id: Option<i64>,
    /// `usage_logs` `prep_session_created`, without `session_id` (added here).
    pub log: Value,
}

/// The conversation of a worksheet made outside one, made the first time the worksheet is opened
/// (#345). The worksheet row is locked first, so two requests at once make one conversation (the
/// second gets the first's); a worksheet whose conversation was deleted gets a new one. The new
/// conversation is the worksheet's (`worksheets.prep_session_id`: the chat may change it) and
/// remembers it (`prep_sessions.source_worksheet_id`). It takes the worksheet's `updated_at`, so
/// opening it does not move it in 我的備課. 404 for a worksheet that is not the teacher's.
pub async fn open_for_worksheet(db: &PgPool, new: ForWorksheet<'_>) -> AppResult<Opened> {
    let mut tx = db.begin().await?;
    let row: Option<(Option<i64>,)> = sqlx::query_as(
        "SELECT prep_session_id FROM worksheets
          WHERE id = $1 AND teacher_id = $2 AND deleted_at IS NULL
            FOR UPDATE",
    )
    .bind(new.worksheet_id)
    .bind(new.teacher_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((current,)) = row else {
        return Err(AppError::not_found("找不到這份學習單。"));
    };
    if let Some(id) = current {
        let live: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM prep_sessions
              WHERE id = $1 AND teacher_id = $2 AND deleted_at IS NULL",
        )
        .bind(id)
        .bind(new.teacher_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(session_id) = live {
            return Ok(Opened {
                session_id,
                created: false,
            });
        }
    }
    let session = insert(
        &mut *tx,
        NewSession {
            teacher_id: new.teacher_id,
            title: new.title,
            material_id: new.material_id,
            topic: None,
            class_id: new.class_id,
            template_id: None,
            options: &SessionOptions::default(),
            entry: None,
            source_worksheet_id: Some(new.worksheet_id),
            unit_id: new.unit_id,
        },
    )
    .await?;
    sqlx::query("UPDATE worksheets SET prep_session_id = $2 WHERE id = $1")
        .bind(new.worksheet_id)
        .bind(session.id)
        .execute(&mut *tx)
        .await?;
    // Opened, not worked on: 我的備課 keeps it where the worksheet was.
    sqlx::query(
        "UPDATE prep_sessions
            SET updated_at = (SELECT updated_at FROM worksheets WHERE id = $2)
          WHERE id = $1",
    )
    .bind(session.id)
    .bind(new.worksheet_id)
    .execute(&mut *tx)
    .await?;
    let mut log = new.log;
    log["session_id"] = serde_json::json!(session.id);
    crate::audit::log_usage(&mut *tx, new.teacher_id, "prep_session_created", log).await?;
    tx.commit().await?;
    Ok(Opened {
        session_id: session.id,
        created: true,
    })
}

// ---------------------------------------------------------------- what the API returns

#[derive(Debug, Clone, Serialize)]
pub struct Named {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClassInfo {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub id: i64,
    pub title: String,
    pub material: Option<Named>,
    pub topic: Option<String>,
    pub class: Option<ClassInfo>,
    pub template: Option<Named>,
    pub turn_count: i64,
    pub last_kind: Option<String>,
    /// Every kind of turn the session has, each once (a card is found under all of them).
    pub kinds: Vec<String>,
    /// The session's most recent worksheet (not deleted) and its latest version: what a card
    /// of 我的備課 draws the first page of (`GET /api/worksheets/:id/thumbnail`).
    pub preview_worksheet: Option<PreviewWorksheet>,
    /// Every worksheet the session's turns made that still exists, in turn order (`seq`): the
    /// ones 我的備課's 分享 lets the teacher pick from. The worksheet the conversation was
    /// opened for is not one of them.
    pub sheets: Vec<SessionSheet>,
    /// A few lines from the last turn for a card without a worksheet picture (≤200 chars).
    pub preview_text: Option<String>,
    /// The worksheet the conversation was opened for (用對話修改); `null` for one that makes its
    /// own worksheets.
    pub source_worksheet_id: Option<i64>,
    pub source_worksheet_entry: Option<String>,
    #[serde(skip)]
    teacher_id: i64,
    pub updated_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewWorksheet {
    pub id: i64,
    pub version_no: i32,
}

/// A worksheet one of the session's turns made (still there): what 我的備課's 分享 offers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSheet {
    pub id: i64,
    pub seq: i32,
    pub kind: String,
}

/// Longest `preview_text`, in characters.
const PREVIEW_CHARS: usize = 200;

/// The lines of a card's text preview from the last turn: an activity plan (the kit's too) is
/// its title and the first steps; 問 Manna (a chat turn, or an earlier ask) the question and the
/// start of the answer; anything else the request.
fn preview_text(row: &SummaryRow) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    match row.turn_kind.as_deref().and_then(TurnKind::parse) {
        Some(TurnKind::Activity | TurnKind::Kit) if row.plan_title.is_some() => {
            lines.extend(row.plan_title.clone());
            if let Some(Value::Array(steps)) = row.plan_steps.as_ref().map(|s| &s.0) {
                for (i, step) in steps.iter().filter_map(Value::as_str).enumerate() {
                    lines.push(format!("{}. {step}", i + 1));
                }
            }
        }
        Some(TurnKind::Ask | TurnKind::Chat) => {
            lines.extend(row.turn_request.clone());
            lines.extend(row.answer_start.clone());
        }
        Some(
            TurnKind::Worksheet
            | TurnKind::Assessment
            | TurnKind::Activity
            | TurnKind::Resources
            | TurnKind::Revise
            | TurnKind::Comprehension
            | TurnKind::Tiered
            | TurnKind::Vocabulary
            | TurnKind::Pattern
            | TurnKind::Kit,
        )
        | None => lines.extend(row.turn_request.clone()),
    }
    let text = lines
        .iter()
        .map(|l| collapse_ws(l))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() {
        return None;
    }
    Some(match text.char_indices().nth(PREVIEW_CHARS) {
        Some((end, _)) => text[..end].trim_end().to_string(),
        None => text,
    })
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: i64,
    title: String,
    material_id: Option<i64>,
    material_title: Option<String>,
    topic: Option<String>,
    class_id: Option<i64>,
    class_name: Option<String>,
    template_id: Option<i64>,
    template_title: Option<String>,
    turn_count: i64,
    last_kind: Option<String>,
    kinds: Vec<String>,
    preview_worksheet_id: Option<i64>,
    preview_version_no: Option<i32>,
    sheets: Json<Vec<SessionSheet>>,
    turn_kind: Option<String>,
    turn_request: Option<String>,
    plan_title: Option<String>,
    plan_steps: Option<Json<Value>>,
    answer_start: Option<String>,
    source_worksheet_id: Option<i64>,
    source_worksheet_entry: Option<String>,
    teacher_id: i64,
    updated_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
}

impl From<SummaryRow> for Summary {
    fn from(r: SummaryRow) -> Self {
        let preview_text = preview_text(&r);
        Self {
            id: r.id,
            title: r.title,
            material: r
                .material_id
                .zip(r.material_title)
                .map(|(id, title)| Named { id, title }),
            topic: r.topic,
            class: r
                .class_id
                .zip(r.class_name)
                .map(|(id, name)| ClassInfo { id, name }),
            template: r
                .template_id
                .zip(r.template_title)
                .map(|(id, title)| Named { id, title }),
            turn_count: r.turn_count,
            last_kind: r.last_kind,
            kinds: r.kinds,
            preview_worksheet: r
                .preview_worksheet_id
                .zip(r.preview_version_no)
                .map(|(id, version_no)| PreviewWorksheet { id, version_no }),
            sheets: r.sheets.0,
            preview_text,
            source_worksheet_id: r.source_worksheet_id,
            source_worksheet_entry: r.source_worksheet_entry,
            teacher_id: r.teacher_id,
            updated_at: r.updated_at,
            created_at: r.created_at,
        }
    }
}

const SUMMARY_SELECT: &str = "SELECT s.id, s.title, s.material_id, m.title AS material_title,
        s.topic, s.class_id, c.name AS class_name, s.template_id, t.title AS template_title,
        (SELECT COUNT(*) FROM prep_turns x WHERE x.session_id = s.id) AS turn_count,
        (SELECT x.kind FROM prep_turns x WHERE x.session_id = s.id
          ORDER BY x.seq DESC LIMIT 1) AS last_kind,
        ARRAY(SELECT DISTINCT x.kind FROM prep_turns x WHERE x.session_id = s.id ORDER BY 1) AS kinds,
        COALESCE(pw.id, sw.id) AS preview_worksheet_id,
        CASE WHEN pw.id IS NOT NULL THEN pw.version_no ELSE sw.version_no END
            AS preview_version_no,
        COALESCE((SELECT jsonb_agg(jsonb_build_object('id', w.id, 'seq', x.seq, 'kind', x.kind)
                                   ORDER BY x.seq)
                    FROM prep_turns x JOIN worksheets w ON w.id = x.worksheet_id
                   WHERE x.session_id = s.id AND w.deleted_at IS NULL AND x.kind = ANY($2)),
                 '[]'::jsonb) AS sheets,
        lt.kind AS turn_kind, left(lt.request, 300) AS turn_request,
        left(lt.result ->> 'title', 120) AS plan_title,
        jsonb_path_query_array(lt.result, '$.steps[0 to 2].title') AS plan_steps,
        left(lt.result ->> 'answer', 300) AS answer_start,
        s.source_worksheet_id, sw.entry AS source_worksheet_entry, s.teacher_id,
        GREATEST(s.updated_at, COALESCE(wu.at, s.updated_at)) AS updated_at, s.created_at
   FROM prep_sessions s
   LEFT JOIN materials m ON m.id = s.material_id
   LEFT JOIN classes c ON c.id = s.class_id
   LEFT JOIN worksheet_templates t ON t.id = s.template_id
   -- The newest worksheet of the session that still exists, and its latest version.
   LEFT JOIN LATERAL (
        SELECT w.id, (SELECT MAX(v.version_no) FROM worksheet_versions v
                       WHERE v.worksheet_id = w.id) AS version_no
          FROM prep_turns x JOIN worksheets w ON w.id = x.worksheet_id
         WHERE x.session_id = s.id AND w.deleted_at IS NULL
         ORDER BY x.seq DESC LIMIT 1) pw ON TRUE
   -- Without one: the worksheet the conversation was opened for, if it still exists.
   LEFT JOIN LATERAL (
        SELECT w.id, w.entry, (SELECT MAX(v.version_no) FROM worksheet_versions v
                       WHERE v.worksheet_id = w.id) AS version_no
          FROM worksheets w
         WHERE w.id = s.source_worksheet_id AND w.deleted_at IS NULL) sw ON TRUE
   -- The last turn: the text of a card without a worksheet picture.
   LEFT JOIN LATERAL (
        SELECT x.kind, x.request, x.result FROM prep_turns x
         WHERE x.session_id = s.id ORDER BY x.seq DESC LIMIT 1) lt ON TRUE
   -- When one of its worksheets was last changed: editing it moves the conversation up.
   LEFT JOIN LATERAL (
        SELECT MAX(w.updated_at) AS at FROM worksheets w
         WHERE w.prep_session_id = s.id AND w.deleted_at IS NULL) wu ON TRUE";

/// The teacher's sessions, newest first by the later of their own `updated_at` and their
/// worksheets'.
pub async fn list(db: &PgPool, teacher_id: i64) -> sqlx::Result<Vec<Summary>> {
    let rows: Vec<SummaryRow> = sqlx::query_as(&format!(
        "{SUMMARY_SELECT} WHERE s.teacher_id = $1 AND s.deleted_at IS NULL
          ORDER BY updated_at DESC, s.id DESC"
    ))
    .bind(teacher_id)
    .bind(TurnKind::names_where(TurnKind::is_worksheet))
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Summary::from).collect())
}

pub async fn summary(db: &PgPool, id: i64) -> AppResult<Summary> {
    let row: Option<SummaryRow> = sqlx::query_as(&format!("{SUMMARY_SELECT} WHERE s.id = $1"))
        .bind(id)
        .bind(TurnKind::names_where(TurnKind::is_worksheet))
        .fetch_optional(db)
        .await?;
    row.map(Summary::from)
        .ok_or_else(|| AppError::not_found(MSG_NOT_FOUND))
}

#[derive(Debug, Clone, Serialize)]
pub struct TurnWorksheet {
    pub id: i64,
    pub title: String,
    pub version_no: i32,
    pub running: bool,
}

/// The worksheet a conversation was opened for, as it is now, and how it was made.
#[derive(Debug, Clone, Serialize)]
pub struct SourceWorksheet {
    #[serde(flatten)]
    pub worksheet: TurnWorksheet,
    /// `worksheets.entry`: `lesson` (逐步設計), `draft_review` (初稿檢核), `direct`,
    /// `community_remix`, …
    pub entry: Option<String>,
    pub draft_review: Option<super::draft_review::origin::DraftReviewRef>,
}

/// The template a `worksheet` turn follows, as it is now: while it is `extracting` the turn
/// waits for it and has no worksheet yet.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TurnTemplate {
    pub id: i64,
    pub title: String,
    /// `extracting` | `ready` | `failed`
    pub status: String,
}

/// OCR progress of the sample a waiting turn's template is made from.
#[derive(Debug, Clone, Copy, Serialize, sqlx::FromRow)]
pub struct TurnOcr {
    pub done_pages: i32,
    pub total_pages: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Turn {
    pub id: i64,
    pub seq: i32,
    pub kind: TurnKind,
    pub request: String,
    pub status: String,
    pub error: Option<String>,
    pub worksheet: Option<TurnWorksheet>,
    /// `worksheet` turns that follow a template; `null` otherwise (or once it is deleted).
    pub template: Option<TurnTemplate>,
    pub result: Option<Value>,
    pub interaction_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    /// The pictures the teacher attached to the request (`[]` without any).
    pub images: Vec<crate::request_images::PrepImage>,
    /// `"ocr"` while the turn waits for its worksheet sample to be read by OCR
    /// (「Manna 正在辨識掃描檔（3／8 頁）」); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ocr: Option<TurnOcr>,
    /// The latest SIOP 自我檢核 of a turn whose output is checked (`null` while it has none:
    /// the turn is running or failed, or was made before the check existed); absent for the
    /// other kinds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub siop_check: Option<Option<SiopCheck>>,
    /// The turn's steps (docs/API.md「產生進度」): its own, its worksheet's, its SIOP 自我檢核;
    /// `null` for 找教學資源／直接問 AI and for turns made before progress was kept.
    pub progress: Option<Progress>,
    /// 課堂活動與教學套件: when the teacher last edited the plan (#351); absent until then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_edited_at: Option<DateTime<Utc>>,
    /// 模型盲測 (#615): whether this turn ran with a compared model (no id, no name: for the
    /// 滿意度 question, #616).
    pub compared: bool,
    /// 滿意度調查 (#616): whether this turn's result can be rated (a compared, `done` result
    /// turn); `false` for every other turn.
    pub rateable: bool,
    /// 滿意度調查 (#616): the teacher's rating of this turn once the question was shown or a
    /// score was saved; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<super::rating::Rating>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Session {
    #[serde(flatten)]
    pub summary: Summary,
    /// The worksheet the conversation was opened for, as it is now (`null` without one, or once
    /// it is deleted): the pane shows it until a turn makes another, and a chat turn without a
    /// `worksheet_id` changes it while no turn made one.
    pub source_worksheet: Option<SourceWorksheet>,
    pub turns: Vec<Turn>,
    pub running: bool,
    pub next: Vec<&'static str>,
    /// 出題選項, without the keys that are not set (`{}` when none is).
    pub options: SessionOptions,
    /// How many paragraphs the session's material has (`null` without one).
    pub material_paragraphs: Option<i32>,
    /// With a 只選要用的段落 selection: how many of its paragraphs are still in the material
    /// (the ones the turns work with); `null` when every paragraph is used.
    pub material_selected: Option<i32>,
    /// Set while the material is a platform exam paper.
    pub material_exam: Option<MaterialExam>,
    /// 模型盲測 (#615): whether new turns of this session are compared (the page says
    /// 目前正在比較不同的 AI 模型…).`false` outside a round.
    pub comparing: bool,
}

/// The turns' worksheets that are not deleted, by id, read together whatever their number.
async fn turn_worksheets(
    state: &AppState,
    ids: &[i64],
) -> sqlx::Result<HashMap<i64, TurnWorksheet>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(i64, String, i32)> = sqlx::query_as(
        "SELECT w.id, w.title, v.version_no FROM worksheets w
           JOIN LATERAL (SELECT version_no FROM worksheet_versions
                          WHERE worksheet_id = w.id ORDER BY version_no DESC LIMIT 1) v ON TRUE
          WHERE w.id = ANY($1) AND w.deleted_at IS NULL",
    )
    .bind(ids)
    .fetch_all(&state.db)
    .await?;
    let found: Vec<i64> = rows.iter().map(|r| r.0).collect();
    let running = ws_ai::running(state, &found).await?;
    Ok(rows
        .into_iter()
        .map(|(id, title, version_no)| {
            let running = running.contains(&id);
            (
                id,
                TurnWorksheet {
                    id,
                    title,
                    version_no,
                    running,
                },
            )
        })
        .collect())
}

/// The OCR progress of the samples of these templates that are extracting while that OCR
/// runs, by template.
async fn turn_ocrs(db: &PgPool, template_ids: &[i64]) -> sqlx::Result<HashMap<i64, TurnOcr>> {
    if template_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(i64, i32, i32)> = sqlx::query_as(&format!(
        "SELECT t.id, m.ocr_done_pages, m.ocr_total_pages
           FROM worksheet_templates t JOIN materials m ON m.id = t.source_material_id
          WHERE t.id = ANY($1) AND t.status = '{}' AND m.ocr_status IN ('queued', 'running')",
        tpl_store::STATUS_EXTRACTING
    ))
    .bind(template_ids)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, done_pages, total_pages)| {
            (
                id,
                TurnOcr {
                    done_pages,
                    total_pages,
                },
            )
        })
        .collect())
}

async fn turn_templates(db: &PgPool, ids: &[i64]) -> sqlx::Result<HashMap<i64, TurnTemplate>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<TurnTemplate> =
        sqlx::query_as("SELECT id, title, status FROM worksheet_templates WHERE id = ANY($1)")
            .bind(ids)
            .fetch_all(db)
            .await?;
    Ok(rows.into_iter().map(|t| (t.id, t)).collect())
}

// ---------------------------------------------------------------- progress (docs/API.md「產生進度」)

const L_KIT_WORKSHEET: &str = "做差異化學習單";
const NOTE_OCR: &str = "辨識掃描檔";

/// The sample a template turn reads before its worksheet exists (OCR pages counted).
fn sample_step(r: &TurnRow, ocr: Option<TurnOcr>) -> Step {
    let mut step = Step::new(progress::SAMPLE, progress::L_SAMPLE);
    if r.worksheet_id.is_some() {
        step.status = StepStatus::Done;
    } else if r.status == STATUS_RUNNING {
        step.status = StepStatus::Running;
        if let Some(o) = ocr {
            step.note = Some(NOTE_OCR.to_string());
            step.count = Some(progress::Count {
                done: usize::try_from(o.done_pages).unwrap_or(0),
                total: usize::try_from(o.total_pages).unwrap_or(0),
            });
        }
    } else {
        step.status = StepStatus::Failed;
        step.message = r.error.clone();
    }
    step
}

/// The SIOP 自我檢核 of a checked turn: to come while the turn runs, then as its latest check
/// is (nothing for a turn that has none once it is over).
fn siop_step(r: &TurnRow, check: Option<&SiopCheck>) -> Option<Step> {
    let mut step = Step::new(progress::SIOP, progress::L_SIOP);
    match check {
        None if r.status == STATUS_RUNNING => {}
        None => return None,
        Some(c) => match c.status.as_str() {
            STATUS_RUNNING => step.status = StepStatus::Running,
            STATUS_DONE => step.status = StepStatus::Done,
            _ => {
                step.status = StepStatus::Failed;
                step.message = c.error.clone();
            }
        },
    }
    Some(step)
}

/// How long after a turn ends its progress is still returned: long enough for a page that
/// watched the run to see how it ended (all done for a moment, or the failed step) on the
/// next poll or two.
const PROGRESS_AFTER_SECS: i64 = 60;

/// A turn that made a worksheet may still have pictures being drawn after it ended: its
/// progress is returned until no picture of its run can still be open (the picture jobs' stale
/// limit: two timeouts and some slack, about eight minutes with the default timeout).
fn pictures_window_secs(state: &AppState) -> i64 {
    if state.images.enabled() {
        (crate::worksheet::images::stale_after(state) as i64).max(PROGRESS_AFTER_SECS)
    } else {
        PROGRESS_AFTER_SECS
    }
}

/// Whether a turn's progress is worth reading: it runs, its SIOP 自我檢核 runs, or it ended
/// recently enough for the page to show the end (or for its pictures to be drawn). The page
/// shows no panel for a run that was already over when it loaded, so every other turn gets
/// `progress: null` without a query: a long session costs no more per poll than a short one.
fn wants_progress(
    r: &TurnRow,
    check: Option<&SiopCheck>,
    now: DateTime<Utc>,
    pictures_window: i64,
) -> bool {
    if r.status == STATUS_RUNNING || check.is_some_and(|c| c.status == STATUS_RUNNING) {
        return true;
    }
    let Some(finished) = r.finished_at else {
        return false;
    };
    let window = if r.worksheet_id.is_some() {
        pictures_window
    } else {
        PROGRESS_AFTER_SECS
    };
    now.signed_duration_since(finished).num_seconds() <= window
}

/// A turn's steps: the ones it runs itself (`prep_turns.progress`), its worksheet's first run
/// (`ws`: read for all the session's turns at once, [`ws_ai::runs_steps`]; a later
/// regeneration of that worksheet is the worksheet's own), the sample a template turn waits
/// for, and its SIOP 自我檢核. A turn that failed says where. `None` when there is nothing to
/// show from: 找教學資源、直接問 AI, and turns or worksheets made before progress was kept.
fn turn_progress(
    r: &TurnRow,
    ws: Option<(Vec<Step>, bool)>,
    ocr: Option<TurnOcr>,
    check: Option<&SiopCheck>,
) -> Option<Progress> {
    let kind = r.kind;
    let running = r.status == STATUS_RUNNING;
    let mut open = running;
    let own: Option<Vec<Step>> = r
        .progress
        .clone()
        .and_then(|v| serde_json::from_value::<Stored>(v).ok())
        .filter(|s| !s.steps.is_empty())
        .map(|mut s| {
            // Work that died with the server: its turn went stale.
            if !running && !s.finished {
                s.settle(Some(r.error.as_deref().unwrap_or(MSG_STALE)));
            }
            s.steps
        });
    let ws_steps: Option<Vec<Step>> = ws.map(|(steps, ws_open)| {
        open |= ws_open;
        steps
    });
    let mut steps: Vec<Step> = match kind {
        TurnKind::Activity | TurnKind::Revise | TurnKind::Chat => own?,
        TurnKind::Kit => {
            let own = own?;
            match ws_steps {
                Some(ws) => progress::merge(own, ws),
                // The worksheet could not be made: that is where the kit failed.
                None if r.worksheet_id.is_none() => {
                    let mut list = own;
                    list.push(Step::new("worksheet", L_KIT_WORKSHEET));
                    list
                }
                None => own,
            }
        }
        TurnKind::Worksheet
        | TurnKind::Assessment
        | TurnKind::Comprehension
        | TurnKind::Tiered
        | TurnKind::Vocabulary
        | TurnKind::Pattern => {
            let mut list = Vec::new();
            if kind == TurnKind::Worksheet && r.template_id.is_some() {
                list.push(sample_step(r, ocr));
            }
            match (r.worksheet_id, ws_steps) {
                (Some(_), Some(ws)) => list.extend(ws),
                // A worksheet from before progress was kept, or deleted since.
                (Some(_), None) => return None,
                (None, _) if list.is_empty() => return None,
                (None, _) => {}
            }
            list
        }
        TurnKind::Resources | TurnKind::Ask => return None,
    };
    if selfcheck::is_checked(kind) {
        steps.extend(siop_step(r, check));
    }
    if r.status == STATUS_FAILED {
        let message = r.error.as_deref().unwrap_or("這一步沒有成功。");
        return Progress::failed(steps, message);
    }
    Progress::of(steps, open)
}

/// While a running turn's job (or its worksheet's) waits in the AI queue, its progress says where
/// it stands. A short turn that has no progress of its own gets a one-step one for the wait.
async fn queue_progress(state: &AppState, turn: &mut Turn) -> sqlx::Result<()> {
    let mut info = crate::queue::info_for_ref(state, REF_PREP_TURN, turn.id).await?;
    if info.is_none() {
        if let Some(w) = &turn.worksheet {
            info = crate::queue::info_for_ref(state, REF_WORKSHEET, w.id).await?;
        }
    }
    let Some(info) = info else {
        return Ok(());
    };
    let progress = turn.progress.get_or_insert_with(|| Progress {
        steps: vec![Step::new("wait", "等待處理").with_status(StepStatus::Running)],
        current: Some(0),
        status: RunStatus::Running,
        queue: None,
        estimate_secs: None,
    });
    progress.queue = Some(info);
    Ok(())
}

/// The whole session, brought up to date first.
pub async fn session(state: &AppState, id: i64) -> AppResult<Session> {
    refresh(state, id).await?;
    selfcheck::expire_stale(state, id).await?;
    let summary = summary(&state.db, id).await?;
    let rows = turns(&state.db, id).await?;
    let mut checks = selfcheck::latest_of_session(&state.db, id).await?;
    for check in checks.values_mut() {
        selfcheck::with_queue(state, check).await?;
    }
    let now = Utc::now();
    let pictures_window = pictures_window_secs(state);
    let mut pending: Vec<(Turn, Option<TurnRow>)> = Vec::with_capacity(rows.len());
    let turn_ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let mut attached = crate::request_images::for_turns(&state.db, &turn_ids).await?;
    let mut ratings = super::rating::for_turns(&state.db, &turn_ids).await?;
    let mut latest_content: HashMap<i64, Option<crate::worksheet::Content>> = HashMap::new();
    // The turns' worksheets, templates and OCR progress, each read once for all of them.
    let ids = |f: fn(&TurnRow) -> Option<i64>| -> Vec<i64> {
        let mut v: Vec<i64> = rows.iter().filter_map(f).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let mut wanted_sheets = ids(|r| r.worksheet_id);
    if let Some(source) = summary.source_worksheet_id {
        wanted_sheets.push(source);
    }
    let worksheets = turn_worksheets(state, &wanted_sheets).await?;
    let source_worksheet = match summary
        .source_worksheet_id
        .and_then(|id| worksheets.get(&id).cloned())
    {
        Some(worksheet) => {
            let entry = summary.source_worksheet_entry.clone();
            let draft_review = if entry.as_deref() == Some("draft_review") {
                super::draft_review::origin::of_worksheet(
                    &state.db,
                    worksheet.id,
                    summary.teacher_id,
                )
                .await?
            } else {
                None
            };
            Some(SourceWorksheet {
                worksheet,
                entry,
                draft_review,
            })
        }
        None => None,
    };
    let templates = turn_templates(&state.db, &ids(|r| r.template_id)).await?;
    let waiting = ids(|r| {
        (r.status == STATUS_RUNNING && r.worksheet_id.is_none())
            .then_some(r.template_id)
            .flatten()
    });
    let ocrs = turn_ocrs(&state.db, &waiting).await?;
    for mut r in rows {
        // 「這一輪的修改目前還能整輪復原」: the blocks it changed are still as it left them;
        // when they are not, `undo_blocked` says so (the card explains it and points to 版本紀錄).
        if r.kind == TurnKind::Chat && r.result.as_ref().is_some_and(|v| v["undoable"] == true) {
            let ws_id = r
                .chat_undo
                .as_ref()
                .and_then(|u| u["worksheet_id"].as_i64());
            let content = match ws_id {
                Some(id) => match latest_content.get(&id).cloned() {
                    Some(c) => c,
                    None => {
                        let c = ws_store::latest(&state.db, id)
                            .await
                            .ok()
                            .map(|v| v.content);
                        latest_content.insert(id, c.clone());
                        c
                    }
                },
                None => None,
            };
            let ok = match (&content, &r.chat_undo) {
                (Some(c), Some(u)) => super::chat::still_undoable(c, u),
                _ => false,
            };
            if !ok {
                if let Some(result) = r.result.as_mut() {
                    result["undoable"] = serde_json::json!(false);
                    result["undo_blocked"] = serde_json::json!(true);
                }
            }
        }
        let worksheet = r.worksheet_id.and_then(|id| worksheets.get(&id).cloned());
        let template = r.template_id.and_then(|id| templates.get(&id).cloned());
        let ocr = match (r.template_id, r.status == STATUS_RUNNING, r.worksheet_id) {
            (Some(t), true, None) => ocrs.get(&t).copied(),
            _ => None,
        };
        let siop_check = selfcheck::is_checked(r.kind).then(|| checks.remove(&r.id));
        // Only the turns whose progress the page can use keep their row for it (below).
        let keep = wants_progress(
            &r,
            siop_check.as_ref().and_then(Option::as_ref),
            now,
            pictures_window,
        )
        .then(|| r.clone());
        let rateable = super::rating::rateable(r.kind, &r.status, r.blind_model_id.is_some());
        let turn = Turn {
            id: r.id,
            seq: r.seq,
            kind: r.kind,
            request: r.request,
            // A kit's failed plan is only reported once the turn is closed.
            error: if r.status == STATUS_RUNNING {
                None
            } else {
                r.error
            },
            status: r.status,
            worksheet,
            template,
            result: r.result,
            interaction_id: r.interaction_id,
            created_at: r.created_at,
            finished_at: r.finished_at,
            images: attached.remove(&r.id).unwrap_or_default(),
            phase: ocr.map(|_| "ocr"),
            ocr,
            siop_check,
            progress: None,
            plan_edited_at: r.plan_edited_at,
            compared: r.blind_model_id.is_some(),
            rateable,
            rating: ratings.remove(&r.id),
        };
        pending.push((turn, keep));
    }
    // The worksheets' first runs, for all those turns in one read.
    let wanted: Vec<ws_ai::RunRef> = pending
        .iter()
        .filter_map(|(t, keep)| {
            let r = keep.as_ref()?;
            let w = t.worksheet.as_ref()?;
            r.kind.is_worksheet().then_some(ws_ai::RunRef {
                worksheet_id: w.id,
                run_no: 1,
                running: w.running,
            })
        })
        .collect();
    let mut ws_runs = ws_ai::runs_steps(state, &wanted).await?;
    let mut out = Vec::with_capacity(pending.len());
    for (mut turn, keep) in pending {
        if let Some(r) = keep {
            let ws = turn.worksheet.as_ref().and_then(|w| ws_runs.remove(&w.id));
            turn.progress = turn_progress(
                &r,
                ws,
                turn.ocr,
                turn.siop_check.as_ref().and_then(Option::as_ref),
            );
        }
        // A worksheet being made in this turn: its progress says about how long it takes (#547).
        if turn.status == STATUS_RUNNING {
            if let Some(w) = &turn.worksheet {
                if let Some(p) = turn.progress.as_mut() {
                    p.estimate_secs =
                        crate::worksheet::ai::jobs::estimate_secs(&state.db, w.id).await?;
                }
            }
        }
        if turn.status == STATUS_RUNNING && state.config.ai_queue_enabled {
            queue_progress(state, &mut turn).await?;
        }
        // A done turn whose SIOP check waits in the queue: its progress says so.
        if let (Some(p), Some(Some(check))) = (&mut turn.progress, &turn.siop_check) {
            if p.queue.is_none() && p.status == RunStatus::Running {
                p.queue = check.queue.clone();
            }
        }
        out.push(turn);
    }
    let running = out.iter().any(|t| t.status == STATUS_RUNNING);
    // No follow-up is suggested: 差異化學習單 is an action on the worksheet itself (#632).
    let next = Vec::new();
    let options: Option<Json<SessionOptions>> =
        sqlx::query_scalar("SELECT options FROM prep_sessions WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    let options = options.map(|o| o.0).unwrap_or_default();
    let (material_paragraphs, material_selected) =
        material_counts(&state.db, id, &options.paragraph_ids).await?;
    let comparing = crate::blind::comparing(&state.db, id).await?;
    let material_id = summary.material.as_ref().map(|m| m.id);
    let material_exam =
        exam_files::of_selection(&state.db, material_id, &options.paragraph_ids).await?;
    Ok(Session {
        summary,
        source_worksheet,
        turns: out,
        running,
        next,
        options,
        material_paragraphs,
        material_selected,
        material_exam,
        comparing,
    })
}

/// `(paragraphs of the session's material, how many of the selected ids are in it)`; the second
/// is `None` without a selection or when none of its ids is left. Without a selection the first
/// is what the session uses: all paragraphs but an exam paper's cover text.
async fn material_counts(
    db: &PgPool,
    session_id: i64,
    selected: &[String],
) -> sqlx::Result<(Option<i32>, Option<i32>)> {
    let row: Option<(i32, i64, i64)> = sqlx::query_as(
        "SELECT jsonb_array_length(m.paragraphs)::int,
                (SELECT COUNT(*) FROM jsonb_array_elements(m.paragraphs) e
                  WHERE e ->> 'id' = ANY($2)),
                (SELECT COUNT(*) FROM jsonb_array_elements(m.paragraphs) e
                  WHERE e ->> 'front' IS DISTINCT FROM 'true')
           FROM prep_sessions s JOIN materials m ON m.id = s.material_id
          WHERE s.id = $1",
    )
    .bind(session_id)
    .bind(selected)
    .fetch_optional(db)
    .await?;
    Ok(match row {
        Some((total, chosen, not_front)) => counts(total, chosen, not_front, selected.is_empty()),
        None => (None, None),
    })
}

/// The counts of [`material_counts`] from the material's paragraph numbers: `total` all,
/// `chosen` of the selected ids, `not_front` without the cover text (an empty selection means
/// those, or all when every paragraph is cover text).
fn counts(
    total: i32,
    chosen: i64,
    not_front: i64,
    no_selection: bool,
) -> (Option<i32>, Option<i32>) {
    // A selection none of whose ids is left falls back to the default, as the session does.
    let no_selection = no_selection || chosen == 0;
    let used = if no_selection && not_front > 0 {
        not_front as i32
    } else {
        total
    };
    (
        Some(used),
        (!no_selection && chosen > 0).then_some(chosen as i32),
    )
}

/// The generation of this worksheet is over, so the turns that waited for it are closed
/// now, not when the conversation is next opened.
pub async fn refresh_waiting_on(state: &AppState, worksheet_id: i64) -> AppResult<()> {
    let session_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT session_id FROM prep_turns WHERE worksheet_id = $1 AND status = 'running'",
    )
    .bind(worksheet_id)
    .fetch_all(&state.db)
    .await?;
    for session_id in session_ids {
        refresh(state, session_id).await?;
    }
    Ok(())
}

/// A prep turn that was waiting for this worksheet's generation ends with it.
pub async fn fail_turns_waiting_on(db: &PgPool, worksheet_id: i64, message: &str) {
    let turns: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM prep_turns WHERE worksheet_id = $1 AND status = 'running'",
    )
    .bind(worksheet_id)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    for turn_id in turns {
        let _ = finish(db, turn_id, Err(message.into())).await;
    }
}

#[cfg(test)]
mod counts_tests {
    use super::counts;

    #[test]
    fn no_selection_counts_all_but_the_cover_text() {
        assert_eq!(counts(10, 0, 8, true), (Some(8), None));
        // every paragraph is cover text: all of them are used
        assert_eq!(counts(3, 0, 0, true), (Some(3), None));
        assert_eq!(counts(10, 0, 10, true), (Some(10), None));
    }

    #[test]
    fn a_selection_keeps_the_whole_material_as_total() {
        assert_eq!(counts(10, 2, 8, false), (Some(10), Some(2)));
        // none of the selected ids is left: the default again
        assert_eq!(counts(10, 0, 8, false), (Some(8), None));
    }
}
