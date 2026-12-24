//! The `worksheet_jobs` rows, the progress read from them and the lifecycle of a run.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::ai::pipeline::{self, AiContextItem};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::progress::{self, Progress, Sink, Step, Stored, Tracker};
use crate::queue::handlers::REF_WORKSHEET;
use crate::worksheet::store::{self};
use crate::AppState;

use super::{Run, RunInput, MSG_STALE};

// ---------------------------------------------------------------- jobs

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobStep {
    Tasks,
    Warmup,
    Scaffolds,
    ExitTicket,
    Template,
    Bloom,
    BloomCheck,
    Versions,
    /// 單字學習單: everything about the teacher's words.
    Words,
    /// 句型學習單: everything the model writes for it.
    Pattern,
}

impl JobStep {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tasks => "tasks",
            Self::Warmup => "warmup",
            Self::Scaffolds => "scaffolds",
            Self::ExitTicket => "exit_ticket",
            Self::Template => "template",
            Self::Bloom => "bloom",
            Self::BloomCheck => "bloom_check",
            Self::Versions => "differentiate",
            Self::Words => "words",
            Self::Pattern => "pattern",
        }
    }

    pub fn parse(step: &str) -> Option<Self> {
        match step {
            "tasks" => Some(Self::Tasks),
            "warmup" => Some(Self::Warmup),
            "scaffolds" => Some(Self::Scaffolds),
            "exit_ticket" => Some(Self::ExitTicket),
            "template" => Some(Self::Template),
            "bloom" => Some(Self::Bloom),
            "bloom_check" => Some(Self::BloomCheck),
            "differentiate" => Some(Self::Versions),
            "words" => Some(Self::Words),
            "pattern" => Some(Self::Pattern),
            _ => None,
        }
    }
}

pub(super) type JobRow = (String, i64, Option<String>, String, i64);

