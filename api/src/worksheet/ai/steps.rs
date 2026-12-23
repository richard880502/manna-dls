//! One model step (call, check, repair once) and the four steps of a generation.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::ai::pipeline::{AiContextItem, Links};
use crate::error::AppResult;
use crate::generation::{self, Attempted};
use crate::text::{clip_chars, labels_or, lines_or, nos_label};
use crate::unit_core;
use crate::worksheet::assemble::{self, EXIT_ID, WARMUP_ID};
use crate::worksheet::checks::{
    asks_comparison, evaluate_exit, evaluate_scaffolds, evaluate_tasks, evaluate_warmup,
    question_compares, target_words, CleanWarmup, Eval, ExitCtx, ScaffoldsCtx, TargetItems,
    TasksCtx, WarmupCtx,
};
use crate::worksheet::images::{self, asked, ImageSlot, WithSlots};
use crate::worksheet::schemas::{
    self, RawBlock, RawExit, RawExitItem, RawScaffoldSet, RawScaffolds, RawTasks, RawWarmup,
    TARGET_WARMUP,
};
use crate::worksheet::{
    exit_count, info_function_label, vocab_count, Chosen, PictureAsk, PicturePlace, Practice,
    INSTRUCTIONAL_KINDS, PROCEDURAL_KINDS, VERBAL_KINDS,
};

use super::{
    candidates_json, candidates_text, mark_running, scaffolds_max_tokens, tasks_max_tokens,
    JobStep, Run, EXIT_MAX_TOKENS, WARMUP_MAX_TOKENS,
};

pub(super) struct StepInfo {
    pub(super) key: &'static str,
    pub(super) scaffold: &'static str,
    pub(super) schema_name: &'static str,
    pub(super) phase: &'static str,
    pub(super) repair_phase: &'static str,
    /// The step of the run's progress this call belongs to (docs/API.md「產生進度」).
    pub(super) progress: &'static str,
    /// Whether the repair call is shown as 「重試中」 on that step (not for calls that run side
    /// by side in one step).
    pub(super) retry_note: bool,
}

pub(super) const TASKS: StepInfo = StepInfo {
    key: "worksheet_tasks",
    scaffold: "SC-WS-TASKS",
    schema_name: schemas::TASKS_SCHEMA_NAME,
    phase: "正在依段落設計問題與任務",
    repair_phase: "有幾題沒有通過檢查，正在修正",
    progress: JobStep::Tasks.as_str(),
    retry_note: true,
};
pub(super) const WARMUP: StepInfo = StepInfo {
    key: "worksheet_warmup",
    scaffold: "SC-WS-WARMUP",
    schema_name: schemas::WARMUP_SCHEMA_NAME,
    phase: "正在設計暖身活動與關鍵字彙",
    repair_phase: "正在修正暖身活動",
    progress: JobStep::Warmup.as_str(),
    retry_note: true,
};
pub(super) const SCAFFOLDS: StepInfo = StepInfo {
    key: "worksheet_scaffolds",
    scaffold: "SC-WS-SCAFFOLDS",
    schema_name: schemas::SCAFFOLDS_SCHEMA_NAME,
    phase: "正在為每個區塊安排鷹架",
    repair_phase: "正在修正鷹架",
    progress: JobStep::Scaffolds.as_str(),
    retry_note: true,
};
pub(super) const EXIT: StepInfo = StepInfo {
    key: "worksheet_exit_ticket",
    scaffold: "SC-WS-EXIT",
    schema_name: schemas::EXIT_SCHEMA_NAME,
    phase: "正在設計 Exit ticket",
    repair_phase: "正在修正 Exit ticket",
    progress: JobStep::ExitTicket.as_str(),
    retry_note: true,
};

pub(super) const MSG_BLOCKED: &str = "Manna 交出的內容沒有通過檢查";

// ---------------------------------------------------------------- one step: call, check, repair once

