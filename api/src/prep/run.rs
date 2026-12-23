//! The turns of a prep session, run in the background.
//!
//! `worksheet` / `assessment` / `comprehension` create an ordinary worksheet (the
//! same code as `POST /api/worksheets`, with the session's options and request) and start its
//! generation while the request is still there; the turn then stays `running` until the
//! worksheet's jobs are over (closed by the queue's `worksheet_run` job, or by the next
//! [`super::store::refresh`]). A `kit` does the same with a tiered
//! worksheet and also spawns the activity plan; it is closed when both are over
//! ([`super::store::close_kit`]). Every other kind is one spawned task that ends with
//! [`super::store::finish`].
//!
//! The model calls follow the template extraction: `max_tokens` always set, one retry with the
//! temperature raised by 0.4 (the gateway caches identical requests) when the output ran away,
//! could not be read or failed the checks, each attempt its own `ai_interactions` row, and the
//! material only ever logged as its length and a hash.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{json, Value};

use super::activity::activity;
use super::resources::resources;
use super::store::{self, SessionRow, TurnRow};
use super::worksheet::start_worksheet;
use super::TurnKind;
use crate::ai::pipeline::Links;
use crate::error::{AppError, AppResult};
use crate::progress::{self, Sink, Step, Tracker};
use crate::queue::handlers::{KIND_PREP_TURN, REF_PREP_TURN};
use crate::worksheet::template::extract as tpl_extract;
use crate::worksheet::template::store as tpl_store;
use crate::AppState;

/// Output budgets. A budget only matters on a runaway; the schema caps keep a normal output
/// well below them.
pub(super) const BASE_TEMPERATURE: f32 = 0.2;

const MSG_INTERNAL: &str = "處理這個請求時發生錯誤。請按「再試一次」。";
pub(super) const MSG_MATERIAL_GONE: &str = "這個備課對話的教材已經刪除了，請開一個新的備課對話。";
pub(super) const MSG_WORKSHEET_GONE: &str = "要修改的學習單已經刪除了。";
pub(super) const MSG_WORKSHEET_BUSY: &str =
    "Manna 正在產生這份學習單，這次的修改沒有套用。請等它完成後再說一次。";
const MSG_TEMPLATE_GONE: &str =
    "這次要照著做的版型已經刪除了，所以沒有做學習單。請重新放上你的學習單範本，或選其他版型。";
const MSG_TEMPLATE_FAILED: &str = "Manna 沒有讀出這份學習單範本的設計。請按「再試一次」。";

/// What a turn works with, loaded while the request is still there.
#[derive(Debug, Clone)]
pub struct TurnInput {
    pub turn: TurnRow,
    pub session: SessionRow,
    pub track: String,
    /// For revision the worksheet to change, or for differentiation the original worksheet.
    pub worksheet_id: Option<i64>,
}

impl TurnInput {
    /// What the turn's model calls are logged with: the turn and the worksheet it works on.
    pub fn links(&self) -> Links {
        Links {
            worksheet_id: self.worksheet_id,
            prep_turn_id: Some(self.turn.id),
            ..Links::default()
        }
    }
}

/// Starts a turn already opened with [`store::start_turn`]. A turn that makes a worksheet makes
/// it now (a failure closes the turn as `failed`); a `worksheet` turn whose template is still
/// being extracted waits for it in the background first ([`spawn_after_template`]); a kit also
/// spawns its activity plan (which runs even when the worksheet could not start); the other
/// kinds are spawned.
pub async fn start(state: &AppState, input: TurnInput) -> AppResult<()> {
    state.ai.remember_turn(input.turn.id);
    let kind = input.turn.kind;
    if let (TurnKind::Worksheet, Some(template_id)) = (kind, input.turn.template_id) {
        let teacher_id = input.session.teacher_id;
        match tpl_store::find(&state.db, template_id, teacher_id).await? {
            Some(t) if t.status == tpl_store::STATUS_EXTRACTING => {
                spawn_after_template(state, input, template_id);
                return Ok(());
            }
            Some(t) if t.status == tpl_store::STATUS_FAILED => {
                let message = t.error.unwrap_or_else(|| MSG_TEMPLATE_FAILED.to_string());
                store::finish(&state.db, input.turn.id, Err(message)).await?;
                return Ok(());
            }
            _ => {}
        }
    }
    // The steps the turn runs itself are shown from the start (docs/API.md「產生進度」).
    let tracker = open_progress(state, &input).await;
    let queued = state.config.ai_queue_enabled;
    if kind == TurnKind::Kit {
        let worksheet_error = start_worksheet(state, &input)
            .await
            .err()
            .map(|e| worksheet_failure(&input, &e));
        if queued {
            // The plan is a queue job of its own, made after the worksheet so that the job
            // knows whether the worksheet could start. The two entries never wait for each
            // other, so they cannot deadlock; the kit closes when both are over.
            if let Err(e) = enqueue_kit_plan(state, &input, worksheet_error).await {
                store::finish(&state.db, input.turn.id, Err(teacher_message(&e))).await?;
            }
            return Ok(());
        }
        spawn_kit(state, input, worksheet_error, tracker);
        return Ok(());
    }
    if kind.is_worksheet() {
        if let Err(e) = start_worksheet(state, &input).await {
            let message = worksheet_failure(&input, &e);
            store::finish(&state.db, input.turn.id, Err(message)).await?;
        }
        return Ok(());
    }
    if queued && queued_kind(kind) {
        // Its job was made with the turn ([`store::start_turn`]); the dispatcher runs it.
        state.queue.wake();
        return Ok(());
    }
    spawn(state, input, tracker);
    Ok(())
}

