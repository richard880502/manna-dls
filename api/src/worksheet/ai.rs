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

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};
use sqlx::PgPool;

use super::assemble::{self, EXIT_ID, WARMUP_ID};
use super::checks::{self};
use super::schemas::{RawBlock, RawScaffoldSet, TARGET_WARMUP};
use super::store::{self, Worksheet};
use super::{
    resolve, student_tasks, Block, BlockKind, Chosen, Content, Level, ANSWER_FORMATS,
    GEN_OBJECTIVES, GEN_WARMUP,
};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::materials::detect;
use crate::progress::{Step, Stored};
use crate::AppState;

pub mod adapt;
pub mod adopt;
pub mod bloom;
mod candidates;
mod jobs;
pub mod revise;
mod run;
mod steps;
pub mod template;

pub use candidates::{candidate_line, key_word_candidates};
pub use jobs::{is_running, jobs, progress, run_steps, running, runs_steps, Job, JobStep, RunRef};
pub use run::RunInput;

use jobs::{
    drive, expire_stale, mark_outcome, mark_running, open_progress, open_run, pictures_step,
    queue_block, queue_run, step_ids, Close, JobRow, Start,
};
use run::Run;
use steps::{
    close, run_step, step_exit, step_scaffolds, step_tasks, step_warmup, target_of_raw,
    target_of_warmup, ScaffoldTarget, StepCall, StepInfo, StepResult, TasksRequest,
};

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
    Template(Box<template::TemplateUse>),
}

impl Pipeline {
    async fn for_generation(db: &PgPool, worksheet: &Worksheet) -> AppResult<Self> {
        if worksheet.settings.output.by_bloom() {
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
            Self::Template(_) => &[JobStep::Template],
        }
    }

    // A replay follows the jobs already stored for this run.
    async fn from_jobs(
        db: &PgPool,
        worksheet: &Worksheet,
        ids: &HashMap<JobStep, i64>,
    ) -> AppResult<Self> {
        if ids.contains_key(&JobStep::Template) {
            let tpl = template::for_generation(db, worksheet)
                .await?
                .ok_or_else(|| AppError::bad_request("這份學習單用的版型已經不能用了。"))?;
            Ok(Self::Template(Box::new(tpl)))
        } else if ids.contains_key(&JobStep::Bloom) {
            Ok(Self::Levels)
        } else {
            Ok(Self::Classic)
        }
    }

    async fn begin(
        self,
        state: &AppState,
        input: RunInput,
        run_no: i32,
        ids: HashMap<JobStep, i64>,
        how: Start,
    ) {
        match self {
            Self::Classic => begin_generation(state, input, run_no, ids, how).await,
            Self::Levels => bloom::begin_generation(state, input, run_no, ids, how).await,
            Self::Template(tpl) => {
                template::begin_generation(state, input, *tpl, run_no, ids, how).await
            }
        }
    }
}

enum BlockPipeline {
    Classic,
    Level(super::Bloom),
    Template(Box<template::TemplateUse>, usize),
}

impl BlockPipeline {
    fn steps(&self, block: &Block) -> &'static [JobStep] {
        match self {
            Self::Classic => block_steps(block),
            Self::Level(_) => &[JobStep::Bloom, JobStep::BloomCheck],
            Self::Template(..) => &[JobStep::Template],
        }
    }

    // Regeneration follows the current block, with template sections taking priority.
    async fn for_block(db: &PgPool, input: &RunInput, block: &Block) -> AppResult<Self> {
        if let Some((tpl, section)) = template::for_block(db, &input.worksheet, block).await? {
            Ok(Self::Template(Box::new(tpl), section))
        } else if let Some(level) = bloom::level_of_block(input, block) {
            Ok(Self::Level(level))
        } else {
            Ok(Self::Classic)
        }
    }

    async fn begin(
        self,
        state: &AppState,
        input: RunInput,
        block: Block,
        run_no: i32,
        ids: HashMap<JobStep, i64>,
        how: Start,
    ) {
        match self {
            Self::Classic => begin_block(state, input, block, run_no, ids, how).await,
            Self::Level(level) => {
                bloom::begin_block(state, input, block, level, run_no, ids, how).await
            }
            Self::Template(tpl, section) => {
                template::begin_block(state, input, block, *tpl, section, run_no, ids, how).await
            }
        }
    }
}

enum Planned {
    Generation(Pipeline),
    Block(Box<Block>, BlockPipeline),
}