pub(super) fn step_ids(rows: &[JobRow]) -> HashMap<JobStep, i64> {
    rows.iter()
        .filter_map(|(step, id, ..)| Some((JobStep::parse(step)?, *id)))
        .collect()
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Job {
    pub id: i64,
    pub worksheet_id: i64,
    pub run_no: i32,
    pub step: String,
    pub block_id: Option<String>,
    pub status: String,
    pub outcome: Option<String>,
    pub phase: String,
    pub message: Option<String>,
    pub interaction_id: Option<i64>,
    pub context: Value,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

/// Jobs still open long after their calls must have timed out died with the server (each row
/// judged alone, so one query serves any number of worksheets).
pub(super) async fn expire_stale(state: &AppState, worksheet_ids: &[i64]) -> sqlx::Result<()> {
    let stale_after = (state.ai.longest_timeout_secs() * 8 + 60) as f64;
    sqlx::query(&format!(
        "UPDATE worksheet_jobs w
            SET status = 'done', outcome = 'error', message = $2, finished_at = now()
          WHERE w.worksheet_id = ANY($1) AND w.status <> 'done'
            AND w.created_at < now() - make_interval(secs => $3)
            AND NOT ($4 AND EXISTS (SELECT 1 FROM ai_jobs j
                             WHERE j.ref_kind = '{REF_WORKSHEET}' AND j.ref_id = w.worksheet_id
                               AND j.status IN ('queued', 'running')))"
    ))
    .bind(worksheet_ids)
    .bind(MSG_STALE)
    .bind(stale_after)
    .bind(state.config.ai_queue_enabled)
    .execute(&state.db)
    .await?;
    Ok(())
}

/// The jobs of the most recent run, in order, and whether any is still open.
pub async fn jobs(state: &AppState, worksheet_id: i64) -> sqlx::Result<(Vec<Job>, bool)> {
    expire_stale(state, &[worksheet_id]).await?;
    let jobs: Vec<Job> = sqlx::query_as(
        "SELECT id, worksheet_id, run_no, step, block_id, status, outcome, phase, message,
                interaction_id, context, started_at, finished_at
           FROM worksheet_jobs
          WHERE worksheet_id = $1
            AND run_no = (SELECT MAX(run_no) FROM worksheet_jobs WHERE worksheet_id = $1)
          ORDER BY id",
    )
    .bind(worksheet_id)
    .fetch_all(&state.db)
    .await?;
    let running = jobs.iter().any(|j| j.status != "done");
    Ok((jobs, running))
}

/// Whether the worksheet's most recent run still has an open job.
pub async fn is_running(state: &AppState, worksheet_id: i64) -> sqlx::Result<bool> {
    Ok(!running(state, &[worksheet_id]).await?.is_empty())
}

/// Refuses with a 409 while the worksheet is running; `then` ends the sentence, e.g.
/// 「Manna 正在產生這份學習單，好了之後再換教材。」.
pub async fn ensure_not_running(state: &AppState, worksheet_id: i64, then: &str) -> AppResult<()> {
    if is_running(state, worksheet_id).await? {
        return Err(AppError::Conflict(format!(
            "Manna 正在產生這份學習單，好了之後再{then}。"
        )));
    }
    Ok(())
}

/// Of these worksheets, the ones whose most recent run still has an open job ([`jobs`]' flag
/// for all of them in two queries).
pub async fn running(state: &AppState, worksheet_ids: &[i64]) -> sqlx::Result<HashSet<i64>> {
    if worksheet_ids.is_empty() {
        return Ok(HashSet::new());
    }
    expire_stale(state, worksheet_ids).await?;
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT j.worksheet_id FROM worksheet_jobs j
          WHERE j.worksheet_id = ANY($1) AND j.status <> 'done'
            AND j.run_no = (SELECT MAX(run_no) FROM worksheet_jobs
                             WHERE worksheet_id = j.worksheet_id)",
    )
    .bind(worksheet_ids)
    .fetch_all(&state.db)
    .await?;
    Ok(ids.into_iter().collect())
}

/// Whether a run may draw pictures: its blocks can ask for picture slots and the pictures can
/// be stored. (Whether they do is known later: the step goes when nothing is queued.)
pub(super) fn may_draw(state: &AppState) -> bool {
    state.images.enabled() && state.storage.is_some()
}

/// The pictures step, when the run may draw pictures; `asked`: the teacher asked for one, so
/// the step does not say it may come to nothing.
pub(super) fn pictures_step(state: &AppState, asked: bool) -> Option<Step> {
    let label = if asked {
        progress::L_PICTURES
    } else {
        progress::L_PICTURES_MAYBE
    };
    may_draw(state).then(|| Step::new(progress::PICTURES, label))
}

/// Starts the progress of run `run_no` of a worksheet: reading the material, then `steps`.
async fn open_progress(
    state: &AppState,
    worksheet_id: i64,
    run_no: i32,
    steps: impl IntoIterator<Item = Step>,
) -> Arc<Tracker> {
    let mut list = vec![Step::new(progress::READ, progress::L_READ)];
    list.extend(steps);
    Tracker::open(
        Sink::Worksheet(state.db.clone(), worksheet_id),
        run_no,
        list,
    )
    .await
}

/// The steps of the worksheet's run `run_no` and whether its work is still going: as stored,
/// a run that died with the server (its jobs closed, its steps never settled) settled as
/// failed, and the pictures read from the rows the run queued. `None` when the run has no
/// stored steps (it was made before they were kept, or a later run replaced them).
pub async fn run_steps(
    state: &AppState,
    worksheet_id: i64,
    run_no: i32,
    running: bool,
) -> sqlx::Result<Option<(Vec<Step>, bool)>> {
    let wanted = [RunRef {
        worksheet_id,
        run_no,
        running,
    }];
    Ok(runs_steps(state, &wanted).await?.remove(&worksheet_id))
}

/// One run whose steps are asked for: run `run_no` of a worksheet, and whether its jobs are
/// still open.
#[derive(Debug, Clone, Copy)]
pub struct RunRef {
    pub worksheet_id: i64,
    pub run_no: i32,
    pub running: bool,
}

/// [`run_steps`] for several worksheets at once, in at most two queries whatever their number
/// (the stored steps, then the pictures still being drawn), so a page that polls many of them
/// does not cost a query each. Worksheets without steps for their run are left out.
pub async fn runs_steps(
    state: &AppState,
    wanted: &[RunRef],
) -> sqlx::Result<HashMap<i64, (Vec<Step>, bool)>> {
    let mut out = HashMap::new();
    if wanted.is_empty() {
        return Ok(out);
    }
    let db = &state.db;
    let ids: Vec<i64> = wanted.iter().map(|w| w.worksheet_id).collect();
    let rows: Vec<(i64, Value)> = sqlx::query_as(
        "SELECT id, progress FROM worksheets WHERE id = ANY($1) AND progress IS NOT NULL",
    )
    .bind(&ids)
    .fetch_all(db)
    .await?;
    let mut runs: Vec<(RunRef, Stored)> = Vec::new();
    for (id, raw) in rows {
        let Some(want) = wanted.iter().find(|w| w.worksheet_id == id) else {
            continue;
        };
        let Ok(mut stored) = serde_json::from_value::<Stored>(raw) else {
            continue;
        };
        if stored.run_no != want.run_no || stored.steps.is_empty() {
            continue;
        }
        if !want.running && !stored.finished {
            stored.settle(Some(MSG_STALE));
        }
        runs.push((*want, stored));
    }
    // The pictures of finished runs still queued or being drawn, by worksheet. A row open for
    // longer than the picture jobs' stale limit (and held by no job here) died with the server:
    // it counts as over (the pictures' own reads mark it failed), so nothing is written here.
    // The same query counts the run's pictures that failed and are still the slot's current one.
    let pictures: Vec<i64> = runs
        .iter()
        .filter(|(_, s)| s.finished)
        .flat_map(|(_, s)| s.pictures.iter().copied())
        .collect();
    let counts: HashMap<i64, (i64, i64)> = if pictures.is_empty() {
        HashMap::new()
    } else {
        sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT worksheet_id,
                    COUNT(*) FILTER (WHERE status IN ('queued', 'running')
                       AND (COALESCE(started_at, created_at)
                              >= now() - make_interval(secs => $2::float8)
                            OR id = ANY($3))),
                    COUNT(*) FILTER (WHERE status = 'failed' AND current)
               FROM worksheet_images
              WHERE id = ANY($1)
              GROUP BY worksheet_id",
        )
        .bind(&pictures)
        .bind(crate::worksheet::images::stale_after(state))
        .bind(state.images.live.ids())
        .fetch_all(db)
        .await?
        .into_iter()
        .map(|(id, left, failed)| (id, (left, failed)))
        .collect()
    };
    for (want, mut stored) in runs {
        let mut open = want.running;
        if stored.finished && !stored.pictures.is_empty() {
            let total = stored.pictures.len();
            let (left, failed) = counts.get(&want.worksheet_id).copied().unwrap_or_default();
            let done = total.saturating_sub(usize::try_from(left).unwrap_or(0));
            if let Some(step) = stored
                .steps
                .iter_mut()
                .find(|s| s.key == progress::PICTURES)
            {
                step.count = Some(progress::Count { done, total });
                if done < total {
                    step.status = progress::StepStatus::Running;
                    step.label = progress::L_PICTURES_RUNNING.to_string();
                    open = true;
                } else {
                    step.status = progress::StepStatus::Done;
                    step.label = progress::L_PICTURES.to_string();
                    step.note = (failed > 0).then(|| format!("{failed} 張沒有畫成功"));
                }
            }
        }
        out.insert(want.worksheet_id, (stored.steps, open));
    }
    Ok(out)
}