pub(super) struct StepCall {
    pub(super) vars: HashMap<&'static str, String>,
    pub(super) schema: Value,
    pub(super) fake_context: Value,
    /// Always set: the gateway hangs on a runaway output without one.
    pub(super) max_tokens: u32,
    /// The teacher's own material this call carries (a template section written from it): listed
    /// in the snapshot as `material_id`, so the research copy is cleared when she deletes it.
    pub(super) supplied_material_id: Option<i64>,
}

pub(super) enum StepResult<T> {
    Shown {
        interaction_id: i64,
        output: T,
    },
    Failed {
        /// `blocked` | `timeout` | `error` | `disabled`
        outcome: &'static str,
        interaction_id: Option<i64>,
        /// Said to the teacher, e.g. 「AI 目前沒有回應」.
        reason: String,
    },
}

/// A step without output: `outcome` with what the teacher is told, the quota or the rate limit
/// when that was the reason (a whole sentence, which [`close`] does not extend).
pub(super) fn failed<T>(
    outcome: &'static str,
    interaction_id: Option<i64>,
    kind: crate::ai::ErrorKind,
) -> StepResult<T> {
    let reason = match outcome {
        "error" if kind != crate::ai::ErrorKind::Other => kind.message(""),
        "timeout" => "AI 目前沒有回應",
        "error" => "AI 暫時無法使用",
        "disabled" => "這個環境沒有開啟 AI 協助",
        _ => MSG_BLOCKED,
    };
    StepResult::Failed {
        outcome,
        interaction_id,
        reason: reason.to_string(),
    }
}

/// One step through the shared checked call ([`generation::call_in`]): the first call, one
/// repair with what failed, the first call's usable output when the repair has none.
pub(super) async fn run_step<R, T>(
    run: &Run,
    info: &StepInfo,
    job_id: i64,
    call: StepCall,
    eval: impl Fn(&R) -> Eval<T>,
) -> AppResult<StepResult<T>>
where
    R: DeserializeOwned,
{
    let db = run.db();
    mark_running(db, job_id, info.phase).await?;
    run.progress.start(info.progress).await;
    let has = |name| !call.vars.get(name).is_none_or(|v: &String| v.is_empty());
    let mut required = vec![("class_profile", "班級特性")];
    // Shared annotations reach the model even with prompt versions that do not mention them;
    // the block carries its own heading saying they are the teacher's notes.
    if has("teacher_notes_for_ai") {
        required.push(("teacher_notes_for_ai", "參考資料"));
    }
    // A step that asks for picture slots carries their rules (pictures on only).
    if has("image_slot_rules") {
        required.push(("image_slot_rules", "圖片位置"));
    }
    // The teacher's own material for the section, also when the prompt does not name it.
    if has("supplied_material") {
        required.push(("supplied_material", "教師為這一區提供的素材"));
    }
    // The unit's 單元想法 (steps that design blocks), also when the prompt does not name it.
    let core_used = has(unit_core::VAR);
    if core_used {
        required.push((unit_core::VAR, unit_core::LABEL));
    }
    // The material must stay deletable: the logged copy keeps only its length and a hash.
    let mut redact = vec![("passage_numbered", "學習單教材")];
    redact.extend(
        [
            "blocks_detail",
            "tasks_summary",
            "vocab_candidates",
            "teacher_tasks",
            "done_titles",
            "earlier_questions",
            "questions",
            "block_context",
            "word_list",
            "textbook_examples",
        ]
        .map(|key| (key, "由教材衍生的內容")),
    );
    // The 單元想法 stays out of the snapshot too. The research copy of the call holds the whole
    // prompt, 單元想法 included, and deleting the unit does not clear it.
    redact.push((unit_core::VAR, "單元想法"));
    // The teacher's own material stays out of the snapshot too.
    redact.push(("supplied_material", "教師提供的素材"));
    let w = &run.input.worksheet;
    let mut snapshot = serde_json::Map::from_iter([
        ("class_context".to_string(), json!(run.input.class_snapshot)),
        (
            "worksheet".to_string(),
            json!({
                "id": w.id,
                "run_no": run.run_no,
                "paragraph_ids": w.material.paragraphs.iter()
                    .map(|p| p.id.as_str()).collect::<Vec<_>>(),
                "material_source": w.material.source,
                "settings": w.settings,
                "core_used": core_used,
            }),
        ),
    ]);
    // The teacher's own material this call carries, so the research copy is cleared when she
    // deletes it.
    if let Some(id) = call.supplied_material_id {
        snapshot.insert("material_id".to_string(), json!(id));
    }
    let c = generation::Call {
        key: info.key,
        scaffold: info.scaffold,
        schema_name: info.schema_name,
        schema: call.schema,
        vars: call.vars,
        required,
        redact,
        fake_context: call.fake_context,
        max_tokens: call.max_tokens,
        temperature: run.temperature,
        snapshot,
        progress: info
            .retry_note
            .then(|| (run.progress.clone(), info.progress)),
        links: Links {
            worksheet_id: Some(w.id),
            worksheet_job_id: Some(job_id),
            ..Links::default()
        },
        ..Default::default()
    };
    let result = generation::call_in(
        &run.state,
        w.teacher_id,
        (run.input.unit_id, w.lesson_id),
        c,
        crate::objectives::required,
        eval,
        |attempted| async move {
            if attempted == Attempted::Retrying {
                mark_running(db, job_id, info.repair_phase).await?;
            }
            Ok(())
        },
    )
    .await?;
    Ok(match result {
        Ok((output, interaction_id)) => StepResult::Shown {
            interaction_id,
            output,
        },
        Err(f) => failed(f.status, f.interaction_id, f.kind),
    })
}

