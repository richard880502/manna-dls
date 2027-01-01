//! The generation pipeline of the worksheet generator, run as background jobs.
//!
//! One job is one model step (docs/LLM_VALIDATION.md: one step per call, each with its own
//! checks and one repair): tasks per paragraph → warm-up → scaffolds → exit ticket. A generation
//! is those four jobs run in order by one background task; the worksheet itself is then
//! assembled in code ([`super::assemble`]). Regenerating a single block runs only the steps that
//! block needs.
//!
//! Every model call is its own `ai_interactions` row, made through the same helpers as the
//! lesson SOP stages: `max_tokens` is always set, and the repair call changes the request
//! (higher temperature, the failed checks appended) because the gateway caches identical ones.
//! A step that fails never stops the rest: its block is left empty with an honest message, and
//! everything stays editable by hand.

use std::collections::HashMap;

use serde_json::{json, Value};
use sqlx::PgPool;

use super::store::{self, Worksheet};
use super::{Block, BlockKind, Chosen, Content, Level, Output, GEN_OBJECTIVES, GEN_WARMUP};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::materials::detect;
use crate::progress::{self, Stored};
use crate::AppState;

pub mod adapt;
pub mod adopt;
mod candidates;
mod class_design;
mod classic;
pub mod differentiate;
mod fixed_sheet;
pub(crate) mod jobs;
pub mod levels;
pub mod pattern_sheet;
pub mod revise;
mod run;
mod steps;
pub mod template;
pub mod vocab_add;
mod vocab_phrases;
pub mod vocab_sheet;

pub(crate) use candidates::whole_sentences;
pub use candidates::{candidates_json, candidates_text, key_word_candidates, MAX_CANDIDATES};
pub use jobs::{
    ensure_not_running, is_running, jobs, progress, run_steps, running, runs_steps, Job, JobStep,
    RunRef,
};
pub use run::RunInput;
pub(crate) use steps::raw_block_detail;

use jobs::{
    begin, expire_stale, mark_outcome, mark_running, open_run, pictures_step, queue_block,
    queue_run, step_ids, Close, JobRow, Opened, Start,
};
use run::Run;
use steps::{close, run_step, Failed, StepCall, StepInfo, StepResult};

// Output budgets: about twice the longest output measured with gemma-4-31B-it
// (docs/llm-eval/worksheet-real/README.md: tasks ≈ 500 tokens per paragraph + 500, warm-up
// ≤ 810, scaffolds ≈ 220 per target, plus a frame and a hint per question since issue #272,
// exit ticket ≤ 434). A budget only matters when the model
// runs away, and then a smaller one ends the wasted call sooner (≈ 170 tokens per second).
/// The tasks budget for a long material; see [`tasks_max_tokens`]. It grows with the number of
/// paragraphs (no paragraph is left out because the material is long) up to what one call of
/// the providers in use can write.
pub const TASKS_MAX_TOKENS: u32 = 12000;
pub const WARMUP_MAX_TOKENS: u32 = 2000;
/// The scaffolds budget for many blocks; see [`scaffolds_max_tokens`].
pub const SCAFFOLDS_MAX_TOKENS: u32 = 8000;
pub const EXIT_MAX_TOKENS: u32 = 1200;

/// Output budget of the tasks step for `paragraphs` paragraphs.
pub fn tasks_max_tokens(paragraphs: usize) -> u32 {
    (1500 + 600 * paragraphs.min(200) as u32).clamp(3000, TASKS_MAX_TOKENS)
}

/// Output budget of the scaffolds step for `targets` blocks with `questions` questions
/// in all (each question may get a sentence frame and a hint, issue #272).
pub fn scaffolds_max_tokens(targets: usize, questions: usize) -> u32 {
    (800 + 350 * targets.min(50) as u32 + 80 * questions.min(200) as u32)
        .clamp(2000, SCAFFOLDS_MAX_TOKENS)
}

pub const MSG_STALE: &str = "這次產生中斷了（可能是系統剛更新）。請再按一次。";
/// What a step shows when the step before it failed.
pub(super) const SKIPPED: &str = "前一步沒有成功，所以沒有執行。";
/// How the teacher's request is named in every prompt.
pub const REQUEST_HEADING: &str = "教師的要求";
const MSG_NEED_MATERIAL: &str = "請先貼上教材，Manna 才有東西可以設計。";

// ---------------------------------------------------------------- progress (docs/API.md「產生進度」)

pub const L_TASKS: &str = "寫逐段任務";
pub const L_WARMUP: &str = "寫暖身";
pub const L_SCAFFOLDS: &str = "寫鷹架";
pub const L_EXIT: &str = "寫 Exit ticket";
pub const L_TASKS_AGAIN: &str = "重寫這一區的任務";
pub const L_WARMUP_AGAIN: &str = "重寫暖身";
pub const L_EXIT_AGAIN: &str = "重寫 Exit ticket";
pub const L_VERSIONS: &str = "寫基礎版和進階版";