/// `progress` of the worksheet state and of `GET …/jobs`: the latest run's (`jobs` and
/// `running` as [`jobs`] returned them).
pub async fn progress(
    state: &AppState,
    worksheet_id: i64,
    jobs: &[Job],
    running: bool,
) -> sqlx::Result<Option<Progress>> {
    let Some(run_no) = jobs.first().map(|j| j.run_no) else {
        return Ok(None);
    };
    let mut progress = run_steps(state, worksheet_id, run_no, running)
        .await?
        .and_then(|(steps, open)| Progress::of(steps, open));
    if let Some(p) = progress.as_mut().filter(|_| running) {
        p.queue = crate::queue::info_for_ref(state, REF_WORKSHEET, worksheet_id).await?;
        p.estimate_secs = estimate_secs(&state.db, worksheet_id).await?;
    }
    Ok(progress)
}

/// About how long a whole generation of this worksheet's kind takes: the 75th percentile of the
/// last 30 in the last 30 days (`worksheet_generated` in the usage log, timed from the run's
/// first job); most runs finish within it. `None` with fewer than 3 (issue #547).
pub(crate) async fn estimate_secs(db: &PgPool, worksheet_id: i64) -> sqlx::Result<Option<i64>> {
    let row: Option<(Option<f64>, i64)> = sqlx::query_as(
        "WITH kind AS (
             SELECT COALESCE(NULLIF(settings->>'output', ''), 'worksheet') AS output
               FROM worksheets WHERE id = $1),
         runs AS (
             SELECT EXTRACT(EPOCH FROM (u.created_at - MIN(j.created_at)))::float8 AS secs
               FROM usage_logs u
               JOIN worksheet_jobs j
                 ON j.worksheet_id = (u.payload->>'worksheet_id')::bigint
                AND j.run_no = (u.payload->>'run_no')::int
               JOIN worksheets w ON w.id = j.worksheet_id
              WHERE u.event = 'worksheet_generated'
                AND u.created_at > now() - interval '30 days'
                AND COALESCE(NULLIF(w.settings->>'output', ''), 'worksheet') = (SELECT output FROM kind)
              GROUP BY u.id, u.created_at
              ORDER BY u.created_at DESC
              LIMIT 30)
         SELECT percentile_cont(0.75) WITHIN GROUP (ORDER BY secs), COUNT(*) FROM runs",
    )
    .bind(worksheet_id)
    .fetch_optional(db)
    .await?;
    Ok(match row {
        Some((Some(secs), n)) if n >= 3 && secs > 0.0 => Some(secs.round() as i64),
        _ => None,
    })
}