async fn start(state: &AppState, input: RunInput, planned: Planned) -> AppResult<()> {
    let worksheet_id = input.worksheet.id;
    expire_stale(state, &[worksheet_id]).await?;
    let (steps, block_id, queue) = match &planned {
        Planned::Generation(pipeline) => (pipeline.steps(), None, queue_run(state, &input)),
        Planned::Block(block, pipeline) => (
            pipeline.steps(block),
            Some(block.id.as_str()),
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
        block_id,
        queue.as_ref(),
    )
    .await?
    else {
        return Ok(());
    };
    match planned {
        Planned::Generation(pipeline) => pipeline.begin(state, input, run_no, ids, how).await,
        Planned::Block(block, pipeline) => {
            pipeline.begin(state, input, *block, run_no, ids, how).await
        }
    }
    Ok(())
}

/// Creates the jobs of a generation (or joins the run in progress) and starts the work.
pub async fn start_generation(state: &AppState, input: RunInput) -> AppResult<()> {
    adapt::ensure_not_adapting(&state.db, input.worksheet.id).await?;
    check_material(&state.db, &input.worksheet).await?;
    let pipeline = Pipeline::for_generation(&state.db, &input.worksheet).await?;
    start(state, input, Planned::Generation(pipeline)).await
}

/// The progress and the work of the four-step generation of run `run_no`.
async fn begin_generation(
    state: &AppState,
    input: RunInput,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    // The warm-up is written when it is ticked, or when nothing is (the usual set has it).
    let settings = &input.worksheet.settings;
    let warmup = settings.generation.is_empty() || settings.wants(GEN_WARMUP);
    let tracker = open_progress(
        state,
        worksheet_id,
        run_no,
        [
            Some(Step::new(JobStep::Tasks.as_str(), L_TASKS)),
            warmup.then(|| Step::new(JobStep::Warmup.as_str(), L_WARMUP)),
            Some(Step::new(JobStep::Scaffolds.as_str(), L_SCAFFOLDS)),
            Some(Step::new(JobStep::ExitTicket.as_str(), L_EXIT)),
            pictures_step(state),
        ]
        .into_iter()
        .flatten(),
    )
    .await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let hold = ids.get(&JobStep::ExitTicket).copied();
        let run = Run::new(&state2, input, run_no, hold, progress).await?;
        generate(&run, &ids).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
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
        .begin(state, input, run_no, ids, Start::Await)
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

/// Records the pictures a saved version queued (their step of the progress is read from them).
async fn queue_pictures(run: &Run, content: &Content) {
    let ws = &run.input.worksheet;
    let ids = super::images::enqueue_logged(&run.state, ws.id, ws.teacher_id, content).await;
    run.progress.pictures(ids).await;
}

async fn generate(run: &Run, jobs: &HashMap<JobStep, i64>) -> AppResult<()> {
    let _db = run.db();
    let ws = &run.input.worksheet;
    let material = &ws.material;
    let mut chosen = resolve(
        &ws.settings,
        material,
        !run.objectives.is_empty(),
        &run.input.class_profile,
        run.hard_share,
    );
    if !chosen.settings.wants(GEN_WARMUP) {
        run.progress.skip(JobStep::Warmup.as_str()).await;
    }
    if chosen.settings.skip_exit_ticket {
        run.progress.skip(JobStep::ExitTicket.as_str()).await;
    }
    let levels = chosen.settings.levels.clone();
    let ticked = assemble::selected_kinds(&chosen.settings);
    let objective_ids = run.objective_ids();
    let mut notices: Vec<String> = Vec::new();

    // ---- (c) tasks
    let tasks = step_tasks(
        run,
        jobs[&JobStep::Tasks],
        TasksRequest {
            chosen: &chosen,
            only: None,
            practice: None,
        },
    )
    .await?;
    let raw_blocks: Vec<RawBlock> = tasks.as_ref().map(|(b, _)| b.clone()).unwrap_or_default();
    if !raw_blocks.is_empty() {
        // What Manna decided where the teacher left a block empty is reported back (spec §4.6).
        if chosen.auto.iter().any(|a| a == "student_tasks") {
            chosen.settings.student_tasks = student_tasks()
                .into_iter()
                .filter(|l| {
                    raw_blocks
                        .iter()
                        .any(|b| b.student_tasks.iter().any(|t| t == l))
                })
                .map(str::to_string)
                .collect();
        }
        if chosen.auto.iter().any(|a| a == "answer_formats") {
            chosen.settings.answer_formats = ANSWER_FORMATS
                .into_iter()
                .filter(|l| {
                    raw_blocks
                        .iter()
                        .flat_map(|b| &b.items)
                        .any(|i| i.answer_format == *l)
                })
                .map(str::to_string)
                .collect();
        }
        let missing = checks::uncovered_paragraphs(&raw_blocks, run.paragraphs.len());
        if !missing.is_empty() {
            notices.push(format!(
                "第 {} 段沒有對應的任務，可以自己加一個區塊。",
                missing
                    .iter()
                    .map(i64::to_string)
                    .collect::<Vec<_>>()
                    .join("、")
            ));
        }
    }
    let task_prompts: Vec<String> = raw_blocks
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.prompt_en.clone()))
        .collect();
    let all_answers: Vec<String> = raw_blocks
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.answer_en.clone()))
        .collect();

    // ---- (d) warm-up
    let warmup = if chosen.settings.wants(GEN_WARMUP) {
        Some(
            step_warmup(
                run,
                jobs[&JobStep::Warmup],
                chosen.settings.minutes,
                &raw_blocks,
            )
            .await?,
        )
    } else {
        run.record_outcome(
            jobs[&JobStep::Warmup],
            "skipped",
            Some("沒有勾選「加入暖身活動」。"),
            None,
            &[],
        )
        .await?;
        None
    };

    // ---- (e) scaffolds
    let mut targets: Vec<ScaffoldTarget> = Vec::new();
    if let Some(Ok((w, _))) = &warmup {
        targets.push(target_of_warmup(w));
    }
    targets.extend(raw_blocks.iter().map(target_of_raw));
    let scaffold_sets: Vec<RawScaffoldSet> = if targets.is_empty() {
        run.record_outcome(
            jobs[&JobStep::Scaffolds],
            "skipped",
            Some("沒有可以安排鷹架的區塊。"),
            None,
            &[],
        )
        .await?;
        run.progress.skip(JobStep::Scaffolds.as_str()).await;
        Vec::new()
    } else {
        match step_scaffolds(
            run,
            jobs[&JobStep::Scaffolds],
            &chosen,
            &targets,
            &all_answers,
        )
        .await?
        {
            Ok((sets, _)) => sets,
            Err(reason) => {
                notices.push(format!(
                    "鷹架沒有產生成功（{reason}）；目前每個區塊只有程式自動加入的分步指示，可以自己補上或重新產生區塊。"
                ));
                Vec::new()
            }
        }
    };
    let set_for = |target: &str| scaffold_sets.iter().find(|s| s.target == target);

    // ---- (f) exit ticket
    // The lesson's SOP can leave the exit ticket out (「產生設定」 on its last step). Its job is
    // the run's last one: it is held open like a written exit ticket until the sheet is saved.
    let exit = if chosen.settings.skip_exit_ticket {
        run.record_outcome(
            jobs[&JobStep::ExitTicket],
            "skipped",
            Some("課例 SOP 的產生設定沒有要 Exit ticket。"),
            None,
            &[],
        )
        .await?;
        None
    } else {
        Some(
            step_exit(
                run,
                jobs[&JobStep::ExitTicket],
                chosen.settings.minutes,
                &raw_blocks,
                &task_prompts,
            )
            .await?,
        )
    };

    if let Some(Ok((items, _))) = &exit {
        notices.extend(run.uncovered_notice(items));
    }

    // ---- assembly, in code: warm-up first, activity blocks in paragraph order, exit ticket last
    let mut blocks: Vec<Block> = Vec::new();
    match &warmup {
        Some(Ok((w, _))) => {
            let mut block = assemble::warmup_block(w, material, &levels);
            assemble::attach_scaffolds(&mut block, set_for(TARGET_WARMUP), &levels, &ticked);
            blocks.push(block);
        }
        Some(Err(reason)) => blocks.push(assemble::placeholder(
            BlockKind::Warmup,
            WARMUP_ID,
            &empty_message("暖身", reason),
            material,
        )),
        None => {}
    }
    match &tasks {
        Ok(_) => {
            let mut used_seed_blocks: HashSet<String> = HashSet::new();
            for (i, raw) in raw_blocks.iter().enumerate() {
                let id = format!("r{}b{}", run.run_no, i + 1);
                let mut block =
                    assemble::activity_block(&id, raw, material, &levels, &objective_ids);
                block.sop_block_id = sop_block_for(ws, &block.paragraph_ids, &mut used_seed_blocks);
                assemble::attach_scaffolds(&mut block, set_for(&raw.block_id), &levels, &ticked);
                assemble::lift_frames(&mut block, &run.passage);
                blocks.push(block);
            }
        }
        Err(reason) => blocks.push(assemble::placeholder(
            BlockKind::Activity,
            &format!("r{}b1", run.run_no),
            &empty_message("主要任務", reason),
            material,
        )),
    }
    match &exit {
        None => {}
        Some(Ok((items, _))) => {
            let mut block = assemble::exit_block(items, &levels, &objective_ids);
            assemble::attach_scaffolds(&mut block, None, &levels, &ticked);
            assemble::lift_frames(&mut block, &run.passage);
            blocks.push(block);
        }
        Some(Err(reason)) => blocks.push(assemble::placeholder(
            BlockKind::ExitTicket,
            EXIT_ID,
            &empty_message("Exit ticket", reason),
            material,
        )),
    }

    let mut content = content_from_latest(run, blocks, chosen, levels, notices).await?;
    // V2: the words of the instructions, with Chinese hints, in the vocabulary section.
    super::task_words::refresh(&mut content, run.lexicon.as_deref());
    content.normalise().map_err(|e| {
        AppError::Internal(anyhow::anyhow!(
            "assembled worksheet failed validation: {e}"
        ))
    })?;
    // 字詞表鷹架: the part of speech (the word list's, else one model call for all the words
    // of the worksheet) and the meanings of each word, so the sheet can print them.
    fill_word_banks(run, ws.teacher_id, ws.id, ws.lesson_id, &mut content).await;
    let auto = content.chosen.as_ref().map(|c| c.auto.clone());
    save_generated(
        run,
        content,
        true,
        json!({
            "auto": auto,
            "steps": {
                "tasks": tasks.is_ok(), "warmup": warmup.as_ref().map(|w| w.is_ok()),
                "scaffolds": !scaffold_sets.is_empty(), "exit_ticket": exit.as_ref().is_some_and(|e| e.is_ok()),
            },
        }),
    )
    .await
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
        chosen: Some(chosen),
        notices,
    })
}