/// Closes the job of a step and its step of the progress (`key`), and hands back its output
/// (or why there is none).
pub(super) async fn close<T>(
    run: &Run,
    job_id: i64,
    key: &str,
    result: StepResult<T>,
    context: &[AiContextItem],
) -> AppResult<Result<(T, i64), String>> {
    match result {
        StepResult::Shown {
            interaction_id,
            output,
        } => {
            run.progress.done(key).await;
            run.record_outcome(job_id, "shown", None, Some(interaction_id), context)
                .await?;
            Ok(Ok((output, interaction_id)))
        }
        StepResult::Failed {
            outcome,
            interaction_id,
            reason,
        } => {
            let message = if reason.ends_with('。') {
                reason.clone()
            } else {
                format!("{reason}，這一步沒有產生成功；你可以繼續手動完成。")
            };
            run.progress.fail(key, &message).await;
            run.record_outcome(job_id, outcome, Some(&message), interaction_id, context)
                .await?;
            Ok(Err(reason))
        }
    }
}

// ---------------------------------------------------------------- pictures of a whole block

/// Asks the warm-up or exit ticket step for a picture slot, when the teacher asked for one there
/// or mentions a picture (and pictures are on). Otherwise the request stays as it was.
fn ask_for_slots(
    run: &Run,
    asks: &[PictureAsk],
    place: PicturePlace,
    vars: &mut HashMap<&'static str, String>,
    schema: &mut Value,
) -> bool {
    let Some(rules) = asked::block_rules(&run.slot_rules, asks, place, &run.request) else {
        return false;
    };
    vars.insert("image_slot_rules", rules);
    images::add_slots_property(schema, None, images::MAX_SLOTS_PER_TASK_BLOCK);
    true
}

/// The step's output with the slot the model wrote (none when the step did not ask), its id
/// starting with `prefix`. Slots are cleaned, never a reason for a repair call.
fn with_slots<R, T>(
    e: Eval<T>,
    raw: &WithSlots<R>,
    asked: bool,
    prefix: &str,
) -> Eval<(T, Vec<ImageSlot>)> {
    let slots = if asked {
        let (slots, _) = images::clean_slots(&raw.image_slots, images::MAX_SLOTS_PER_TASK_BLOCK);
        images::with_ids(slots, prefix)
    } else {
        Vec::new()
    };
    Eval {
        output: e.output.map(|o| (o, slots)),
        results: e.results,
        problems: e.problems,
        repairs: e.repairs,
    }
}

// ---------------------------------------------------------------- the four steps