// ---------------------------------------------------------------- a whole generation

fn empty_message(what: &str, reason: &str) -> String {
    format!("{what}沒有產生成功（{reason}）。你可以自己寫，或按「重新產生」。")
}

/// Added to a refusal when the material looks like a worksheet: the teacher probably put her
/// worksheet sample where the lesson text goes.
pub const MSG_LOOKS_LIKE_WORKSHEET: &str = "這份看起來是學習單範本：要照它的樣式做新學習單，請用「照我的學習單做」，再另外放這節課的課文。";

/// Whether the worksheet's material looks like a worksheet: the library material's flag when
/// the snapshot came from the library (and the material still exists), otherwise the same rule
/// on the snapshot's paragraphs.
async fn material_looks_like_worksheet(db: &PgPool, worksheet: &Worksheet) -> sqlx::Result<bool> {
    if let Some(id) = worksheet.material.source.material_id {
        let row: Option<(Option<bool>, String)> = sqlx::query_as(&format!(
            "SELECT looks_like_worksheet, text FROM materials WHERE id = $1 AND {}",
            crate::materials::store::READABLE_SQL
        ))
        .bind(id)
        .bind(worksheet.teacher_id)
        .fetch_optional(db)
        .await?;
        if let Some((flag, text)) = row {
            return Ok(flag.unwrap_or_else(|| detect::looks_like_worksheet(&text)));
        }
    }
    let text: Vec<&str> = worksheet
        .material
        .paragraphs
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    Ok(detect::looks_like_worksheet(&text.join("\n")))
}

/// The material must have paragraphs; how many is not limited (a long one is only announced in
/// the web app before generating). A refused material that looks like a worksheet gets
/// [`MSG_LOOKS_LIKE_WORKSHEET`] appended.
async fn check_material(db: &PgPool, worksheet: &Worksheet) -> AppResult<()> {
    if !worksheet.material.paragraphs.is_empty() {
        return Ok(());
    }
    let mut message = MSG_NEED_MATERIAL.to_string();
    if material_looks_like_worksheet(db, worksheet).await? {
        message.push_str(MSG_LOOKS_LIKE_WORKSHEET);
    }
    Err(AppError::bad_request(message))
}

async fn load_run_jobs(db: &PgPool, worksheet_id: i64, run_no: i32) -> sqlx::Result<Vec<JobRow>> {
    sqlx::query_as(
        "SELECT step, id, block_id, status, teacher_id FROM worksheet_jobs
          WHERE worksheet_id = $1 AND run_no = $2 ORDER BY id",
    )
    .bind(worksheet_id)
    .bind(run_no)
    .fetch_all(db)
    .await
}

enum Pipeline {
    Classic,
    Levels,
    /// [`Self::Levels`] and then [`Self::Versions`] in one run: `output = "tiered"`, which a
    /// 教學套件 makes.
    LevelsAndVersions,
    Template(Box<template::TemplateUse>),
    /// 「差異化學習單」 on a finished worksheet ([`differentiate`]).
    Versions,
    /// 單字學習單 ([`vocab_sheet`]).
    Words,
    /// 句型學習單 ([`pattern_sheet`]).
    Pattern,
}

impl Pipeline {
    async fn for_generation(db: &PgPool, worksheet: &Worksheet) -> AppResult<Self> {
        if worksheet.settings.output == Output::Vocabulary {
            vocab_sheet::check_words(&worksheet.settings.words)?;
            Ok(Self::Words)
        } else if worksheet.settings.output == Output::Pattern {
            pattern_sheet::check_pattern(worksheet.settings.pattern.as_ref())?;
            Ok(Self::Pattern)
        } else if worksheet.settings.output == Output::Tiered {
            Ok(Self::LevelsAndVersions)
        } else if worksheet.settings.output.by_bloom() {
            Ok(Self::Levels)
        } else if let Some(tpl) = template::for_generation(db, worksheet).await? {
            Ok(Self::Template(Box::new(tpl)))
        } else {
            Ok(Self::Classic)
        }
    }