/// Checks and saves a generated worksheet as a new version (`generate`), marks the worksheet
/// generated, queues its pictures when `pictures` and logs `worksheet_generated` with `extra`.
async fn save_generated(
    run: &Run,
    mut content: Content,
    pictures: bool,
    extra: Value,
) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    content.normalise().map_err(|e| {
        AppError::Internal(anyhow::anyhow!(
            "generated worksheet failed validation: {e}"
        ))
    })?;
    let saved = store::save(db, ws.id, &content, None, &store::VersionSource::Generate).await?;
    store::set_generated(db, ws.id).await?;
    if pictures {
        // The blocks passed their checks and are saved: their pictures are made in the background.
        queue_pictures(run, &content).await;
    }
    let mut details = json!({
        "worksheet_id": ws.id, "run_no": run.run_no, "version_no": saved.version_no,
        "blocks": content.blocks.len(), "levels": content.levels,
        "core_used": run.input.core.is_some(),
    });
    if let (Some(d), Value::Object(extra)) = (details.as_object_mut(), extra) {
        d.extend(extra);
    }
    log_usage(db, ws.teacher_id, "worksheet_generated", details).await?;
    Ok(())
}

/// The SOP task block a generated block corresponds to: the first seed block with the same set
/// of paragraphs that is not taken yet.
fn sop_block_for(
    worksheet: &Worksheet,
    paragraph_ids: &[String],
    used: &mut HashSet<String>,
) -> Option<String> {
    let wanted: HashSet<&str> = paragraph_ids.iter().map(String::as_str).collect();
    for seed in &worksheet.brief.tasks {
        let Some(sop_block_id) = &seed.sop_block_id else {
            continue;
        };
        let own: HashSet<&str> = seed.paragraph_ids.iter().map(String::as_str).collect();
        if own == wanted && !used.contains(sop_block_id) {
            used.insert(sop_block_id.clone());
            return Some(sop_block_id.clone());
        }
    }
    None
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
    start(state, input, Planned::Block(Box::new(block), pipeline)).await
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

/// The steps of regenerating `block` by the four-step generation.
fn block_steps(block: &Block) -> &'static [JobStep] {
    match block.kind {
        BlockKind::Activity => &[JobStep::Tasks, JobStep::Scaffolds],
        BlockKind::Warmup => &[JobStep::Warmup, JobStep::Scaffolds],
        BlockKind::ExitTicket => &[JobStep::ExitTicket],
    }
}