/// Whether the worksheet has a run in progress (any job not yet done).
pub(super) async fn has_open(db: &PgPool, worksheet_id: i64) -> sqlx::Result<bool> {
    let open: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM worksheet_jobs WHERE worksheet_id = $1 AND status <> 'done')",
    )
    .bind(worksheet_id)
    .fetch_one(db)
    .await?;
    Ok(open)
}

/// Opens a run: one queued job per step. `None` when a run is already in progress (the caller
/// joins it). Returns the run number and the job id of each step.
pub(super) async fn open_run(
    db: &PgPool,
    worksheet_id: i64,
    teacher_id: i64,
    steps: &[JobStep],
    block_id: Option<&str>,
    queue: Option<&QueueRun<'_>>,
) -> AppResult<Option<(i32, HashMap<JobStep, i64>)>> {
    let mut tx = db.begin().await?;
    store::lock(&mut tx, worksheet_id).await?;
    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM worksheet_jobs WHERE worksheet_id = $1 AND status <> 'done'",
    )
    .bind(worksheet_id)
    .fetch_one(&mut *tx)
    .await?;
    if open > 0 {
        return Ok(None);
    }
    let run_no: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(run_no), 0) + 1 FROM worksheet_jobs WHERE worksheet_id = $1",
    )
    .bind(worksheet_id)
    .fetch_one(&mut *tx)
    .await?;
    let mut ids = HashMap::new();
    for step in steps {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO worksheet_jobs (worksheet_id, teacher_id, run_no, step, block_id, status, phase)
             VALUES ($1, $2, $3, $4, $5, 'queued', '排隊中') RETURNING id",
        )
        .bind(worksheet_id)
        .bind(teacher_id)
        .bind(run_no)
        .bind(step.as_str())
        .bind(block_id)
        .fetch_one(&mut *tx)
        .await?;
        ids.insert(*step, id);
    }
    // The run and its queue entry are one commit.
    if let Some(q) = queue {
        crate::queue::enqueue_tx(
            &mut tx,
            crate::queue::NewJob {
                kind: q.kind,
                teacher_id,
                priority: q.priority,
                params: json!({ "worksheet_id": worksheet_id, "run_no": run_no, "track": q.track }),
                ai_settings: Some(q.ai_settings.clone()),
                ref_kind: REF_WORKSHEET,
                ref_id: worksheet_id,
            },
            q.max_queued,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Some((run_no, ids)))
}

/// Makes a generation a `worksheet_run` job of the AI queue.
pub(crate) struct QueueRun<'a> {
    kind: &'static str,
    priority: u8,
    max_queued: usize,
    track: &'a str,
    /// The text model the run is made with (it keeps it if the server restarts, #614).
    ai_settings: crate::ai::AiSettings,
}

/// The queue entry of a generation, when the AI queue is on.
pub(super) fn queue_run<'a>(state: &AppState, input: &'a RunInput) -> Option<QueueRun<'a>> {
    state.config.ai_queue_enabled.then_some(QueueRun {
        kind: crate::queue::handlers::KIND_WORKSHEET_RUN,
        priority: 1,
        max_queued: state.config.ai_max_queued_per_teacher,
        track: &input.track,
        ai_settings: state.ai.active().settings(),
    })
}