    fn steps(&self) -> &'static [JobStep] {
        match self {
            Self::Classic => &[
                JobStep::Tasks,
                JobStep::Warmup,
                JobStep::Scaffolds,
                JobStep::ExitTicket,
            ],
            Self::Levels => &[JobStep::Bloom, JobStep::BloomCheck],
            Self::LevelsAndVersions => &[JobStep::Bloom, JobStep::BloomCheck, JobStep::Versions],
            Self::Template(_) => &[JobStep::Template],
            Self::Versions => &[JobStep::Versions],
            Self::Words => &[JobStep::Words],
            Self::Pattern => &[JobStep::Pattern],
        }
    }

    // A replay follows the jobs already stored for this run.
    async fn from_jobs(
        db: &PgPool,
        worksheet: &Worksheet,
        ids: &HashMap<JobStep, i64>,
    ) -> AppResult<Self> {
        if ids.contains_key(&JobStep::Words) {
            Ok(Self::Words)
        } else if ids.contains_key(&JobStep::Pattern) {
            Ok(Self::Pattern)
        } else if ids.contains_key(&JobStep::Template) {
            let tpl = template::for_generation(db, worksheet)
                .await?
                .ok_or_else(|| AppError::bad_request("這份學習單用的版型已經不能用了。"))?;
            Ok(Self::Template(Box::new(tpl)))
        } else if ids.contains_key(&JobStep::Bloom) {
            Ok(if ids.contains_key(&JobStep::Versions) {
                Self::LevelsAndVersions
            } else {
                Self::Levels
            })
        } else if ids.contains_key(&JobStep::Versions) {
            Ok(Self::Versions)
        } else {
            Ok(Self::Classic)
        }
    }

    /// The kinds of block a whole generation makes; `None` when it works on the stored ones.
    fn block_kinds(&self, settings: &super::Settings) -> Option<Vec<BlockKind>> {
        match self {
            Self::Classic => {
                let warmup = settings.generation.is_empty() || settings.wants(GEN_WARMUP);
                let mut kinds = vec![BlockKind::Activity];
                kinds.extend(warmup.then_some(BlockKind::Warmup));
                kinds.extend((!settings.skip_exit_ticket).then_some(BlockKind::ExitTicket));
                Some(kinds)
            }
            Self::Template(tpl) => {
                Some(tpl.content.sections.iter().map(|s| s.block_kind).collect())
            }
            Self::Versions => None,
            Self::Levels | Self::LevelsAndVersions | Self::Words | Self::Pattern => {
                Some(vec![BlockKind::Activity])
            }
        }
    }

    async fn begin(self, state: &AppState, mut input: RunInput, opened: Opened) {
        if let Some(kinds) = self.block_kinds(&input.worksheet.settings) {
            input.block_kinds = kinds;
        }
        // On the heap: a caller that waits for the run (a prep turn, a lesson kit) would otherwise
        // carry the largest pipeline inside its own future and run out of stack in a debug build.
        match self {
            Self::Classic => Box::pin(classic::begin_generation(state, input, opened)).await,
            Self::Levels | Self::LevelsAndVersions => {
                Box::pin(levels::begin_generation(state, input, opened)).await
            }
            Self::Template(tpl) => {
                Box::pin(template::begin_generation(state, input, *tpl, opened)).await
            }
            Self::Versions => Box::pin(differentiate::begin_versions(state, input, opened)).await,
            Self::Words => Box::pin(vocab_sheet::begin_generation(state, input, opened)).await,
            Self::Pattern => Box::pin(pattern_sheet::begin_sheet(state, input, None, opened)).await,
        }
    }
}

enum BlockPipeline {
    Classic,
    Level(super::Bloom),
    Template(Box<template::TemplateUse>, usize),
    Words,
    Pattern,
}

impl BlockPipeline {
    fn steps(&self, block: &Block) -> &'static [JobStep] {
        match self {
            Self::Classic => classic::block_steps(block),
            Self::Level(_) => &[JobStep::Bloom, JobStep::BloomCheck],
            Self::Template(..) => &[JobStep::Template],
            Self::Words => &[JobStep::Words],
            Self::Pattern => &[JobStep::Pattern],
        }
    }

    // Regeneration follows the current block, with template sections taking priority.
    async fn for_block(db: &PgPool, input: &RunInput, block: &Block) -> AppResult<Self> {
        if block.word_step.is_some() {
            vocab_sheet::check_words(vocab_sheet::sheet_words(input))?;
            Ok(Self::Words)
        } else if block.pattern_step.is_some() {
            pattern_sheet::check_pattern(pattern_sheet::sheet_ask(input))?;
            Ok(Self::Pattern)
        } else if let Some((tpl, section)) =
            template::for_block(db, &input.worksheet, block).await?
        {
            Ok(Self::Template(Box::new(tpl), section))
        } else if let Some(level) = levels::level_of_block(input, block) {
            Ok(Self::Level(level))
        } else {
            Ok(Self::Classic)
        }
    }

    async fn begin(self, state: &AppState, input: RunInput, block: Block, opened: Opened) {
        match self {
            Self::Classic => Box::pin(classic::begin_block(state, input, block, opened)).await,
            Self::Level(level) => {
                Box::pin(levels::begin_block(state, input, block, level, opened)).await
            }
            Self::Template(tpl, section) => {
                Box::pin(template::begin_block(
                    state, input, block, *tpl, section, opened,
                ))
                .await
            }
            Self::Words => Box::pin(vocab_sheet::begin_block(state, input, block, opened)).await,
            Self::Pattern => {
                Box::pin(pattern_sheet::begin_sheet(
                    state,
                    input,
                    Some(block),
                    opened,
                ))
                .await
            }
        }
    }
}

enum Planned {
    Generation(Pipeline),
    Block(Box<Block>, BlockPipeline),
    /// 「加選活動」 on a finished 單字學習單 ([`vocab_add`]).
    Activities(Vec<super::WordExtra>),
}

