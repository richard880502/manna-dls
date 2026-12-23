//! Four-step worksheet generation and regeneration.

use super::class_design;
use super::steps::{
    step_exit, step_scaffolds, step_tasks, step_warmup, target_of_raw, target_of_warmup,
    ScaffoldTarget, TasksRequest,
};
use super::{
    content_from_latest, drive, empty_message, fill_word_banks, open_progress, pictures_step,
    replace_block, save_generated, skip, JobStep, Run, RunInput, Start, L_EXIT, L_EXIT_AGAIN,
    L_SCAFFOLDS, L_TASKS, L_TASKS_AGAIN, L_WARMUP, L_WARMUP_AGAIN, SKIPPED,
};
use crate::error::{AppError, AppResult};
use crate::progress::Step;
use crate::worksheet::assemble::{self, EXIT_ID, WARMUP_ID};
use crate::worksheet::images::asked;
use crate::worksheet::schemas::{RawBlock, RawScaffoldSet, TARGET_WARMUP};
use crate::worksheet::store::Worksheet;
use crate::worksheet::{
    checks, resolve, student_tasks, Block, BlockKind, Level, PictureAsk, PicturePlace,
    ANSWER_FORMATS, GEN_WARMUP,
};
use crate::AppState;
use serde_json::json;
use std::collections::{HashMap, HashSet};

/// The progress and the work of the four-step generation of run `run_no`.
pub(super) async fn begin_generation(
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
            pictures_step(state, !settings.pictures.is_empty()),
        ]
        .into_iter()
        .flatten(),
    )
    .await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let hold = ids.get(&JobStep::ExitTicket).copied();
        let mut run = Run::new(&state2, input, run_no, hold, progress).await?;
        class_design::design(&mut run, ids[&JobStep::Tasks]).await?;
        generate(&run, &ids).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
}