/// The queue entry of a single block's regeneration, when the AI queue is on (a teacher is
/// waiting on one block, so it goes before whole worksheets).
pub(super) fn queue_block<'a>(state: &AppState, input: &'a RunInput) -> Option<QueueRun<'a>> {
    queue_run(state, input).map(|q| QueueRun {
        kind: crate::queue::handlers::KIND_BLOCK_REGENERATE,
        priority: 0,
        ..q
    })
}

/// How a generation's work is started.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    /// In a task of its own (the AI queue is off, and block regenerations).
    Spawn,
    /// Not at all: a queue job holds it, only its steps are shown (as waiting).
    Queued,
    /// Here, to its end (the queue's `worksheet_run` handler).
    Await,
}

/// A run whose jobs are made: its number, the job of each step and how its work starts.
pub(super) struct Opened {
    pub(super) run_no: i32,
    pub(super) ids: HashMap<JobStep, i64>,
    pub(super) how: Start,
}

/// Starts the progress of a run with `steps`, then its `work` as `opened` says.
pub(super) async fn begin<F>(
    state: &AppState,
    input: RunInput,
    opened: Opened,
    steps: impl IntoIterator<Item = Step>,
    work: impl FnOnce(Run, HashMap<JobStep, i64>) -> F + Send + 'static,
) where
    F: std::future::Future<Output = AppResult<()>> + Send + 'static,
{
    let worksheet_id = input.worksheet.id;
    let Opened { run_no, ids, how } = opened;
    let tracker = open_progress(state, worksheet_id, run_no, steps).await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        // The run's last job stays open until the result is saved. It has the highest id,
        // as the jobs are inserted in step order.
        let hold = ids.values().copied().max();
        let run = Run::new(&state2, input, run_no, hold, progress).await?;
        work(run, ids).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
}

/// Starts (or not, or awaits) the work of a run as `how` says.
async fn drive<F>(
    how: Start,
    state: &AppState,
    worksheet_id: i64,
    run_no: i32,
    tracker: Arc<Tracker>,
    work: F,
) where
    F: std::future::Future<Output = AppResult<()>> + Send + 'static,
{
    match how {
        Start::Queued => state.queue.wake(),
        Start::Spawn => spawn_run(state, worksheet_id, run_no, tracker, work),
        Start::Await => finish_run(state, worksheet_id, run_no, tracker, work).await,
    }
}

pub(super) async fn mark_running(db: &PgPool, job_id: i64, phase: &str) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_jobs SET status = 'running', phase = $2,
                started_at = COALESCE(started_at, now())
          WHERE id = $1",
    )
    .bind(job_id)
    .bind(phase)
    .execute(db)
    .await?;
    Ok(())
}

/// How a step's outcome is recorded on its job.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Close {
    /// The step is over.
    Done,
    /// The outcome of the last step of a run, which stays open: the run is only over once the
    /// worksheet has been assembled and saved, so a page that sees nothing running anymore
    /// always finds the new version.
    Held,
}

/// Records how a step ended on its job: shown, failed or skipped.
pub(super) async fn mark_outcome(
    db: &PgPool,
    job_id: i64,
    close: Close,
    outcome: &str,
    message: Option<&str>,
    interaction_id: Option<i64>,
    context: &[AiContextItem],
) -> sqlx::Result<()> {
    let context = crate::memory::context(db, interaction_id, context).await?;
    let held = close == Close::Held;
    sqlx::query(
        "UPDATE worksheet_jobs
            SET status = CASE WHEN $6 THEN status ELSE 'done' END,
                outcome = $2, message = $3, interaction_id = $4, context = $5,
                phase = CASE WHEN $6 THEN '正在把結果組合成學習單' ELSE '' END,
                finished_at = CASE WHEN $6 THEN finished_at ELSE now() END
          WHERE id = $1 AND status <> 'done'",
    )
    .bind(job_id)
    .bind(outcome)
    .bind(message)
    .bind(interaction_id)
    .bind(json!(context))
    .bind(held)
    .execute(db)
    .await?;
    Ok(())
}

/// Starts the background task of a run. Whatever is still open when the work returns, fails or
/// panics is closed as an error, so the page never waits for ever. The run's progress is
/// settled first, so a page that sees the jobs closed sees the steps as they ended.
pub(super) fn spawn_run<F>(
    state: &AppState,
    worksheet_id: i64,
    run_no: i32,
    tracker: Arc<Tracker>,
    work: F,
) where
    F: std::future::Future<Output = AppResult<()>> + Send + 'static,
{
    let state = state.clone();
    let pin = state.ai.active();
    tokio::spawn(
        pin.scope(async move { finish_run(&state, worksheet_id, run_no, tracker, work).await }),
    );
}