/// Opens the run of `planned` and starts its work; `false` when a run was already open.
async fn start(state: &AppState, input: RunInput, planned: Planned) -> AppResult<bool> {
    let worksheet_id = input.worksheet.id;
    expire_stale(state, &[worksheet_id]).await?;
    let (steps, block_id, queue) = match &planned {
        Planned::Generation(pipeline) => (pipeline.steps(), None, queue_run(state, &input)),
        Planned::Block(block, pipeline) => (
            pipeline.steps(block),
            Some(block.id.clone()),
            queue_block(state, &input),
        ),
        Planned::Activities(extras) => (
            Pipeline::Words.steps(),
            Some(vocab_add::job_mark(extras)),
            queue_block(state, &input),
        ),
    };
    let how = if queue.is_some() {
        Start::Queued
    } else {
        Start::Spawn
    };
    let Some((run_no, ids)) = open_run(
        &state.db,
        worksheet_id,
        input.worksheet.teacher_id,
        steps,
        block_id.as_deref(),
        queue.as_ref(),
    )
    .await?
    else {
        return Ok(false);
    };
    let opened = Opened { run_no, ids, how };
    match planned {
        Planned::Generation(pipeline) => pipeline.begin(state, input, opened).await,
        Planned::Block(block, pipeline) => pipeline.begin(state, input, *block, opened).await,
        Planned::Activities(extras) => {
            Box::pin(vocab_add::begin_add(state, input, extras, opened)).await
        }
    }
    Ok(true)
}

/// Creates the jobs of a generation (or joins the run in progress) and starts the work.
pub async fn start_generation(state: &AppState, input: RunInput) -> AppResult<()> {
    adapt::ensure_not_adapting(&state.db, input.worksheet.id).await?;
    check_material(&state.db, &input.worksheet).await?;
    let pipeline = Pipeline::for_generation(&state.db, &input.worksheet).await?;
    start(state, input, Planned::Generation(pipeline)).await?;
    Ok(())
}

/// Runs the generation of run `run_no` that the AI queue holds (the `worksheet_run` job), to
/// its end. The run's jobs were made when the generation was requested; the work is rebuilt
/// from them and from the worksheet as it is now.
///
/// A replayed job (`replay`: the first attempt died with its server) starts over: the run's
/// jobs are set back to queued and every step runs again. The one window this repeats a side
/// effect in is a crash between saving the new version and closing the run's last job, which
/// leaves a second, equal version behind.
pub async fn run_queued(
    state: &AppState,
    worksheet_id: i64,
    run_no: i32,
    track: &str,
    replay: bool,
) -> AppResult<()> {
    let db = &state.db;
    let rows = load_run_jobs(db, worksheet_id, run_no).await?;
    // Nothing to do: the run was closed meanwhile (cancelled, failed) or is not a generation.
    if rows.is_empty() || rows.iter().all(|r| r.3 == "done") || rows.iter().any(|r| r.2.is_some()) {
        return Ok(());
    }
    let teacher_id = rows[0].4;
    let ids = step_ids(&rows);
    if replay {
        reset_run(db, worksheet_id, run_no).await?;
    }
    let input = RunInput::load(db, teacher_id, track, worksheet_id).await?;
    Pipeline::from_jobs(db, &input.worksheet, &ids)
        .await?
        .begin(
            state,
            input,
            Opened {
                run_no,
                ids,
                how: Start::Await,
            },
        )
        .await;
    Ok(())
}

/// Closes the open jobs of run `run_no` as failed with `message` (and settles its stored
/// progress the same way), so the page shows the run as over with 「再試一次」. For a run that
/// will not be worked on: cancelled in the queue, or lost with its server.
pub async fn close_run_failed(
    db: &PgPool,
    worksheet_id: i64,
    run_no: i32,
    message: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_jobs
            SET status = 'done', outcome = 'error', message = $3, phase = '', finished_at = now()
          WHERE worksheet_id = $1 AND run_no = $2 AND status <> 'done'",
    )
    .bind(worksheet_id)
    .bind(run_no)
    .bind(message)
    .execute(db)
    .await?;
    let raw: Option<Value> = sqlx::query_scalar("SELECT progress FROM worksheets WHERE id = $1")
        .bind(worksheet_id)
        .fetch_optional(db)
        .await?
        .flatten();
    if let Some(mut stored) = raw.and_then(|v| serde_json::from_value::<Stored>(v).ok()) {
        if stored.run_no == run_no && !stored.finished {
            stored.settle(Some(message));
            sqlx::query("UPDATE worksheets SET progress = $2 WHERE id = $1")
                .bind(worksheet_id)
                .bind(sqlx::types::Json(&stored))
                .execute(db)
                .await?;
        }
    }
    Ok(())
}