async fn generate(run: &Run, jobs: &HashMap<JobStep, i64>) -> AppResult<()> {
    let _db = run.db();
    let ws = &run.input.worksheet;
    let material = &ws.material;
    let mut chosen = resolve(&ws.settings, material, !run.objectives.is_empty());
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
                &chosen.settings.pictures,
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

    // The questions are written: the page shows them while the rest is made (issue #547).
    run.progress
        .preview(
            JobStep::Tasks.as_str(),
            raw_blocks
                .iter()
                .flat_map(|b| b.items.iter())
                .map(|i| i.prompt_en.clone())
                .collect(),
        )
        .await;

    // ---- (e) scaffolds
    let mut targets: Vec<ScaffoldTarget> = Vec::new();
    if let Some(Ok(((w, _), _))) = &warmup {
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
            true,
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
                &chosen.settings.pictures,
            )
            .await?,
        )
    };

    if let Some(Ok(((items, _), _))) = &exit {
        notices.extend(run.uncovered_notice(items));
    }

    // ---- assembly, in code: warm-up first, activity blocks in paragraph order, exit ticket last
    let mut blocks: Vec<Block> = Vec::new();
    match &warmup {
        Some(Ok(((w, slots), _))) => {
            let mut block = assemble::warmup_block(w, material, &levels);
            block.image_slots = slots.clone();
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
        Some(Ok(((items, slots), _))) => {
            let mut block = assemble::exit_block(items, &levels, &objective_ids);
            block.image_slots = slots.clone();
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
    crate::worksheet::task_words::refresh(&mut content, run.lexicon.as_deref());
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
        true, true,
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

/// The steps of regenerating `block` by the four-step generation.
pub(super) fn block_steps(block: &Block) -> &'static [JobStep] {
    match block.kind {
        BlockKind::Activity => &[JobStep::Tasks, JobStep::Scaffolds],
        BlockKind::Warmup => &[JobStep::Warmup, JobStep::Scaffolds],
        BlockKind::ExitTicket => &[JobStep::ExitTicket],
    }
}

/// The progress and the work of regenerating one block of run `run_no`.
pub(super) async fn begin_block(
    state: &AppState,
    input: RunInput,
    block: Block,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let steps = block_steps(&block);
    // An activity block always asks for picture slots; a warm-up or exit ticket only when the
    // teacher asked for a picture there or mentions one.
    let settings = input.content.generation_settings(&input.worksheet.settings);
    let asked = asked::ask_for(&settings.pictures, asked::place_of(block.kind)).is_some();
    let pictures = (asked
        || block.kind == BlockKind::Activity
        || asked::mentions_picture(&input.worksheet.request))
    .then(|| pictures_step(state, asked))
    .flatten();
    let mut plan: Vec<Step> = match block.kind {
        BlockKind::Activity => vec![
            Step::new(JobStep::Tasks.as_str(), L_TASKS_AGAIN),
            Step::new(JobStep::Scaffolds.as_str(), L_SCAFFOLDS),
        ],
        BlockKind::Warmup => vec![
            Step::new(JobStep::Warmup.as_str(), L_WARMUP_AGAIN),
            Step::new(JobStep::Scaffolds.as_str(), L_SCAFFOLDS),
        ],
        BlockKind::ExitTicket => vec![Step::new(JobStep::ExitTicket.as_str(), L_EXIT_AGAIN)],
    };
    plan.extend(pictures);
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

async fn regenerate(run: &Run, jobs: &HashMap<JobStep, i64>, old: Block) -> AppResult<()> {
    let ws = &run.input.worksheet;
    let material = &ws.material;
    let content = &run.input.content;
    // The settings of the generation this block belongs to; before any, what is ticked now.
    let chosen = content
        .chosen
        .clone()
        .unwrap_or_else(|| resolve(&ws.settings, material, !run.objectives.is_empty()));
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
    let (block, asked_slots, interaction_id) = match old.kind {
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
            // One picture for all the task blocks: none is asked of this one when another
            // has it.
            let mut wanted = chosen.clone();
            if others
                .iter()
                .any(|b| b.enabled && !b.image_slots.is_empty())
            {
                wanted
                    .settings
                    .pictures
                    .retain(|a| a.place != PicturePlace::Tasks);
            }
            let tasks = step_tasks(
                run,
                jobs[&JobStep::Tasks],
                TasksRequest {
                    chosen: &wanted,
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
                false,
            )
            .await?
            .map(|(sets, _)| sets)
            .unwrap_or_default();
            assemble::attach_scaffolds(&mut block, sets.first(), &levels, &ticked);
            assemble::lift_frames(&mut block, &run.passage);
            (block, !run.slot_rules.is_empty(), interaction_id)
        }
        BlockKind::Warmup => {
            let summary_blocks: Vec<RawBlock> = Vec::new();
            let warmup = step_warmup(
                run,
                jobs[&JobStep::Warmup],
                chosen.settings.minutes,
                &summary_blocks,
                &chosen.settings.pictures,
            )
            .await?;
            let Ok(((w, slots), interaction_id)) = warmup else {
                skip(run, jobs.get(&JobStep::Scaffolds), SKIPPED).await?;
                return Ok(());
            };
            let mut block = assemble::warmup_block(&w, material, &levels);
            block.image_slots = slots;
            let sets = step_scaffolds(
                run,
                jobs[&JobStep::Scaffolds],
                &chosen,
                &[target_of_warmup(&w)],
                &[],
                false,
            )
            .await?
            .map(|(sets, _)| sets)
            .unwrap_or_default();
            assemble::attach_scaffolds(&mut block, sets.first(), &levels, &ticked);
            let asked_slots = asks_block(run, &chosen.settings.pictures, PicturePlace::Warmup);
            (block, asked_slots, interaction_id)
        }
        BlockKind::ExitTicket => {
            let exit = step_exit(
                run,
                jobs[&JobStep::ExitTicket],
                chosen.settings.minutes,
                &[],
                &other_prompts,
                &chosen.settings.pictures,
            )
            .await?;
            let Ok(((items, slots), interaction_id)) = exit else {
                return Ok(());
            };
            let mut block = assemble::exit_block(&items, &levels, &objective_ids);
            block.image_slots = slots;
            assemble::attach_scaffolds(&mut block, None, &levels, &ticked);
            assemble::lift_frames(&mut block, &run.passage);
            let notices: Vec<String> = run.uncovered_notice(&items).into_iter().collect();
            let asked_slots = asks_block(run, &chosen.settings.pictures, PicturePlace::ExitTicket);
            replace_block(run, &old, block, asked_slots, interaction_id, notices).await?;
            return Ok(());
        }
    };
    replace_block(run, &old, block, asked_slots, interaction_id, Vec::new()).await
}

/// Whether the warm-up or exit ticket step of this run asked for a picture slot.
fn asks_block(run: &Run, asks: &[PictureAsk], place: PicturePlace) -> bool {
    asked::block_rules(&run.slot_rules, asks, place, &run.request).is_some()
}