pub(super) struct TasksRequest<'a> {
    pub(super) chosen: &'a Chosen,
    /// A single-block regeneration: its paragraph numbers, its item budget, and the prompts of
    /// the other blocks (not to be repeated).
    pub(super) only: Option<(&'a [i64], usize, Vec<String>)>,
    /// A single-block regeneration: the block's Q4 stage, which it keeps.
    pub(super) practice: Option<Practice>,
}

pub(super) async fn step_tasks(
    run: &Run,
    job_id: i64,
    request: TasksRequest<'_>,
) -> AppResult<Result<(Vec<RawBlock>, i64), String>> {
    let material = &run.input.worksheet.material;
    let s = &request.chosen.settings;
    let budget = match &request.only {
        Some((_, budget, _)) => *budget,
        None => request.chosen.item_budget,
    };
    // 題數 the teacher gave (issue #288) holds for the whole sheet, not for one block redone.
    let exact = request.only.is_none() && s.question_count.is_some();
    let seeds: Vec<(Vec<i64>, String, Option<crate::lesson_text::InfoFunction>)> = run
        .input
        .worksheet
        .brief
        .tasks
        .iter()
        .filter(|t| !t.text.trim().is_empty())
        .map(|t| {
            let nos: Vec<i64> = t
                .paragraph_ids
                .iter()
                .filter_map(|id| material.no_of(id))
                .map(|n| n as i64)
                .collect();
            (nos, t.text.trim().to_string(), t.function)
        })
        .filter(|(nos, _, _)| match &request.only {
            Some((only, _, _)) => nos.is_empty() || nos.iter().any(|n| only.contains(n)),
            None => true,
        })
        .collect();
    let only_note = match &request.only {
        None => String::new(),
        Some((nos, budget, others)) => format!(
            "\n\n【只需要一個區塊】這次只重新設計涵蓋 {} 的那一個區塊：blocks 只輸出 1 筆，paragraph_nos 為 {:?}，核心題約 {budget} 題。{}請換一種問法，不要與下列其他區塊的題目重複：\n{}",
            nos_label(nos),
            nos,
            request
                .practice
                .map(|p| format!("這個區塊的 practice 是「{}」，作答指示照這個階段寫。", p.label()))
                .unwrap_or_default(),
            lines_or(
                others.iter().map(|p| format!("- {}", clip_chars(p, 200))).collect(),
                "（沒有其他區塊）"
            )
        ),
    };
    let mut vars = run.common_vars();
    vars.extend([
        (
            "minutes",
            match s.minutes {
                Some(m) => format!("{m} 分鐘"),
                None => "未指定（依教材份量判斷）".to_string(),
            },
        ),
        ("item_budget", budget.to_string()),
        (
            "selected_student_tasks",
            labels_or(
                &run.input.worksheet.settings.student_tasks,
                "（沒有勾選，請依教材判斷）",
            ),
        ),
        (
            "selected_answer_formats",
            labels_or(
                &run.input.worksheet.settings.answer_formats,
                "（沒有勾選，請依教材判斷）",
            ),
        ),
        (
            "teacher_tasks",
            lines_or(
                seeds
                    .iter()
                    .map(|(nos, text, function)| {
                        format!(
                            "- {}{}{}",
                            nos_label(nos),
                            function
                                .map(|f| format!("（{}）", info_function_label(f)))
                                .unwrap_or_default(),
                            text
                        )
                    })
                    .collect(),
                "（沒有）",
            ),
        ),
        (
            "only_block",
            if exact {
                format!(
                    "{only_note}\n\n【教師指定題數】core 題合計正好 {budget} 題，不是大約，不可多也不可少（support 與 challenge 不算在內）。段落比 {budget} 段多時，把內容相關的相鄰段落合併成一個區塊，讓區塊數不超過 {budget} 個。"
                )
            } else {
                only_note
            },
        ),
    ]);
    let only_nos: Option<Vec<i64>> = request.only.as_ref().map(|(nos, _, _)| nos.to_vec());
    let mut schema = schemas::tasks_schema();
    if !run.slot_rules.is_empty() {
        vars.insert(
            "image_slot_rules",
            asked::tasks_rules(&run.slot_rules, &s.pictures, &run.request),
        );
        if let Some(block) = schema["properties"]["blocks"].get_mut("items") {
            crate::worksheet::images::add_slots_property(
                block,
                Some("items"),
                crate::worksheet::images::MAX_SLOTS_PER_TASK_BLOCK,
            );
        }
    }
    let fake_context = json!({
        "task": TASKS.key,
        "image_slots": if run.slot_rules.is_empty() { 0 } else { crate::worksheet::images::MAX_SLOTS_PER_TASK_BLOCK },
        "paragraphs": run.paragraphs.iter().enumerate()
            .map(|(i, text)| json!({ "no": i + 1, "text": text })).collect::<Vec<_>>(),
        "item_budget": budget,
        "exact_count": exact,
        "selected_student_tasks": run.input.worksheet.settings.student_tasks,
        "selected_answer_formats": run.input.worksheet.settings.answer_formats,
        "objective_ids": run.objective_codes(),
        "only": only_nos,
        "run_no": run.run_no,
    });
    let context = run.context(&[
        (
            "學生任務",
            labels_or(&run.input.worksheet.settings.student_tasks, ""),
        ),
        (
            "作答方式",
            labels_or(&run.input.worksheet.settings.answer_formats, ""),
        ),
        (
            "預計完成時間",
            s.minutes.map(|m| format!("{m} 分鐘")).unwrap_or_default(),
        ),
        (
            "課例裡已寫的任務",
            if seeds.is_empty() {
                String::new()
            } else {
                format!("{} 項", seeds.len())
            },
        ),
    ]);
    let codes = run.objective_codes();
    let objectives = run.objective_texts();
    // Option counts the teacher's confirmed habits allow (none while the PI switch is off).
    let habits =
        crate::memory::option_habits(&run.state.db, run.input.worksheet.teacher_id).await?;
    let result = run_step(
        run,
        &TASKS,
        job_id,
        StepCall {
            vars,
            schema,
            fake_context,
            max_tokens: tasks_max_tokens(only_nos.as_ref().map_or(run.paragraphs.len(), Vec::len)),
            supplied_material_id: None,
        },
        |raw: &RawTasks| {
            evaluate_tasks(
                raw,
                &TasksCtx {
                    paragraphs: &run.paragraphs,
                    objective_ids: &codes,
                    item_budget: budget,
                    exact_count: exact,
                    only: only_nos.as_deref(),
                    habits,
                    objectives: &objectives,
                },
            )
        },
    )
    .await?;
    close(run, job_id, TASKS.progress, result, &context).await
}