/// Records the pictures a saved version queued (their step of the progress is read from them),
/// or why it queued none. The slots of `first` are queued before the others.
async fn queue_pictures(run: &Run, content: &Content, first: &[String]) {
    let ws = &run.input.worksheet;
    let done =
        super::images::enqueue_logged(&run.state, ws.id, ws.teacher_id, content, first).await;
    let has_slots = content
        .blocks
        .iter()
        .any(|b| b.enabled && !b.image_slots.is_empty());
    // Nothing queued with slots and none skipped: they all had their pictures already (a block
    // made again that kept its own).
    let note = if !has_slots {
        Some(progress::NOTE_NO_PICTURES)
    } else {
        (done.skipped > 0).then_some(progress::NOTE_PICTURES_NOT_DRAWN)
    };
    run.progress.pictures(done.queued, note).await;
}

/// A generated worksheet's content: this run's blocks, levels and choices on top of what stays
/// the teacher's in the latest version (the objectives as they are now, the order of the
/// versions' codes, where the word list goes and its language).
async fn content_from_latest(
    run: &Run,
    blocks: Vec<Block>,
    chosen: Chosen,
    levels: Vec<Level>,
    notices: Vec<String>,
) -> AppResult<Content> {
    let latest = store::latest(run.db(), run.input.worksheet.id).await?;
    Ok(Content {
        objectives: run.objectives_for(&latest.content.objectives),
        show_objectives: chosen.settings.wants(GEN_OBJECTIVES),
        blocks,
        // T9: the students' codes of the versions in a random order (kept on regenerate).
        student_order: super::tiered::student_order_for(&levels, &latest.content.student_order),
        levels,
        // 字詞表的位置是老師選的，重新產生也留著。
        vocabulary_at_end: latest.content.vocabulary_at_end,
        vocabulary_language: latest.content.vocabulary_language,
        vocabulary_language_by_level: latest.content.vocabulary_language_by_level,
        chosen: Some(chosen),
        // A new generation is the 一般版 alone.
        differentiated_from: None,
        notices,
        class_design: run.class_design.clone(),
    })
}

/// Checks and saves a generated worksheet as a new version (`generate`), marks the worksheet
/// generated, queues its pictures when `pictures` and logs `worksheet_generated` with `extra`.
async fn save_generated(
    run: &Run,
    mut content: Content,
    pictures: bool,
    notify: bool,
    extra: Value,
) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    store::normalise_own(&mut content, "generated worksheet")?;
    // The share frames take turns through the PI's five (issue #543), what is shared aloud gets
    // its greeting and invitation (#687), and no step repeats from one block to the next (issue
    // #544): made sure of here, once, on what the model wrote.
    let frames = frames_wanted(&content, run);
    let frames_replaced = super::frames::rotate_share_frames(&mut content, frames);
    let steps_dropped = super::assemble::drop_repeated_steps(&mut content);
    // The steps that use a detail their questions lack are dropped unless that leaves fewer
    // than two steps, in which case the teacher is asked about them (issue #584).
    let steps_flagged = super::assemble::settle_review(&mut content);
    let missing_formats = super::assemble::note_missing_formats(
        &mut content,
        &run.input.worksheet.settings.answer_formats,
    );
    // The places the teacher asked for a picture in have a slot, whatever the model wrote.
    let asks = &ws.settings.pictures;
    let settled = super::images::asked::settle(&mut content, asks, run.run_no, None);
    content.notices.extend(settled.notices);
    let saved = store::save(db, ws.id, &content, None, &store::VersionSource::Generate).await?;
    store::set_generated(db, ws.id).await?;
    // Said wherever the teacher is (issue #631); opening the worksheet marks it read.
    if notify {
        notify_ready(run, "worksheet_ready").await;
    }
    if pictures {
        // The blocks passed their checks and are saved: their pictures are made in the background.
        queue_pictures(run, &content, &settled.first).await;
    }
    let mut details = json!({
        "worksheet_id": ws.id, "run_no": run.run_no, "version_no": saved.version_no,
        "blocks": content.blocks.len(), "levels": content.levels,
        "core_used": run.input.core.is_some(),
        "frames_replaced": frames_replaced, "steps_dropped": steps_dropped,
        "steps_flagged": steps_flagged, "missing_formats": missing_formats.len(),
        "pictures_asked": asks.len(), "pictures_added": settled.added,
    });
    if let (Some(d), Value::Object(extra)) = (details.as_object_mut(), extra) {
        d.extend(extra);
    }
    log_usage(db, ws.teacher_id, "worksheet_generated", details).await?;
    Ok(())
}

/// Whether the teacher wants sentence frames on this worksheet.
fn frames_wanted(content: &Content, run: &Run) -> bool {
    let settings = content.generation_settings(&run.input.worksheet.settings);
    super::assemble::frames_wanted(&super::assemble::selected_kinds(settings))
}