/// Turn kinds that run as a `prep_turn` queue job made together with the turn. The worksheet
/// kinds have no job of their own (their generation is a `worksheet_run` job), `kit` makes its
/// plan's job after its worksheet, and `resources` calls no text model.
pub fn queued_kind(kind: TurnKind) -> bool {
    matches!(kind, TurnKind::Activity | TurnKind::Chat)
}

async fn enqueue_kit_plan(
    state: &AppState,
    input: &TurnInput,
    worksheet_error: Option<String>,
) -> AppResult<()> {
    let queued = Queued {
        turn_id: input.turn.id,
        track: input.track.clone(),
        worksheet_id: None,
        worksheet_error,
    };
    crate::queue::enqueue(
        &state.db,
        queued.job(input.session.teacher_id, state.ai.active().settings()),
        state.config.ai_max_queued_per_teacher,
    )
    .await?;
    state.queue.wake();
    Ok(())
}

/// What a queued `prep_turn` job carries (ids and fixed system text only). The keys of its
/// `params` are what the handler reads back, and what stored jobs have.
#[derive(Serialize)]
pub struct Queued {
    pub turn_id: i64,
    pub track: String,
    pub worksheet_id: Option<i64>,
    /// A kit whose worksheet could not start: why.
    pub worksheet_error: Option<String>,
}

impl Queued {
    /// The queue entry of this turn's work.
    pub fn job(
        &self,
        teacher_id: i64,
        ai_settings: crate::ai::AiSettings,
    ) -> crate::queue::NewJob<'static> {
        crate::queue::NewJob {
            kind: KIND_PREP_TURN,
            teacher_id,
            priority: 0,
            params: json!(self),
            ai_settings: Some(ai_settings),
            ref_kind: REF_PREP_TURN,
            ref_id: self.turn_id,
        }
    }
}

/// Runs a queued turn to its end (the dispatcher's `prep_turn` handler): what [`spawn`] and
/// [`spawn_kit`] run, awaited so the job lasts as long as the work. A turn that is no longer
/// running (cancelled, failed meanwhile) is left alone. Replaying a job runs it from the start.
pub async fn run_queued(state: &AppState, q: Queued) -> AppResult<()> {
    let turn = store::turn(&state.db, q.turn_id).await?;
    if turn.status != super::STATUS_RUNNING {
        return Ok(());
    }
    let session = store::session_row(&state.db, turn.session_id).await?;
    if !state.ai.has_turn_pin(turn.id) {
        // The dispatcher runs the job inside the settings it was queued with, so the turn keeps
        // its model across a restart.
        state.ai.remember_turn(turn.id);
    }
    let kit = turn.kind == TurnKind::Kit;
    let input = TurnInput {
        turn,
        session,
        track: q.track,
        worksheet_id: q.worksheet_id,
    };
    let tracker = open_progress(state, &input).await;
    if kit {
        execute_kit(state, input, q.worksheet_error, tracker).await;
    } else {
        execute(state, input, tracker).await;
    }
    Ok(())
}

// ---------------------------------------------------------------- progress (docs/API.md「產生進度」)

pub const L_READ_WORKSHEET: &str = "讀學習單";