/// [`spawn_run`]'s task: the work, then closing what it left open.
pub(super) async fn finish_run<F>(
    state: &AppState,
    worksheet_id: i64,
    run_no: i32,
    tracker: Arc<Tracker>,
    work: F,
) where
    F: std::future::Future<Output = AppResult<()>> + Send + 'static,
{
    let db = state.db.clone();
    // Pinned now: the whole run keeps the model it starts with.
    let work = state.ai.pinned(work);
    {
        let failure = crate::jobs::run("worksheet", worksheet_id, work)
            .await
            .err()
            .map(|_| pipeline::MSG_ERROR);
        tracker.finish(failure).await;
        // A step that has its outcome is finished now; one that never got one failed.
        let held = sqlx::query(
            "UPDATE worksheet_jobs SET status = 'done', phase = '', finished_at = now()
              WHERE worksheet_id = $1 AND run_no = $2 AND status <> 'done' AND outcome IS NOT NULL",
        )
        .bind(worksheet_id)
        .bind(run_no)
        .execute(&db)
        .await;
        if let Err(e) = held {
            tracing::error!(worksheet_id, error = %e, "could not close the worksheet run");
        }
        let closed = sqlx::query(
            "UPDATE worksheet_jobs
                SET status = 'done', outcome = 'error', message = $3, finished_at = now()
              WHERE worksheet_id = $1 AND run_no = $2 AND status <> 'done'",
        )
        .bind(worksheet_id)
        .bind(run_no)
        .bind(pipeline::MSG_ERROR)
        .execute(&db)
        .await;
        if let Err(e) = closed {
            tracing::error!(worksheet_id, error = %e, "could not close the worksheet run");
        }
        if let Err(e) = log_run_end(&db, worksheet_id, run_no, failure.is_some()).await {
            tracing::warn!(worksheet_id, error = %e, "could not log the end of the worksheet run");
        }
    }
}

/// `worksheet_run_finished`: a generation run is a step of the worksheet's 製作歷程 however it
/// ended (#131), so a failed or blocked run is not missing from it: what each step came to, and
/// whether the run failed as a whole. A run that saved a version also logged
/// `worksheet_generated` or `worksheet_block_regenerated`.
pub(super) async fn log_run_end(
    db: &PgPool,
    worksheet_id: i64,
    run_no: i32,
    failed: bool,
) -> sqlx::Result<()> {
    let rows: Vec<(i64, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT teacher_id, step, block_id, outcome FROM worksheet_jobs
          WHERE worksheet_id = $1 AND run_no = $2 ORDER BY id",
    )
    .bind(worksheet_id)
    .bind(run_no)
    .fetch_all(db)
    .await?;
    let Some(teacher_id) = rows.first().map(|r| r.0) else {
        return Ok(());
    };
    let steps: Vec<Value> = rows
        .iter()
        .map(|(_, step, block_id, outcome)| {
            json!({ "step": step, "block_id": block_id, "outcome": outcome })
        })
        .collect();
    log_usage(
        db,
        teacher_id,
        "worksheet_run_finished",
        json!({ "worksheet_id": worksheet_id, "run_no": run_no, "failed": failed, "steps": steps }),
    )
    .await
}

#[cfg(test)]
mod job_step_tests {
    use super::JobStep;

    #[test]
    fn stored_steps_match_the_database_constraint() {
        let steps = [
            JobStep::Tasks,
            JobStep::Warmup,
            JobStep::Scaffolds,
            JobStep::ExitTicket,
            JobStep::Template,
            JobStep::Bloom,
            JobStep::BloomCheck,
            JobStep::Versions,
            JobStep::Words,
            JobStep::Pattern,
        ];
        let values = steps.map(|step| {
            assert_eq!(JobStep::parse(step.as_str()), Some(step));
            format!("'{}'", step.as_str())
        });
        let migration = include_str!("../../../migrations/0124_pattern_sheet.sql");
        assert!(migration.contains(&format!("CHECK (step IN ({}))", values.join(", "))));
        assert_eq!(JobStep::parse("unknown"), None);
    }
}