/// 「學習單做好了」 in the bell (issue #547): once per run and `event`. A failure is only logged.
async fn notify_ready(run: &Run, event: &str) {
    let ws = &run.input.worksheet;
    let title = if ws.title.trim().is_empty() {
        ws.filename.trim()
    } else {
        ws.title.trim()
    };
    let payload =
        json!({ "worksheet_id": ws.id, "title": title, "prep_session_id": ws.prep_session_id });
    let key = format!("{event}:{}:{}", ws.id, run.run_no);
    let sent = async {
        let mut conn = run.db().acquire().await?;
        crate::notifications::notify(
            &mut conn,
            ws.teacher_id,
            crate::notifications::Kind::WorksheetReady,
            payload,
            Some(&key),
        )
        .await
    };
    if let Err(e) = sent.await {
        tracing::warn!(
            worksheet_id = ws.id,
            "worksheet_ready notification failed: {e}"
        );
    }
}

// ---------------------------------------------------------------- one block again

/// Creates the jobs for regenerating one block (or joins the run in progress) and starts the
/// work. The block must exist in the latest version.
pub async fn start_block(state: &AppState, input: RunInput, block_id: &str) -> AppResult<()> {
    adapt::ensure_not_adapting(&state.db, input.worksheet.id).await?;
    check_material(&state.db, &input.worksheet).await?;
    let block = input
        .content
        .block(block_id)
        .cloned()
        .ok_or_else(|| AppError::not_found("找不到這個區塊。"))?;
    let pipeline = BlockPipeline::for_block(&state.db, &input, &block).await?;
    start(state, input, Planned::Block(Box::new(block), pipeline)).await?;
    Ok(())
}

/// Adds 加選活動 to a finished 單字學習單. A run in progress is not joined: what it is asked to
/// add would be lost.
pub async fn start_activities(
    state: &AppState,
    input: RunInput,
    extras: &[super::WordExtra],
) -> AppResult<()> {
    adapt::ensure_not_adapting(&state.db, input.worksheet.id).await?;
    check_material(&state.db, &input.worksheet).await?;
    let extras = vocab_add::wanted(&input.content, extras)?;
    vocab_sheet::check_words(vocab_sheet::sheet_words(&input))?;
    if !start(state, input, Planned::Activities(extras)).await? {
        return Err(AppError::Conflict(vocab_add::MSG_RUN_OPEN.to_string()));
    }
    Ok(())
}

/// What a block that does not need the teacher's material answers.
pub const MSG_NOT_EXTERNAL: &str = "這一區不需要另外的素材；想改題目可以用「改這一區」。";

/// 400/404 unless `block_id` is a block of the latest version that was generated from a template
/// section with `needs_external_material`.
pub async fn check_takes_material(
    state: &AppState,
    input: &RunInput,
    block_id: &str,
) -> AppResult<()> {
    let block = input
        .content
        .block(block_id)
        .cloned()
        .ok_or_else(|| AppError::not_found("找不到這個區塊。"))?;
    let Some((tpl, section)) = template::for_block(&state.db, &input.worksheet, &block).await?
    else {
        return Err(AppError::bad_request(MSG_NOT_EXTERNAL));
    };
    if !tpl.content.sections[section].needs_external_material {
        return Err(AppError::bad_request(MSG_NOT_EXTERNAL));
    }
    Ok(())
}

/// What handing material to a block answers while the worksheet has a run in progress.
pub const MSG_RUN_OPEN: &str = "學習單正在產生，等它做完再把素材交給 Manna。";

/// Every refusal of handing material to `block_id`, before anything is created or saved: the
/// worksheet is being adapted or its material is being read (as `start_block`), the block does
/// not take material ([`check_takes_material`]), or a run is in progress (409 [`MSG_RUN_OPEN`]).
pub async fn check_can_supply(state: &AppState, input: &RunInput, block_id: &str) -> AppResult<()> {
    adapt::ensure_not_adapting(&state.db, input.worksheet.id).await?;
    check_material(&state.db, &input.worksheet).await?;
    check_takes_material(state, input, block_id).await?;
    let worksheet_id = input.worksheet.id;
    expire_stale(state, &[worksheet_id]).await?;
    if jobs::has_open(&state.db, worksheet_id).await? {
        return Err(AppError::Conflict(MSG_RUN_OPEN.to_string()));
    }
    Ok(())
}