/// The progress and the work of regenerating one block of run `run_no`.
async fn begin_block(
    state: &AppState,
    input: RunInput,
    block: Block,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let steps = block_steps(&block);
    // Only an activity block asks for picture slots.
    let plan: Vec<Step> = match block.kind {
        BlockKind::Activity => [
            Some(Step::new(JobStep::Tasks.as_str(), L_TASKS_AGAIN)),
            Some(Step::new(JobStep::Scaffolds.as_str(), L_SCAFFOLDS)),
            pictures_step(state),
        ]
        .into_iter()
        .flatten()
        .collect(),
        BlockKind::Warmup => vec![
            Step::new(JobStep::Warmup.as_str(), L_WARMUP_AGAIN),
            Step::new(JobStep::Scaffolds.as_str(), L_SCAFFOLDS),
        ],
        BlockKind::ExitTicket => vec![Step::new(JobStep::ExitTicket.as_str(), L_EXIT_AGAIN)],
    };
    let tracker = open_progress(state, worksheet_id, run_no, plan).await;
    let last_step = steps.last().copied();
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let hold = last_step.and_then(|s| ids.get(&s)).copied();
        let run = Run::new(&state2, input, run_no, hold, progress).await?;
        regenerate(&run, &ids, block).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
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
    let Some(block) = input.content.block(&block_id).cloned() else {
        return Err(AppError::not_found("找不到這個區塊。"));
    };
    BlockPipeline::for_block(&db, &input, &block)
        .await?
        .begin(state, input, block, run_no, ids, Start::Await)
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

async fn regenerate(run: &Run, jobs: &HashMap<JobStep, i64>, old: Block) -> AppResult<()> {
    let ws = &run.input.worksheet;
    let material = &ws.material;
    let content = &run.input.content;
    // The settings of the generation this block belongs to; before any, what is ticked now.
    let chosen = content.chosen.clone().unwrap_or_else(|| {
        resolve(
            &ws.settings,
            material,
            !run.objectives.is_empty(),
            &run.input.class_profile,
            run.hard_share,
        )
    });
    let levels: Vec<Level> = if content.levels.is_empty() {
        chosen.settings.levels.clone()
    } else {
        content.levels.clone()
    };
    let ticked = assemble::selected_kinds(&chosen.settings);
    let objective_ids = run.objective_ids();
    let others: Vec<&Block> = content
        .blocks
        .iter()
        .filter(|b| b.id != old.id && b.kind == BlockKind::Activity)
        .collect();
    let other_prompts: Vec<String> = others
        .iter()
        .flat_map(|b| b.items.iter().map(|i| i.prompt.clone()))
        .collect();
    let (block, interaction_id) = match old.kind {
        BlockKind::Activity => {
            let mut nos: Vec<i64> = old
                .paragraph_ids
                .iter()
                .filter_map(|id| material.no_of(id))
                .map(|n| n as i64)
                .collect();
            if nos.is_empty() {
                nos = (1..=run.paragraphs.len() as i64).collect();
            }
            let core = old
                .items
                .iter()
                .filter(|i| i.levels.len() == levels.len())
                .count();
            let budget = core
                .clamp(1, 6)
                .max(if old.items.is_empty() { 2 } else { 1 });
            let tasks = step_tasks(
                run,
                jobs[&JobStep::Tasks],
                TasksRequest {
                    chosen: &chosen,
                    only: Some((&nos, budget, other_prompts.clone())),
                    practice: old.practice,
                },
            )
            .await?;
            let Ok((raw, interaction_id)) = tasks else {
                skip(run, jobs.get(&JobStep::Scaffolds), SKIPPED).await?;
                return Ok(());
            };
            let Some(mut raw) = raw.into_iter().next() else {
                skip(run, jobs.get(&JobStep::Scaffolds), SKIPPED).await?;
                return Ok(());
            };
            // Q4: the block keeps its place in 示範 → 獨立應用.
            if let Some(p) = old.practice {
                raw.practice = Some(p.label().to_string());
            }
            let mut block =
                assemble::activity_block(&old.id, &raw, material, &levels, &objective_ids);
            if old.paragraph_ids.is_empty() {
                block.paragraph_ids = Vec::new();
            }
            let answers: Vec<String> = raw.items.iter().map(|i| i.answer_en.clone()).collect();
            let sets = step_scaffolds(
                run,
                jobs[&JobStep::Scaffolds],
                &chosen,
                &[target_of_raw(&raw)],
                &answers,
            )
            .await?
            .map(|(sets, _)| sets)
            .unwrap_or_default();
            assemble::attach_scaffolds(&mut block, sets.first(), &levels, &ticked);
            assemble::lift_frames(&mut block, &run.passage);
            (block, interaction_id)
        }
        BlockKind::Warmup => {
            let summary_blocks: Vec<RawBlock> = Vec::new();
            let warmup = step_warmup(
                run,
                jobs[&JobStep::Warmup],
                chosen.settings.minutes,
                &summary_blocks,
            )
            .await?;
            let Ok((w, interaction_id)) = warmup else {
                skip(run, jobs.get(&JobStep::Scaffolds), SKIPPED).await?;
                return Ok(());
            };
            let mut block = assemble::warmup_block(&w, material, &levels);
            let sets = step_scaffolds(
                run,
                jobs[&JobStep::Scaffolds],
                &chosen,
                &[target_of_warmup(&w)],
                &[],
            )
            .await?
            .map(|(sets, _)| sets)
            .unwrap_or_default();
            assemble::attach_scaffolds(&mut block, sets.first(), &levels, &ticked);
            (block, interaction_id)
        }
        BlockKind::ExitTicket => {
            let exit = step_exit(
                run,
                jobs[&JobStep::ExitTicket],
                chosen.settings.minutes,
                &[],
                &other_prompts,
            )
            .await?;
            let Ok((items, interaction_id)) = exit else {
                return Ok(());
            };
            let mut block = assemble::exit_block(&items, &levels, &objective_ids);
            assemble::attach_scaffolds(&mut block, None, &levels, &ticked);
            assemble::lift_frames(&mut block, &run.passage);
            let notices: Vec<String> = run.uncovered_notice(&items).into_iter().collect();
            replace_block(run, &old, block, interaction_id, notices).await?;
            return Ok(());
        }
    };
    replace_block(run, &old, block, interaction_id, Vec::new()).await
}

/// Puts a regenerated block in place of `old` in the worksheet as it is now, keeping `old` for
/// undo. `notices` are added to the worksheet's.
async fn replace_block(
    run: &Run,
    old: &Block,
    mut block: Block,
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
    // Picture slots: the new block's (new ids, so they get new pictures) when this run asked
    // for slots; otherwise the old block's stay, with their pictures.
    if run.slot_rules.is_empty() {
        block.image_slots = old.image_slots.clone();
    } else {
        for (i, s) in block.image_slots.iter_mut().enumerate() {
            s.id = format!("{}-r{}p{}", old.id, run.run_no, i + 1);
        }
    }

    // Replace it in the worksheet as it is now; keep what it was, for undo.
    let latest = store::latest(db, ws.id).await?;
    let mut next = latest.content;
    let Some(slot) = next.blocks.iter_mut().find(|b| b.id == old.id) else {
        return Ok(());
    };
    let previous = std::mem::replace(slot, block);
    next.notices.extend(notices);
    // V2: the task words follow the instructions as they are now (the 完整學習單 only).
    super::task_words::refresh(&mut next, run.lexicon.as_deref());
    next.normalise().map_err(|e| {
        AppError::Internal(anyhow::anyhow!("regenerated block failed validation: {e}"))
    })?;
    // 字詞表鷹架: the part of speech (the word list's, else one model call for all the words
    // of the worksheet) and the meanings of each word, so the sheet can print them.
    fill_word_banks(run, ws.teacher_id, ws.id, ws.lesson_id, &mut next).await;
    next.normalise()
        .map_err(|e| AppError::Internal(anyhow::anyhow!("word banks failed validation: {e}")))?;
    let mut tx = db.begin().await?;
    let source = store::VersionSource::Regenerate {
        interaction_id,
        block_ids: vec![old.id.clone()],
    };
    let saved = store::save_in_tx(&mut tx, ws.id, &next, None, &source).await?;
    store::push_history(&mut *tx, ws.id, &previous, Some(interaction_id)).await?;
    tx.commit().await?;
    queue_pictures(run, &next).await;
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