/// The steps a turn of `kind` runs itself. `None` for the kinds whose work is their worksheet's
/// generation (the worksheet keeps its own steps) and for the short ones (找教學資源).
pub fn own_steps(kind: TurnKind) -> Option<Vec<Step>> {
    match kind {
        TurnKind::Activity | TurnKind::Kit => Some(vec![
            Step::new(progress::READ, progress::L_READ),
            Step::new(progress::CURRICULUM, progress::L_CURRICULUM),
            Step::new(progress::PLAN, progress::L_PLAN),
        ]),
        TurnKind::Chat => Some(vec![Step::new(progress::READ, L_READ_WORKSHEET)]),
        TurnKind::Worksheet
        | TurnKind::Assessment
        | TurnKind::Resources
        | TurnKind::Ask
        | TurnKind::Revise
        | TurnKind::Comprehension
        | TurnKind::Tiered
        | TurnKind::Vocabulary
        | TurnKind::Pattern => None,
    }
}

/// Starts the progress of a turn's own steps (a tracker that writes nothing for the others).
async fn open_progress(state: &AppState, input: &TurnInput) -> Arc<Tracker> {
    match own_steps(input.turn.kind) {
        Some(steps) => Tracker::open(Sink::Turn(state.db.clone(), input.turn.id), 0, steps).await,
        None => Tracker::off(),
    }
}

/// What the teacher is told when a turn's worksheet could not be made or started.
fn worksheet_failure(input: &TurnInput, e: &AppError) -> String {
    if matches!(e, AppError::Internal(_)) {
        tracing::error!(turn_id = input.turn.id, error = %e, "prep worksheet turn failed");
    }
    teacher_message(e)
}

pub(super) fn teacher_message(e: &AppError) -> String {
    e.user_message().unwrap_or(MSG_INTERNAL).to_string()
}

pub(super) type Outcome = Result<(Option<Value>, Option<i64>), String>;

/// The outcome of a spawned piece of work: an error or a panic is a failure the teacher can
/// read.
fn settle(outcome: AppResult<Outcome>) -> Outcome {
    outcome.unwrap_or_else(|error| Err(teacher_message(&error)))
}

fn spawn(state: &AppState, input: TurnInput, tracker: Arc<Tracker>) {
    let state = state.clone();
    tokio::spawn(async move { execute(&state, input, tracker).await });
}

/// Runs `work` in its own task (a panic there still reaches the caller as a failure) with the
/// turn's model settings, and ends the progress with its outcome.
async fn run_pinned(
    state: &AppState,
    turn_id: i64,
    tracker: &Tracker,
    work: impl std::future::Future<Output = AppResult<Outcome>> + Send + 'static,
) -> Outcome {
    let work = state.ai.clone().pinned_turn(turn_id, work);
    let outcome = settle(crate::jobs::run("prep_turn", turn_id, work).await);
    tracker
        .finish(outcome.as_ref().err().map(String::as_str))
        .await;
    outcome
}

/// The work of a turn, up to closing it.
async fn execute(state: &AppState, input: TurnInput, tracker: Arc<Tracker>) {
    let turn_id = input.turn.id;
    let outcome = run_pinned(state, turn_id, &tracker, {
        let (state, tracker) = (state.clone(), tracker.clone());
        async move { run(&state, &input, &tracker).await }
    })
    .await;
    match store::finish(&state.db, turn_id, outcome).await {
        Ok(Some(check)) => store::start_selfcheck(state, turn_id, check),
        Ok(None) => {}
        Err(e) => tracing::error!(turn_id, error = %e, "could not close the prep turn"),
    }
}

/// The activity plan of a kit. Its outcome is recorded on the turn, which is closed now when
/// the worksheet could not start (`worksheet_error`) or has already finished generating, and
/// otherwise by the next [`store::refresh`] after the generation.
fn spawn_kit(
    state: &AppState,
    input: TurnInput,
    worksheet_error: Option<String>,
    tracker: Arc<Tracker>,
) {
    let state = state.clone();
    tokio::spawn(async move { execute_kit(&state, input, worksheet_error, tracker).await });
}