/// Regenerates the block from the teacher's material `material_id` (same guards and the same run
/// as [`start_block`]). Every refusal ([`check_can_supply`]) runs first, so a block that cannot
/// take the material leaves nothing created or saved. The field is then set on the worksheet as it
/// is now, under its lock, so an edit saved in between is kept instead of overwritten; a run that
/// starts between the check and [`start_block`] (two requests at the same moment) leaves the
/// material on the block, to be used by the next regeneration.
pub async fn start_block_with_material(
    state: &AppState,
    input: RunInput,
    block_id: &str,
    material_id: i64,
) -> AppResult<()> {
    check_can_supply(state, &input, block_id).await?;
    // Read first: a material that cannot be used is refused before anything is saved.
    let supplied = template::supplied(&state.db, input.worksheet.teacher_id, material_id).await?;
    let mut input = input;
    let source = crate::worksheet::store::VersionSource::Edit {
        action: Some("supply_material"),
        block_ids: Some(vec![block_id.to_string()]),
    };
    let saved = {
        let mut tx = state.db.begin().await?;
        let latest = crate::worksheet::store::lock_latest(&mut tx, input.worksheet.id).await?;
        let mut next = latest.content;
        let block = next
            .blocks
            .iter_mut()
            .find(|b| b.id == block_id)
            .ok_or_else(|| AppError::not_found("找不到這個區塊。"))?;
        block.supplied_material = Some(crate::worksheet::SuppliedMaterial {
            material_id: supplied.material_id,
            title: supplied.title.clone(),
        });
        let saved =
            crate::worksheet::store::save_in_tx(&mut tx, input.worksheet.id, &next, None, &source)
                .await?;
        tx.commit().await?;
        saved
    };
    input.content = saved.content;
    start_block(state, input, block_id).await
}

/// Runs the block regeneration of run `run_no` that the AI queue holds (the `block_regenerate`
/// job), to its end. Like [`run_queued`]: the run's jobs were made with the request, the block
/// is found by the id they carry, and a replayed job starts over.
pub async fn run_block_queued(
    state: &AppState,
    worksheet_id: i64,
    run_no: i32,
    track: &str,
    replay: bool,
) -> AppResult<()> {
    let db = state.db.clone();
    let rows = load_run_jobs(&db, worksheet_id, run_no).await?;
    let Some(block_id) = rows.iter().find_map(|r| r.2.clone()) else {
        return Ok(());
    };
    if rows.is_empty() || rows.iter().all(|r| r.3 == "done") {
        return Ok(());
    }
    let teacher_id = rows[0].4;
    let ids = step_ids(&rows);
    if replay {
        reset_run(&db, worksheet_id, run_no).await?;
    }
    let input = RunInput::load(&db, teacher_id, track, worksheet_id).await?;
    if let Some(extras) = vocab_add::marked(&block_id) {
        let opened = Opened {
            run_no,
            ids,
            how: Start::Await,
        };
        Box::pin(vocab_add::begin_add(state, input, extras, opened)).await;
        return Ok(());
    }
    let Some(block) = input.content.block(&block_id).cloned() else {
        return Err(AppError::not_found("找不到這個區塊。"));
    };
    BlockPipeline::for_block(&db, &input, &block)
        .await?
        .begin(
            state,
            input,
            block,
            Opened {
                run_no,
                ids,
                how: Start::Await,
            },
        )
        .await;
    Ok(())
}

/// Puts the jobs of a run back to queued (a replay starts over).
async fn reset_run(db: &PgPool, worksheet_id: i64, run_no: i32) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE worksheet_jobs SET status = 'queued', outcome = NULL, message = NULL,
                interaction_id = NULL, context = '[]', phase = '排隊中',
                started_at = NULL, finished_at = NULL
          WHERE worksheet_id = $1 AND run_no = $2",
    )
    .bind(worksheet_id)
    .bind(run_no)
    .execute(db)
    .await?;
    Ok(())
}

/// The word banks of a generated worksheet get their parts of speech and meanings (one model
/// call for the whole worksheet). A failure never fails the generation: the words print
/// without a part of speech and the notice says so.
async fn fill_word_banks(
    run: &Run,
    teacher_id: i64,
    worksheet_id: i64,
    lesson_id: Option<i64>,
    content: &mut Content,
) {
    let scope = super::key_vocab::Scope {
        tables: false,
        banks: true,
    };
    match super::key_vocab::fill(
        &run.state,
        teacher_id,
        worksheet_id,
        lesson_id,
        content,
        run.lexicon.as_deref(),
        scope,
    )
    .await
    {
        Ok(done) => content.notices.extend(done.notice),
        Err(e) => tracing::warn!("word bank meanings: {e}"),
    }
}

async fn skip(run: &Run, job_id: Option<&i64>, message: &str) -> sqlx::Result<()> {
    match job_id {
        Some(id) => {
            run.record_outcome(*id, "skipped", Some(message), None, &[])
                .await
        }
        None => Ok(()),
    }
}