pub(super) fn tasks_summary(blocks: &[RawBlock]) -> String {
    lines_or(
        blocks
            .iter()
            .map(|b| {
                format!(
                    "{} {}（{}）：{}",
                    b.block_id,
                    nos_label(&b.paragraph_nos),
                    b.info_function,
                    b.items
                        .iter()
                        .map(|i| clip_chars(&i.prompt_en, 160))
                        .collect::<Vec<_>>()
                        .join("；")
                )
            })
            .collect(),
        "（主要任務還沒有產生）",
    )
}

pub(super) async fn step_warmup(
    run: &Run,
    job_id: i64,
    minutes: Option<i32>,
    tasks: &[RawBlock],
    asks: &[PictureAsk],
) -> AppResult<Result<((CleanWarmup, Vec<ImageSlot>), i64), String>> {
    let brief = &run.input.worksheet.brief;
    let count = vocab_count(minutes);
    let mut vars = run.common_vars();
    vars.extend([
        (
            "vocab_count",
            format!("{}–{count}", count.saturating_sub(2).max(2)),
        ),
        (
            "teacher_warmup",
            lines_or(
                brief
                    .warmup
                    .iter()
                    .filter(|w| !w.trim().is_empty())
                    .map(|w| format!("- {}", w.trim()))
                    .collect(),
                "（沒有）",
            ),
        ),
        (
            "teacher_vocabulary",
            labels_or(
                &brief
                    .vocabulary
                    .iter()
                    .filter(|w| !w.trim().is_empty())
                    .map(|w| w.trim().to_string())
                    .collect::<Vec<_>>(),
                "（沒有）",
            ),
        ),
        ("tasks_summary", tasks_summary(tasks)),
        ("vocab_candidates", candidates_text(&run.candidates)),
    ]);
    let mut schema = schemas::warmup_schema();
    let slots = ask_for_slots(run, asks, PicturePlace::Warmup, &mut vars, &mut schema);
    let mut fake_context = json!({
        "task": WARMUP.key,
        "title": run.input.worksheet.material.title,
        "vocab_count": count,
        "candidates": candidates_json(&run.candidates),
    });
    if slots {
        fake_context["image_slots"] = json!(images::MAX_SLOTS_PER_TASK_BLOCK);
    }
    let context = run.context(&[(
        "候選關鍵字（由詞彙表比對）",
        if run.candidates.is_empty() {
            String::new()
        } else {
            format!("{} 個", run.candidates.len())
        },
    )]);
    let result = run_step(
        run,
        &WARMUP,
        job_id,
        StepCall {
            vars,
            schema,
            fake_context,
            max_tokens: WARMUP_MAX_TOKENS,
            supplied_material_id: None,
        },
        |raw: &WithSlots<RawWarmup>| {
            let e = evaluate_warmup(
                &raw.inner,
                &WarmupCtx {
                    title: &run.input.worksheet.material.title,
                    paragraphs: &run.paragraphs,
                    candidates: &run.candidates,
                    vocab_count: count,
                },
            );
            with_slots(e, raw, slots, &format!("{WARMUP_ID}-r{}", run.run_no))
        },
    )
    .await?;
    close(run, job_id, WARMUP.progress, result, &context).await
}