/// The activity plan of a kit, up to recording it (and closing the kit when it can be).
async fn execute_kit(
    state: &AppState,
    input: TurnInput,
    worksheet_error: Option<String>,
    tracker: Arc<Tracker>,
) {
    let turn_id = input.turn.id;
    let outcome = run_pinned(state, turn_id, &tracker, {
        let (state, tracker) = (state.clone(), tracker.clone());
        async move { activity(&state, &input, &tracker).await }
    })
    .await;
    let closed = match worksheet_error {
        Some(w) => store::close_kit_without_worksheet(&state.db, turn_id, &outcome, &w)
            .await
            .map_err(AppError::from),
        None => match store::record_plan(&state.db, turn_id, &outcome).await {
            Ok(()) => store::close_kit(state, turn_id).await,
            Err(e) => Err(e.into()),
        },
    };
    if let Err(e) = closed {
        tracing::error!(turn_id, error = %e, "could not record the kit's activity plan");
    }
}

/// How long a turn waits between two looks at the template it waits for.
const TEMPLATE_POLL: std::time::Duration = std::time::Duration::from_millis(250);

enum Waited {
    Ready,
    /// The extraction failed (or the template is gone): why, in Chinese.
    Failed(String),
    /// The turn is no longer running (its session was deleted, or it went stale).
    Abandoned,
}

/// Waits until the template is no longer `extracting`. An extraction that died with the server
/// is reported as failed by `expire_stale`, so the wait always ends.
async fn wait_for_template(
    state: &AppState,
    turn_id: i64,
    template_id: i64,
    teacher_id: i64,
) -> AppResult<Waited> {
    let db = &state.db;
    loop {
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM prep_turns WHERE id = $1")
                .bind(turn_id)
                .fetch_optional(db)
                .await?;
        if status.as_deref() != Some(super::STATUS_RUNNING) {
            return Ok(Waited::Abandoned);
        }
        tpl_extract::expire_stale(state, teacher_id).await?;
        let Some(t) = tpl_store::find(db, template_id, teacher_id).await? else {
            return Ok(Waited::Failed(MSG_TEMPLATE_GONE.to_string()));
        };
        match t.status.as_str() {
            tpl_store::STATUS_READY => return Ok(Waited::Ready),
            tpl_store::STATUS_FAILED => {
                return Ok(Waited::Failed(
                    t.error.unwrap_or_else(|| MSG_TEMPLATE_FAILED.to_string()),
                ))
            }
            _ => tokio::time::sleep(TEMPLATE_POLL).await,
        }
    }
}

/// A `worksheet` turn whose template is being extracted: it stays `running` (without a
/// worksheet) until the template is ready, then makes and starts the worksheet as usual; when
/// the extraction fails, the turn fails with the template's error.
fn spawn_after_template(state: &AppState, input: TurnInput, template_id: i64) {
    let state = state.clone();
    let turn_id = input.turn.id;
    tokio::spawn(async move {
        let work = {
            let state = state.clone();
            state.ai.clone().pinned_turn(turn_id, async move {
                let teacher_id = input.session.teacher_id;
                Ok::<_, AppError>(
                    match wait_for_template(&state, turn_id, template_id, teacher_id).await? {
                        Waited::Abandoned => None,
                        Waited::Failed(message) => Some(message),
                        Waited::Ready => start_worksheet(&state, &input)
                            .await
                            .err()
                            .map(|e| worksheet_failure(&input, &e)),
                    },
                )
            })
        };
        let failure = crate::jobs::run("prep_after_template", turn_id, work)
            .await
            .unwrap_or_else(|error| Some(teacher_message(&error)));
        // Otherwise the turn runs on with its worksheet (closed by `store::refresh`).
        if let Some(message) = failure {
            if let Err(e) = store::finish(&state.db, turn_id, Err(message)).await {
                tracing::error!(turn_id, error = %e, "could not close the prep turn");
            }
        }
    });
}

async fn run(state: &AppState, input: &TurnInput, progress: &Arc<Tracker>) -> AppResult<Outcome> {
    match input.turn.kind {
        TurnKind::Activity => activity(state, input, progress).await,
        TurnKind::Resources => resources(state, input).await,
        TurnKind::Chat => super::chat::run(state, input, progress).await,
        other @ (TurnKind::Worksheet
        | TurnKind::Assessment
        | TurnKind::Ask
        | TurnKind::Revise
        | TurnKind::Comprehension
        | TurnKind::Tiered
        | TurnKind::Vocabulary
        | TurnKind::Pattern
        | TurnKind::Kit) => Err(AppError::Internal(anyhow::anyhow!(
            "prep turn kind {} is not run in the background",
            other.as_str()
        ))),
    }
}