/// Puts a regenerated block in place of `old` in the worksheet as it is now, keeping `old` for
/// undo. `asked_slots`: this run's step asked the model for picture slots. `notices` are added
/// to the worksheet's.
async fn replace_block(
    run: &Run,
    old: &Block,
    mut block: Block,
    asked_slots: bool,
    interaction_id: i64,
    notices: Vec<String>,
) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    block.id = old.id.clone();
    block.enabled = old.enabled;
    block.sop_block_id = old.sop_block_id.clone();
    // Item and scaffold ids must not collide with the ones of other blocks.
    for (i, item) in block.items.iter_mut().enumerate() {
        item.id = format!("{}-r{}i{}", old.id, run.run_no, i + 1);
    }
    for (i, s) in block.scaffolds.iter_mut().enumerate() {
        s.id = format!("{}-r{}s{}", old.id, run.run_no, i + 1);
    }
    // Replace it in the worksheet as it is now; keep what it was, for undo.
    let latest = store::latest(db, ws.id).await?;
    let mut next = latest.content;
    // What the teacher asked for in this block's place, in the generation the block is from.
    let place = super::images::asked::place_of(old.kind);
    let ask: Vec<super::PictureAsk> =
        super::images::asked::ask_for(&next.generation_settings(&ws.settings).pictures, place)
            .cloned()
            .into_iter()
            .collect();
    // Picture slots: the new block's (new ids, so they get new pictures) when this run asked
    // for them; otherwise the old block's stay, with their pictures. They also stay when the
    // model wrote none for a warm-up, an exit ticket or an asked place.
    let none_written =
        block.image_slots.is_empty() && (old.kind != super::BlockKind::Activity || !ask.is_empty());
    if asked_slots && !none_written {
        for (i, s) in block.image_slots.iter_mut().enumerate() {
            s.id = format!("{}-r{}p{}", old.id, run.run_no, i + 1);
        }
    } else {
        block.image_slots = old.image_slots.clone();
    }
    let Some(slot) = next.blocks.iter_mut().find(|b| b.id == old.id) else {
        return Ok(());
    };
    let previous = std::mem::replace(slot, block);
    let frames = frames_wanted(&next, run);
    super::frames::frame_shared_again(&mut next, &old.id, frames);
    next.notices.extend(notices);
    // An asked place (this block's only) still has a slot.
    let settled = super::images::asked::settle(&mut next, &ask, run.run_no, Some(&old.id));
    // V2: the task words follow the instructions as they are now (the 完整學習單 only).
    super::task_words::refresh(&mut next, run.lexicon.as_deref());
    store::normalise_own(&mut next, "regenerated block")?;
    // 字詞表鷹架: the part of speech (the word list's, else one model call for all the words
    // of the worksheet) and the meanings of each word, so the sheet can print them.
    fill_word_banks(run, ws.teacher_id, ws.id, ws.lesson_id, &mut next).await;
    store::normalise_own(&mut next, "word banks")?;
    let mut tx = db.begin().await?;
    let source = store::VersionSource::Regenerate {
        interaction_id,
        block_ids: vec![old.id.clone()],
    };
    let saved = store::save_in_tx(&mut tx, ws.id, &next, None, &source).await?;
    store::push_history(&mut *tx, ws.id, &previous, Some(interaction_id)).await?;
    tx.commit().await?;
    queue_pictures(run, &next, &settled.first).await;
    log_usage(
        db,
        ws.teacher_id,
        "worksheet_block_regenerated",
        json!({
            "worksheet_id": ws.id, "block_id": old.id, "kind": old.kind,
            "run_no": run.run_no, "version_no": saved.version_no,
            "core_used": run.input.core.is_some(),
        }),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_generation_knows_the_blocks_it_will_make() {
        use BlockKind::{Activity, ExitTicket, Warmup};
        let mut settings = crate::worksheet::Settings::default();
        let kinds = |s: &_| Pipeline::Classic.block_kinds(s).unwrap();
        assert_eq!(kinds(&settings), [Activity, Warmup, ExitTicket]);
        settings.generation = vec![GEN_OBJECTIVES.to_string()];
        settings.skip_exit_ticket = true;
        assert_eq!(kinds(&settings), [Activity]);
        assert_eq!(Pipeline::Versions.block_kinds(&settings), None);
    }

    #[test]
    fn budgets_follow_the_size_of_the_request() {
        // Measured: 4 paragraphs ≈ 2,100 tokens, 6 paragraphs ≈ 2,650.
        assert_eq!(tasks_max_tokens(1), 3000);
        assert_eq!(tasks_max_tokens(4), 3900);
        assert_eq!(tasks_max_tokens(6), 5100);
        // A long material gets a larger budget, up to the cap.
        assert_eq!(tasks_max_tokens(12), 8700);
        assert!(tasks_max_tokens(40) > 6000);
        assert_eq!(tasks_max_tokens(40), TASKS_MAX_TOKENS);
        assert_eq!(tasks_max_tokens(132), TASKS_MAX_TOKENS);
        // Measured: 7 targets ≈ 1,550 tokens.
        assert_eq!(scaffolds_max_tokens(1, 0), 2000);
        assert_eq!(scaffolds_max_tokens(7, 0), 3250);
        // Every question may have a frame and a hint (issue #272).
        assert_eq!(scaffolds_max_tokens(7, 21), 4930);
        assert_eq!(scaffolds_max_tokens(10, 30), 6700);
        assert_eq!(scaffolds_max_tokens(30, 0), SCAFFOLDS_MAX_TOKENS);
        assert_eq!(scaffolds_max_tokens(12, 60), SCAFFOLDS_MAX_TOKENS);
    }
}