/// One block as the scaffolds step sees it.
pub(super) struct ScaffoldTarget {
    pub(super) target: String,
    pub(super) detail: String,
    pub(super) answers: Vec<String>,
    /// (answer format, reference answer) of each question, numbered 1, 2 … in `detail`.
    pub(super) items: Vec<(String, String)>,
    /// The prompt of each question, in the same order as `items` (empty when unknown).
    pub(super) prompts: Vec<String>,
    /// Whether the questions ask for a comparison: a 比較資訊 block, or a prompt or reference
    /// answer that compares (#584).
    pub(super) compares: bool,
    /// The content words of what this target's steps serve (#584).
    pub(super) words: Vec<String>,
}

/// One task block of the model's output as the scaffolds prompt shows it.
pub(crate) fn raw_block_detail(b: &RawBlock) -> String {
    format!(
        "[{}] {}（{}；{}；學生任務：{}）\n{}",
        b.block_id,
        b.title_en,
        b.info_function,
        nos_label(&b.paragraph_nos),
        labels_or(&b.student_tasks, "未標示"),
        b.items
            .iter()
            .enumerate()
            .map(|(i, it)| format!(
                "  {}. ({}) {}\n     參考答案：{}",
                i + 1,
                it.answer_format,
                clip_chars(&it.prompt_en, 300),
                clip_chars(&it.answer_en, 300)
            ))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

pub(super) fn target_of_raw(b: &RawBlock) -> ScaffoldTarget {
    ScaffoldTarget {
        target: b.block_id.clone(),
        detail: raw_block_detail(b),
        answers: b.items.iter().map(|i| i.answer_en.clone()).collect(),
        items: b
            .items
            .iter()
            .map(|i| (i.answer_format.clone(), i.answer_en.clone()))
            .collect(),
        prompts: b.items.iter().map(|i| i.prompt_en.clone()).collect(),
        compares: b.info_function == "compare"
            || b.items
                .iter()
                .any(|i| question_compares(&i.prompt_en, &i.answer_en)),
        words: target_words(
            &b.items
                .iter()
                .flat_map(|i| {
                    [
                        i.prompt_en.as_str(),
                        i.answer_en.as_str(),
                        i.evidence.as_deref().unwrap_or(""),
                    ]
                })
                .collect::<Vec<_>>(),
        ),
    }
}

pub(super) fn target_of_warmup(w: &CleanWarmup) -> ScaffoldTarget {
    let prompts: Vec<String> = w
        .activities
        .iter()
        .flat_map(|a| a.prompts.iter())
        .map(|(text, _)| text.clone())
        .collect();
    ScaffoldTarget {
        compares: prompts.iter().any(|p| asks_comparison(p)),
        words: target_words(
            &prompts
                .iter()
                .map(String::as_str)
                .chain(w.words.iter().map(|w| w.word.as_str()))
                .collect::<Vec<_>>(),
        ),
        prompts,
        target: TARGET_WARMUP.to_string(),
        detail: format!(
            "[{TARGET_WARMUP}] Warm-up\n{}\n  Key words: {}",
            w.activities
                .iter()
                .flat_map(|a| a.prompts.iter())
                .map(|(text, _)| format!("  - {}", clip_chars(text, 300)))
                .collect::<Vec<_>>()
                .join("\n"),
            w.words
                .iter()
                .map(|w| w.word.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        answers: Vec::new(),
        items: Vec::new(),
    }
}

/// The share frame each question of the scaffolds step is to follow (issue #543), appended to
/// the prompt's block list: questions are counted over the targets in order, the warm-up left
/// out, the same way `frames::rotate_share_frames` counts them on the saved worksheet. Empty
/// when no line was made.
pub(super) fn share_frame_plan(targets: &[ScaffoldTarget]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut slot = 0usize;
    for target in targets {
        if target.target == TARGET_WARMUP || target.items.is_empty() {
            continue;
        }
        let mut parts: Vec<String> = Vec::new();
        for no in 1..=target.items.len() {
            parts.push(format!("第 {no} 題：句型 {}", slot % 5 + 1));
            slot += 1;
        }
        lines.push(format!("[{}] {}", target.target, parts.join("、")));
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut out = String::from("口頭分享句型的輪流順序（每一題用哪一個句型，照這個用）：");
    for line in lines {
        out.push('\n');
        out.push_str(&line);
    }
    out
}

/// `whole_sheet`: the targets are the whole worksheet in order (not one block made again), so
/// the prompt also gets the order in which the share frames take turns ([`share_frame_plan`]).
pub(super) async fn step_scaffolds(
    run: &Run,
    job_id: i64,
    chosen: &Chosen,
    targets: &[ScaffoldTarget],
    all_answers: &[String],
    whole_sheet: bool,
) -> AppResult<Result<(Vec<RawScaffoldSet>, i64), String>> {
    let ticked = assemble::selected_kinds(&chosen.settings);
    let mut vars = run.common_vars();
    vars.extend([
        ("verbal_kinds", VERBAL_KINDS.join("、")),
        ("instructional_kinds", INSTRUCTIONAL_KINDS.join("、")),
        ("procedural_kinds", PROCEDURAL_KINDS.join("、")),
        (
            "selected_supports",
            if ticked.is_empty() {
                "（沒有勾選，由你依任務判斷）".to_string()
            } else {
                ticked.join("、")
            },
        ),
        ("blocks_detail", {
            let mut detail = targets
                .iter()
                .map(|t| t.detail.clone())
                .collect::<Vec<_>>()
                .join("\n\n");
            let plan = if whole_sheet {
                share_frame_plan(targets)
            } else {
                String::new()
            };
            if !plan.is_empty() {
                detail.push_str("\n\n");
                detail.push_str(&plan);
            }
            detail
        }),
    ]);
    let names: Vec<String> = targets.iter().map(|t| t.target.clone()).collect();
    let target_items: Vec<TargetItems> = targets
        .iter()
        .map(|t| TargetItems {
            target: t.target.clone(),
            items: t.items.clone(),
            prompts: t.prompts.clone(),
            compares: t.compares,
            words: t.words.clone(),
        })
        .collect();
    let fake_context = json!({
        "task": SCAFFOLDS.key,
        "targets": targets.iter()
            .map(|t| json!({
                "target": t.target,
                "answers": t.answers,
                "formats": t.items.iter().map(|(f, _)| f.clone()).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        "selected_kinds": ticked,
    });
    let context = run.context(&[
        ("產生設定", ticked.join("、")),
        ("要安排鷹架的區塊", format!("{} 個", targets.len())),
    ]);
    let result = run_step(
        run,
        &SCAFFOLDS,
        job_id,
        StepCall {
            vars,
            schema: schemas::scaffolds_schema(),
            fake_context,
            max_tokens: scaffolds_max_tokens(
                targets.len(),
                targets.iter().map(|t| t.items.len()).sum(),
            ),
            supplied_material_id: None,
        },
        |raw: &RawScaffolds| {
            evaluate_scaffolds(
                raw,
                &ScaffoldsCtx {
                    targets: &names,
                    answers: all_answers,
                    items: &target_items,
                    frames_required: assemble::frames_wanted(&ticked),
                },
            )
        },
    )
    .await?;
    close(run, job_id, SCAFFOLDS.progress, result, &context).await
}

pub(super) async fn step_exit(
    run: &Run,
    job_id: i64,
    minutes: Option<i32>,
    tasks: &[RawBlock],
    task_prompts: &[String],
    asks: &[PictureAsk],
) -> AppResult<Result<((Vec<RawExitItem>, Vec<ImageSlot>), i64), String>> {
    let count = exit_count(minutes);
    let mut vars = run.common_vars();
    vars.extend([
        ("exit_count", count.to_string()),
        (
            "exit_minutes",
            if count <= 2 { "3" } else { "5" }.to_string(),
        ),
        (
            "teacher_exit",
            lines_or(
                run.input
                    .worksheet
                    .brief
                    .exit_ticket
                    .iter()
                    .filter(|e| !e.text.trim().is_empty())
                    .map(|e| format!("- {}", e.text.trim()))
                    .collect(),
                "（沒有）",
            ),
        ),
        ("tasks_summary", tasks_summary(tasks)),
    ]);
    let codes = run.objective_codes();
    let objectives = run.objective_texts();
    let passage = run.passage.clone();
    let mut schema = schemas::exit_schema();
    let slots = ask_for_slots(run, asks, PicturePlace::ExitTicket, &mut vars, &mut schema);
    let mut fake_context = json!({
        "task": EXIT.key,
        "exit_count": count,
        "objective_ids": codes,
    });
    if slots {
        fake_context["image_slots"] = json!(images::MAX_SLOTS_PER_TASK_BLOCK);
    }
    let context = run.context(&[]);
    let result = run_step(
        run,
        &EXIT,
        job_id,
        StepCall {
            vars,
            schema,
            fake_context,
            max_tokens: EXIT_MAX_TOKENS,
            supplied_material_id: None,
        },
        |raw: &WithSlots<RawExit>| {
            let e = evaluate_exit(
                &raw.inner,
                &ExitCtx {
                    objective_ids: &codes,
                    task_prompts,
                    passage: &passage,
                    objectives: &objectives,
                },
            );
            with_slots(e, raw, slots, &format!("{EXIT_ID}-r{}", run.run_no))
        },
    )
    .await?;
    close(run, job_id, EXIT.progress, result, &context).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_block_detail_numbers_the_items() {
        let mut b: RawBlock = serde_json::from_value(json!({
            "block_id": "T1", "paragraph_nos": [1, 2], "title_en": "Main idea",
            "info_function": "find", "practice": null, "student_tasks": [],
            "objective_refs": [], "instructions_en": "Read.", "design_reason_zh": "",
            "items": [{ "item_id": "1", "answer_format": "short", "tier": "core",
                "prompt_en": "Why?", "options": [], "answer_en": "Because.",
                "evidence": null, "bloom": null }],
        }))
        .unwrap();
        assert_eq!(
            raw_block_detail(&b),
            "[T1] Main idea（find；[P1][P2]；學生任務：未標示）\n  1. (short) Why?\n     參考答案：Because."
        );
        b.student_tasks = vec!["閱讀".into(), "寫作".into()];
        b.items.clear();
        assert_eq!(
            raw_block_detail(&b),
            "[T1] Main idea（find；[P1][P2]；學生任務：閱讀、寫作）\n"
        );
    }
}
