//! 閱讀理解題 (`output = "comprehension"`) and 差異化學習單 (`output = "tiered"`, formerly 分層練習):
//! questions written per Bloom level and checked by a separate judge. Contract: docs/API.md
//! 「Phase 2.7」 and 「差異化學習單」.
//!
//! A run has two jobs. `bloom`: one model call per selected level (`worksheet_bloom_level`; for a
//! 差異化學習單 `worksheet_tiered_level`, which writes every question once with its three
//! versions), one after another in Bloom order, each with its own checks and one repair call; a
//! level starts with the questions the lower levels have already written, so it does not repeat
//! them.
//! `bloom_check`: one judge call (`worksheet_bloom_check`) classifies every question on its own;
//! the questions it rates too far from their target are written again once (one call per
//! affected level, the judge's reasons as the problems) and judged again; a question that still
//! misses keeps the judged level as its label, and a notice says so. The judge sees each
//! question once: a 差異化學習單 has the same questions, so the same Bloom distribution, in all
//! three versions (T2). The worksheet is then assembled in code: one block per level, in Bloom
//! order, with fixed titles and the written steps (R5).
//!
//! Regenerating one of those blocks re-runs its level call and judges that block only.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex};

use futures_util::stream::{self, StreamExt, TryStreamExt};
use serde_json::json;

use super::{
    close, drive, empty_message, mark_outcome, open_progress, replace_block, run_step, skip, Close,
    JobStep, Run, RunInput, Start, StepCall, StepInfo, StepResult, SKIPPED,
};
use crate::error::AppResult;
use crate::progress::{Step, Tracker};
use crate::teaching_context::track_label;
use crate::text::{clip_chars, lines_or, or_none, NONE};
use crate::unit_core;
use crate::worksheet::assemble::{auto_steps, option_label};
use crate::worksheet::bloom::{self as bl, RawBloomCheck, RawBloomLevel, CHECK_SCHEMA_NAME};
use crate::worksheet::checks::{
    evaluate_bloom_check, evaluate_bloom_level, evaluate_tiered_level, formats_named,
    steps_for_questions, steps_to_review, BloomCtx, CleanBloomItem, CleanBloomLevel, CleanLinking,
    Judged,
};
use crate::worksheet::tiered::{self, RawTieredLevel};
use crate::worksheet::AnswerFormat;
use crate::worksheet::{
    BaseBlock, BasedOn, Block, BlockKind, Chosen, Item, Level, Material, Origin, Scaffold,
    ScaffoldType, Settings, KIND_EXAMPLE, KIND_STEPS, KIND_WORD_LIST,
};
use crate::worksheet::{Bloom, Output};
use crate::AppState;

pub const KEY_CHECK: &str = "worksheet_bloom_check";
const SCAFFOLD_CHECK: &str = "SC-WS-BLOOM-CHECK";

/// The step of a level in the run's progress.
pub(super) fn level_key(b: Bloom) -> &'static str {
    LEVEL_KEYS[b.rank()]
}

const LEVEL_KEYS: [&str; 6] = [
    "bloom:remember",
    "bloom:understand",
    "bloom:apply",
    "bloom:analyze",
    "bloom:evaluate",
    "bloom:create",
];

pub const L_CHECK: &str = "判斷 Bloom 層次";
const NOTE_REDO: &str = "重出層次不符的題目";
const NOTE_RECHECK: &str = "再判斷一次";

/// What the teacher reads for a level's step (`again`: one block regenerated).
fn level_label(output: Output, b: Bloom, again: bool) -> String {
    let verb = if again { "重出" } else { "出" };
    format!("{verb}『{}』題{}", b.label(), output.label_tail())
}

/// The level call of an output (`redo`: rewriting questions the judge rated as another level).
/// Built once: the phase names the level being written.
fn step_for(output: Output, b: Bloom, redo: bool) -> &'static StepInfo {
    static STEPS: LazyLock<Vec<StepInfo>> = LazyLock::new(|| {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let mut steps = Vec::new();
        for (output, tail) in [
            (Output::Comprehension, ""),
            (Output::Tiered, "與三個版本的支持"),
        ] {
            for redo in [false, true] {
                for b in Bloom::ALL {
                    let l = b.label();
                    let (progress, phase, repair_phase) = if redo {
                        (
                            JobStep::BloomCheck.as_str(),
                            format!("正在重出層次不符的『{l}』題目"),
                            format!("正在修正重出的『{l}』題目"),
                        )
                    } else {
                        (
                            LEVEL_KEYS[b.rank()],
                            format!("正在出『{l}』層次的題目{tail}"),
                            format!("『{l}』層次有題目沒有通過檢查，正在修正"),
                        )
                    };
                    steps.push(StepInfo {
                        key: output.level_key(),
                        scaffold: output.level_scaffold(),
                        schema_name: output.level_schema_name(),
                        phase: leak(phase),
                        repair_phase: leak(repair_phase),
                        progress,
                        retry_note: true,
                    });
                }
            }
        }
        steps
    });
    let kind = usize::from(output == Output::Tiered) * 2 + usize::from(redo);
    &STEPS[kind * 6 + b.rank()]
}

/// The answer formats a level may use: a 差異化學習單 only uses the open ones.
fn formats_for(output: Output, b: Bloom, selected: &[String]) -> Vec<&'static str> {
    match output {
        Output::Tiered => tiered::level_formats(b, selected),
        _ => bl::level_formats(b, selected),
    }
}

const CHECK: StepInfo = StepInfo {
    key: KEY_CHECK,
    scaffold: SCAFFOLD_CHECK,
    schema_name: CHECK_SCHEMA_NAME,
    phase: "正在檢查題目的 Bloom 層次",
    repair_phase: "正在重新檢查題目的 Bloom 層次",
    progress: JobStep::BloomCheck.as_str(),
    retry_note: true,
};

// ---------------------------------------------------------------- drafts

/// One question while it is made: the level it was written for and the level it is labelled.
#[derive(Debug, Clone)]
struct Draft {
    target: Bloom,
    label: Bloom,
    item: CleanBloomItem,
}

/// One level's block while it is made.
#[derive(Debug, Clone)]
struct LevelDraft {
    bloom: Bloom,
    /// Prompt version 1's one sentence ("" with the written steps of version 2).
    instructions: String,
    /// The written steps (R5); empty: the program writes them.
    steps: Vec<String>,
    /// The steps that use a detail none of the questions has (#584): each is one of `steps`.
    steps_review: Vec<String>,
    example: String,
    linking: Option<CleanLinking>,
    items: Vec<Draft>,
    /// Why the level has no questions.
    failure: Option<String>,
}

impl LevelDraft {
    fn failed(bloom: Bloom, reason: String) -> Self {
        Self {
            bloom,
            instructions: String::new(),
            steps: Vec::new(),
            steps_review: Vec::new(),
            example: String::new(),
            linking: None,
            items: Vec::new(),
            failure: Some(reason),
        }
    }

    fn from_output(bloom: Bloom, out: CleanBloomLevel) -> Self {
        Self {
            bloom,
            instructions: out.instructions,
            steps: out.steps,
            steps_review: out.steps_review,
            example: out.example,
            linking: out.linking,
            items: out
                .items
                .into_iter()
                .map(|item| Draft {
                    target: bloom,
                    label: bloom,
                    item,
                })
                .collect(),
            failure: None,
        }
    }

    fn prompts(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(|d| d.item.item.prompt.as_str())
    }
}

// ---------------------------------------------------------------- the two calls

struct LevelRequest<'a> {
    /// What the block is for (the generation's settings: a regenerated block keeps them).
    output: Output,
    info: &'a StepInfo,
    bloom: Bloom,
    count: usize,
    formats: &'a [&'static str],
    /// Questions already written (not to be repeated).
    earlier: &'a [String],
    /// Rewriting questions the judge rated as another level: what to tell the model.
    redo: Option<String>,
}

/// The teacher's request as a level reads it. A 差異化學習單 that continues another version
/// (#538) adds the block of the same level from that version: its title, instruction and
/// questions, to be asked the same way (a closed format as an open question about the same
/// thing).
fn level_request(request: &str, base: Option<&BasedOn>, b: Bloom) -> String {
    let request = crate::cefr::for_prompt(request);
    let Some((base, block)) = base.and_then(|base| Some((base, base.block(b)?))) else {
        return or_none(&request);
    };
    if block.questions.is_empty() {
        return or_none(&request);
    }
    let mut lines = vec![format!(
        "這一個層次延續第 {} 版的「{}」那一區：題目照下面的原題寫，問法、順序和題數都照原本的；選擇題、是非題、配對題、填空題改寫成問同一件事的開放題。不要另外出新的題目。",
        base.version_no,
        clip_chars(block.title.trim(), 80)
    )];
    if !block.instructions.trim().is_empty() {
        lines.push(format!(
            "作答指示：{}",
            clip_chars(block.instructions.trim(), 300)
        ));
    }
    for (k, q) in block.questions.iter().enumerate() {
        let format = if q.answer_format.trim().is_empty() {
            String::new()
        } else {
            format!("（{}）", q.answer_format.trim())
        };
        lines.push(format!(
            "{}.{format}{}",
            k + 1,
            clip_chars(q.prompt.trim(), 300)
        ));
    }
    if request.is_empty() {
        lines.join("\n")
    } else {
        format!("{request}\n\n{}", lines.join("\n"))
    }
}

async fn level_call(
    run: &Run,
    job_id: i64,
    r: LevelRequest<'_>,
) -> AppResult<StepResult<CleanBloomLevel>> {
    let output = r.output;
    let material = &run.input.worksheet.material;
    let codes = bl::paragraph_codes(material.paragraphs.len());
    let b = r.bloom;
    let evidence_rule = if b.needs_evidence() {
        "這個層次的每一題都必須填：從教材逐字複製一段連續文字（至少 5 個英文字）作為答案的依據；不可改寫，不可用「...」省略，也不可把不相鄰的兩處接在一起。平台會核對，不是逐字的題目會被退回。"
    } else {
        "這個層次的題目只要課文中有能支持答案的句子，就填最關鍵的一句：從教材逐字複製一段連續文字，不可改寫（教師版會印在題目下方，方便老師帶討論）；完全靠個人經驗或創作、課文裡找不到支持的題目填空字串 \"\"。平台會核對，不是逐字的依據會被拿掉。"
    };
    let earlier = lines_or(
        r.earlier
            .iter()
            .map(|p| format!("- {}", clip_chars(p, 200)))
            .collect(),
        NONE,
    );
    let mut vars: HashMap<&'static str, String> = HashMap::from([
        ("school_track", track_label(&run.input.track).to_string()),
        ("class_profile", run.class_profile_var()),
        (unit_core::VAR, run.core_text()),
        (
            "objectives",
            crate::objectives::summary_lines(&run.input.content.objectives),
        ),
        (
            "teacher_request",
            level_request(&run.request, run.input.worksheet.brief.based_on.as_ref(), b),
        ),
        ("teacher_notes_for_ai", run.ai_notes.clone()),
        ("bloom_id", b.as_str().to_string()),
        ("bloom_label", b.label().to_string()),
        ("bloom_definition", b.definition().to_string()),
        ("bloom_stems", b.stems().to_string()),
        ("answer_formats", r.formats.join("、")),
        ("question_count", r.count.to_string()),
        ("purpose", output.purpose().to_string()),
        ("evidence_rule", evidence_rule.to_string()),
        ("earlier_questions", earlier),
        ("passage_numbered", material.numbered()),
        ("redo_note", r.redo.clone().unwrap_or_default()),
    ]);
    // 內容目標 and 語言目標, and both in `{{teacher_objective}}` for version 1.
    vars.extend(run.teacher.vars());
    let fake_context = json!({
        "task": output.level_key(),
        "bloom": b.as_str(),
        "count": r.count,
        "formats": r.formats,
        "paragraphs": codes.iter().zip(&run.paragraphs)
            .map(|(code, text)| json!({ "code": code, "text": text })).collect::<Vec<_>>(),
        "run_no": run.run_no,
        "redo": r.redo.is_some(),
    });
    let passage = run.passage.clone();
    let objectives = run.objective_texts();
    let ctx = BloomCtx {
        bloom: b,
        formats: r.formats,
        passage: &passage,
        paragraph_codes: &codes,
        count: r.count,
        objectives: &objectives,
    };
    if output == Output::Tiered {
        return run_step(
            run,
            r.info,
            job_id,
            StepCall {
                vars,
                schema: tiered::level_schema(r.formats, &codes, r.count),
                fake_context,
                max_tokens: tiered::level_max_tokens(r.count),
                supplied_material_id: None,
            },
            |raw: &RawTieredLevel| evaluate_tiered_level(raw, &ctx),
        )
        .await;
    }
    run_step(
        run,
        r.info,
        job_id,
        StepCall {
            vars,
            schema: bl::level_schema(r.formats, &codes, r.count),
            fake_context,
            max_tokens: bl::level_max_tokens(r.count),
            supplied_material_id: None,
        },
        |raw: &RawBloomLevel| evaluate_bloom_level(raw, &ctx),
    )
    .await
}

/// The question as the judge sees it.
fn question_text(code: &str, item: &CleanBloomItem) -> String {
    let it = &item.item;
    let mut text = format!(
        "{code}（{}）{}",
        it.answer_format,
        clip_chars(&it.prompt, 400)
    );
    if !it.options.is_empty() {
        text.push_str(&format!(
            "\n  選項：{}",
            it.options
                .iter()
                .enumerate()
                .map(|(i, o)| format!("{} {}", option_label(i), clip_chars(o, 120)))
                .collect::<Vec<_>>()
                .join(" ")
        ));
    }
    if !it.answer.trim().is_empty() {
        text.push_str(&format!("\n  參考答案：{}", clip_chars(&it.answer, 300)));
    }
    text
}

/// The judge: one call that classifies every question (`target` only reaches the fake model).
async fn check_call(
    run: &Run,
    job_id: i64,
    questions: &[(Bloom, CleanBloomItem)],
) -> AppResult<StepResult<Vec<Judged>>> {
    let ids: Vec<String> = (1..=questions.len()).map(|n| format!("Q{n}")).collect();
    let vars: HashMap<&'static str, String> = HashMap::from([
        ("passage_numbered", run.input.worksheet.material.numbered()),
        ("question_count", questions.len().to_string()),
        (
            "questions",
            ids.iter()
                .zip(questions)
                .map(|(id, (_, item))| question_text(id, item))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
    ]);
    let fake_context = json!({
        "task": KEY_CHECK,
        "items": ids.iter().zip(questions)
            .map(|(id, (target, _))| json!({ "id": id, "target": target.as_str() }))
            .collect::<Vec<_>>(),
    });
    let call = run_step(
        run,
        &CHECK,
        job_id,
        StepCall {
            vars,
            schema: bl::check_schema(&ids),
            fake_context,
            max_tokens: bl::check_max_tokens(ids.len()),
            supplied_material_id: None,
        },
        |raw: &RawBloomCheck| evaluate_bloom_check(raw, &ids),
    );
    run.state.ai.outside_comparison().scope(call).await
}

// ---------------------------------------------------------------- the judge and its consequences

struct Checked {
    outcome: &'static str,
    interaction_id: Option<i64>,
    message: Option<String>,
    /// For `content.notices`, in question order.
    notices: Vec<String>,
}

fn redo_note(b: Bloom, wrong: &[(&CleanBloomItem, &Judged)]) -> String {
    format!(
        "\n\n【重新出題】下列題目原本要出「{}」層次，但審查判斷不是這個層次。請重新設計 {} 題真正屬於「{}」層次的題目來取代它們（不要只改幾個字）：\n{}",
        b.label(),
        wrong.len(),
        b.label(),
        wrong
            .iter()
            .map(|(item, j)| format!(
                "- {} → 審查判斷：{}（{}）",
                clip_chars(&item.item.prompt, 200),
                j.bloom.label(),
                j.reason
            ))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

/// Judges every question of `drafts`. Questions too far from their target are written again
/// once (one call per affected level) and the new ones judged again; a question that still
/// misses is labelled with the judged level and gets a notice. `first_no[i]` is the number of
/// the first question of `drafts[i]`; `outside` are the prompts of other blocks (not to be
/// repeated by the rewritten questions).
async fn judge_and_fix(
    run: &Run,
    job_id: i64,
    output: Output,
    drafts: &mut [LevelDraft],
    first_no: &[usize],
    selected_formats: &[String],
    outside: &[String],
) -> AppResult<Checked> {
    let refs: Vec<(usize, usize)> = drafts
        .iter()
        .enumerate()
        .flat_map(|(li, l)| (0..l.items.len()).map(move |ii| (li, ii)))
        .collect();
    if refs.is_empty() {
        return Ok(Checked {
            outcome: "skipped",
            interaction_id: None,
            message: Some("沒有題目可以檢查。".to_string()),
            notices: Vec::new(),
        });
    }
    let question = |drafts: &[LevelDraft], (li, ii): (usize, usize)| {
        let d = &drafts[li].items[ii];
        (d.target, d.item.clone())
    };
    let questions: Vec<(Bloom, CleanBloomItem)> =
        refs.iter().map(|r| question(drafts, *r)).collect();
    let (judge_id, judged) = match check_call(run, job_id, &questions).await? {
        StepResult::Shown {
            interaction_id,
            output,
        } => (interaction_id, output),
        StepResult::Failed {
            outcome,
            interaction_id,
            reason,
        } => {
            return Ok(Checked {
                outcome,
                interaction_id,
                message: Some(format!(
                    "{reason}，這一步沒有完成；題目標的是出題時的目標層次。"
                )),
                notices: vec![format!(
                "Bloom 層次的檢查沒有完成（{reason}）；題目標的是出題時的目標層次，可以自己確認。"
            )],
            })
        }
    };

    let mut notices: Vec<(usize, String)> = Vec::new();
    let relabel = |drafts: &mut [LevelDraft],
                   notices: &mut Vec<(usize, String)>,
                   (li, ii): (usize, usize),
                   judged: Bloom| {
        let d = &mut drafts[li].items[ii];
        d.label = judged;
        let no = first_no.get(li).copied().unwrap_or(1) + ii;
        notices.push((no, bl::relabel_notice(no, d.target, judged)));
    };

    // Too far from the target: per level, in order.
    let mut wrong: BTreeMap<usize, Vec<(usize, Judged)>> = BTreeMap::new();
    for j in judged {
        let (li, ii) = refs[j.index];
        if bl::is_mismatch(drafts[li].items[ii].target, j.bloom) {
            wrong.entry(li).or_default().push((ii, j));
        }
    }
    let mut redone: Vec<(usize, usize)> = Vec::new();
    for (li, list) in &wrong {
        let li = *li;
        let b = drafts[li].bloom;
        let earlier: Vec<String> = outside
            .iter()
            .cloned()
            .chain(drafts.iter().enumerate().flat_map(|(lj, l)| {
                l.items
                    .iter()
                    .enumerate()
                    .filter(move |(ij, _)| !(lj == li && list.iter().any(|(ii, _)| ii == ij)))
                    .map(|(_, d)| d.item.item.prompt.clone())
            }))
            .collect();
        let pairs: Vec<(&CleanBloomItem, &Judged)> = list
            .iter()
            .map(|(ii, j)| (&drafts[li].items[*ii].item, j))
            .collect();
        let note = redo_note(b, &pairs);
        let formats = formats_for(output, b, selected_formats);
        run.progress
            .note(JobStep::BloomCheck.as_str(), Some(NOTE_REDO))
            .await;
        let result = level_call(
            run,
            job_id,
            LevelRequest {
                output,
                info: step_for(output, b, true),
                bloom: b,
                count: list.len(),
                formats: &formats,
                earlier: &earlier,
                redo: Some(note),
            },
        )
        .await?;
        let new_items = match result {
            StepResult::Shown { output, .. } => output.items,
            StepResult::Failed { .. } => Vec::new(),
        };
        for (k, (ii, j)) in list.iter().enumerate() {
            match new_items.get(k) {
                Some(new) => {
                    drafts[li].items[*ii].item = new.clone();
                    redone.push((li, *ii));
                }
                // Nothing to replace it with: it stays, labelled as judged.
                None => relabel(drafts, &mut notices, (li, *ii), j.bloom),
            }
        }
        // The steps were written for the questions just replaced (#584): keep only those that
        // still fit the level's questions.
        let questions: Vec<(&str, &str)> = drafts[li]
            .items
            .iter()
            .map(|d| (d.item.item.prompt.as_str(), d.item.item.answer.as_str()))
            .collect();
        let steps = steps_for_questions(&drafts[li].steps, &questions);
        drafts[li].steps = steps;
        let texts: Vec<&str> = drafts[li]
            .items
            .iter()
            .flat_map(|d| {
                [
                    d.item.item.prompt.as_str(),
                    d.item.item.answer.as_str(),
                    d.item.item.evidence.as_deref().unwrap_or(""),
                    d.item.hint.as_str(),
                ]
            })
            .collect();
        let review = steps_to_review(&drafts[li].steps, &texts);
        drafts[li].steps_review = review;
    }
    if !redone.is_empty() {
        let questions: Vec<(Bloom, CleanBloomItem)> =
            redone.iter().map(|r| question(drafts, *r)).collect();
        run.progress
            .note(JobStep::BloomCheck.as_str(), Some(NOTE_RECHECK))
            .await;
        // A second judgement that fails leaves the new questions with their target.
        if let StepResult::Shown { output, .. } = check_call(run, job_id, &questions).await? {
            for j in output {
                let r = redone[j.index];
                if bl::is_mismatch(drafts[r.0].items[r.1].target, j.bloom) {
                    relabel(drafts, &mut notices, r, j.bloom);
                }
            }
        }
    }
    notices.sort_by_key(|(no, _)| *no);
    Ok(Checked {
        outcome: "shown",
        interaction_id: Some(judge_id),
        message: None,
        notices: notices.into_iter().map(|(_, n)| n).collect(),
    })
}

// ---------------------------------------------------------------- blocks

/// The scaffolds of a level's block: the written steps (R5; the program's own when the model
/// gave none), the worked example (閱讀理解題: every version; 差異化學習單: 基礎版 and 一般版,
/// support goes down) and the linking words, graded per version (T5).
fn level_scaffolds(
    block: &Block,
    draft: &LevelDraft,
    output: Output,
    levels: &[Level],
) -> Vec<Scaffold> {
    let steps = if draft.steps.is_empty() {
        auto_steps(block)
    } else {
        draft.steps.clone()
    };
    let mut out = vec![Scaffold {
        auto: draft.steps.is_empty(),
        review: if draft.steps.is_empty() {
            Vec::new()
        } else {
            draft.steps_review.clone()
        },
        ..Scaffold::procedural(format!("{}-sp", block.id), KIND_STEPS, steps, levels)
    }];
    if !draft.example.trim().is_empty() {
        let shown: Vec<Level> = if output.hides_example_for_advanced() {
            levels
                .iter()
                .copied()
                .filter(|l| *l != Level::Advanced)
                .collect()
        } else {
            levels.to_vec()
        };
        if !shown.is_empty() {
            out.push(Scaffold::support(
                format!("{}-sx", block.id),
                ScaffoldType::Verbal,
                KIND_EXAMPLE,
                draft.example.clone(),
                shown,
            ));
        }
    }
    if let Some(linking) = &draft.linking {
        for level in levels {
            let words = linking.words(*level);
            if words.is_empty() {
                continue;
            }
            let lead = if linking.function.trim().is_empty() {
                "Linking words".to_string()
            } else {
                format!("Linking words for {}", linking.function.trim())
            };
            out.push(Scaffold::support(
                format!("{}-sl{}", block.id, level.as_str()),
                ScaffoldType::Verbal,
                KIND_WORD_LIST,
                format!("{lead}: {}", words.join(", ")),
                vec![*level],
            ));
        }
    }
    out
}

/// A level's block. Every question is in all of the worksheet's versions: a 閱讀理解題 has one
/// version (or the teacher's), a 差異化學習單 three, which differ only in each question's
/// `tiers` (T2).
fn level_block(
    id: &str,
    draft: &LevelDraft,
    material: &Material,
    output: Output,
    levels: &[Level],
    base: Option<&BaseBlock>,
) -> Block {
    let b = draft.bloom;
    let mut nos: Vec<usize> = draft
        .items
        .iter()
        .flat_map(|d| d.item.paragraph_nos.iter().copied())
        .collect();
    nos.sort_unstable();
    nos.dedup();
    let items = draft
        .items
        .iter()
        .enumerate()
        .map(|(k, d)| Item {
            id: format!("{id}-i{}", k + 1),
            answer_format: Some(AnswerFormat::from(d.item.item.answer_format.as_str())),
            prompt: d.item.item.prompt.clone(),
            options: d.item.item.options.clone(),
            answer: d.item.item.answer.clone(),
            evidence: d.item.item.evidence.clone().unwrap_or_default(),
            purpose: None,
            levels: levels.to_vec(),
            origin: Origin::Ai,
            bloom: Some(d.label),
            hint: d.hint(),
            frame: String::new(),
            tiers: d
                .item
                .tiers
                .iter()
                .filter(|t| levels.contains(&t.level))
                .cloned()
                .collect(),
            table: d.item.item.table.as_ref().map(|t| t.to_item_table()),
            kept_options: Vec::new(),
            organizer: d.item.item.organizer.clone(),
        })
        .collect();
    let mut block = Block {
        id: id.to_string(),
        kind: BlockKind::Activity,
        title: bl::block_title(b),
        // Prompt version 2 writes steps and no instructions: the block then keeps the one of the
        // version it continues (#538) or gets its level's introduction, so no block's 作答指示 is
        // left empty (#533).
        instructions: match &draft.failure {
            Some(_) => String::new(),
            None if draft.instructions.trim().is_empty() => base
                .and_then(|base| kept_instruction(base, &draft_formats(draft)))
                .unwrap_or_else(|| b.intro().to_string()),
            None => draft.instructions.trim().to_string(),
        },
        paragraph_ids: nos
            .iter()
            .filter_map(|no| material.id_of(*no as i64))
            .map(str::to_string)
            .collect(),
        student_tasks: b.student_tasks().iter().map(|t| t.to_string()).collect(),
        items,
        origin: if draft.failure.is_some() {
            Origin::Teacher
        } else {
            Origin::Ai
        },
        message: draft
            .failure
            .as_ref()
            .map(|reason| empty_message(&format!("『{}』層次的題目", b.label()), reason)),
        bloom: Some(b),
        ..Block::default()
    };
    if draft.failure.is_none() {
        block.scaffolds = level_scaffolds(&block, draft, output, levels);
    }
    block
}

/// The answer formats of a level's questions.
fn draft_formats(draft: &LevelDraft) -> Vec<&str> {
    draft
        .items
        .iter()
        .map(|d| d.item.item.answer_format.as_str())
        .collect()
}

/// The instruction of the continued version's block, when it has one that fits the new
/// questions: one that names an answer format they do not have (「circle the best answer」 over
/// open questions) is not kept.
fn kept_instruction(base: &BaseBlock, formats: &[&str]) -> Option<String> {
    let text = base.instructions.trim();
    let fits = formats_named(text).iter().all(|f| formats.contains(f));
    (!text.is_empty() && fits).then(|| text.to_string())
}

impl Draft {
    fn hint(&self) -> String {
        self.item.hint.trim().to_string()
    }
}

/// What the system used for the generation: the versions (tiered: all three; otherwise the
/// selected ones or 一般版), the levels and counts actually generated, the 產生設定 options that
/// apply to the output (a 閱讀理解題 has no warm-up, word bank or sentence frames), and why.
fn chosen_for(settings: &Settings, plan: &[(Bloom, usize)]) -> Chosen {
    let mut s = settings.clone();
    let unused = settings.output.unused_generation();
    s.generation.retain(|g| !unused.contains(&g.as_str()));
    let mut auto: Vec<String> = Vec::new();
    let total: usize = plan.iter().map(|(_, n)| n).sum();
    let asked_levels = if settings.bloom.is_empty() {
        Bloom::ALL.len()
    } else {
        crate::worksheet::normalise_bloom_levels(&settings.bloom).len()
    };
    let mut reasons = vec![bl::summary(plan)];
    s.levels = settings.output.levels(settings);
    if settings.levels.is_empty() && s.levels == [Level::Standard] {
        auto.push("levels".to_string());
        reasons.push("版本：預設產生一般版。".to_string());
    }
    if settings.bloom_counts.is_some() {
        reasons.push(format!("題數：依指定的各層次題數，共 {total} 題。"));
    } else {
        if settings.bloom.is_empty() {
            reasons.push("層次：沒有指定，六個層次都出。".to_string());
        }
        reasons.push(match settings.question_count {
            None => format!(
                "題數：沒有指定，{}預設 {} 題。",
                settings.output.label(),
                settings.output.default_count()
            ),
            Some(_) if plan.len() < asked_levels => {
                format!("題數：共 {total} 題，比層次少，所以從淺到深挑 {total} 個層次，各 1 題。")
            }
            Some(_) => format!("題數：共 {total} 題，每個層次至少 1 題。"),
        });
    }
    if settings.output == Output::Tiered {
        reasons.push(tiered::TIERED_REASON.to_string());
    }
    s.bloom = plan.iter().map(|(b, _)| *b).collect();
    s.question_count = Some(total as i32);
    Chosen {
        settings: s,
        auto,
        item_budget: total,
        reasons,
    }
}

// ---------------------------------------------------------------- a whole generation

/// The progress and the work of the per-level generation of run `run_no`.
pub(super) async fn begin_generation(
    state: &AppState,
    input: RunInput,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    // One step per level, in the order they are written, then the judge.
    let output = input.worksheet.settings.output;
    let steps: Vec<Step> = bl::plan(&input.worksheet.settings)
        .into_iter()
        .map(|(b, _)| Step::new(level_key(b), &level_label(output, b, false)))
        .chain([Step::new(JobStep::BloomCheck.as_str(), L_CHECK)])
        .collect();
    let tracker = open_progress(state, worksheet_id, run_no, steps).await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let hold = ids.get(&JobStep::BloomCheck).copied();
        let mut run = Run::new(&state2, input, run_no, hold, progress).await?;
        super::class_design::design(&mut run, ids[&JobStep::Bloom]).await?;
        generate(&run, &ids).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
}

/// The judge's step of the run's progress, as the judge ended.
async fn record_check(progress: &Arc<Tracker>, checked: &Checked) {
    match checked.outcome {
        "shown" => progress.done(JobStep::BloomCheck.as_str()).await,
        "skipped" => progress.skip(JobStep::BloomCheck.as_str()).await,
        _ => {
            progress
                .fail(
                    JobStep::BloomCheck.as_str(),
                    checked.message.as_deref().unwrap_or_default(),
                )
                .await
        }
    }
}

/// A level's step of the run's progress, as its call ended.
async fn record_level(progress: &Arc<Tracker>, draft: &LevelDraft) {
    let key = level_key(draft.bloom);
    match &draft.failure {
        None => {
            progress
                .preview(
                    key,
                    draft
                        .items
                        .iter()
                        .map(|d| d.item.item.prompt.clone())
                        .collect(),
                )
                .await;
            progress.done(key).await
        }
        Some(reason) => {
            let what = format!("『{}』層次的題目", draft.bloom.label());
            progress.fail(key, &empty_message(&what, reason)).await
        }
    }
}

async fn make_level(
    run: &Run,
    job_id: i64,
    selected_formats: &[String],
    b: Bloom,
    count: usize,
    done: &Mutex<Vec<(Bloom, Vec<String>)>>,
) -> AppResult<LevelDraft> {
    // The questions the lower levels have written so far.
    let earlier: Vec<String> = done
        .lock()
        .map(|d| {
            let mut lower: Vec<&(Bloom, Vec<String>)> = d.iter().filter(|(l, _)| *l < b).collect();
            lower.sort_by_key(|(l, _)| *l);
            lower
                .into_iter()
                .flat_map(|(_, p)| p.iter().cloned())
                .collect()
        })
        .unwrap_or_default();
    let output = run.input.worksheet.settings.output;
    let formats = formats_for(output, b, selected_formats);
    let result = level_call(
        run,
        job_id,
        LevelRequest {
            output,
            info: step_for(output, b, false),
            bloom: b,
            count,
            formats: &formats,
            earlier: &earlier,
            redo: None,
        },
    )
    .await?;
    let draft = match result {
        StepResult::Shown { output, .. } => {
            let draft = LevelDraft::from_output(b, output);
            if let Ok(mut d) = done.lock() {
                d.push((b, draft.prompts().map(str::to_string).collect()));
            }
            draft
        }
        StepResult::Failed { reason, .. } => LevelDraft::failed(b, reason),
    };
    record_level(&run.progress, &draft).await;
    Ok(draft)
}

/// The number of the first question of each draft (questions numbered through the sheet).
fn first_numbers(drafts: &[LevelDraft], start: usize) -> Vec<usize> {
    let mut no = start;
    drafts
        .iter()
        .map(|d| {
            let first = no;
            no += d.items.len();
            first
        })
        .collect()
}

async fn generate(run: &Run, jobs: &HashMap<JobStep, i64>) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    let material = &ws.material;
    let settings = &ws.settings;
    let output = settings.output;
    let plan = bl::plan(settings);
    let chosen = chosen_for(settings, &plan);
    let levels = chosen.settings.levels.clone();
    let level_job = jobs[&JobStep::Bloom];
    let check_job = jobs[&JobStep::BloomCheck];

    // ---- one call per level, one after another in Bloom order: every level sees all the
    // questions the lower levels wrote (run concurrently, 理解 re-asked what 記憶 had just asked).
    let done: Mutex<Vec<(Bloom, Vec<String>)>> = Mutex::new(Vec::new());
    let done = &done;
    let formats = &settings.answer_formats;
    let mut drafts: Vec<LevelDraft> = stream::iter(plan.iter().copied())
        .map(move |(b, n)| make_level(run, level_job, formats, b, n, done))
        .buffered(1)
        .try_collect()
        .await?;
    let failed = drafts.iter().filter(|d| d.failure.is_some()).count();
    let (outcome, message) = match failed {
        0 => ("shown", None),
        n if n == drafts.len() => (
            "blocked",
            Some("所有層次都沒有產生成功；你可以按「產生」再試一次，或自己寫。".to_string()),
        ),
        n => (
            "shown",
            Some(format!(
                "{n} 個層次沒有產生成功；可以在那一區按「重新產生」，或自己寫。"
            )),
        ),
    };
    let total: usize = plan.iter().map(|(_, n)| n).sum();
    let context = run.context(&[
        ("Bloom 層次", bl::summary(&plan)),
        ("題數", format!("{total} 題")),
    ]);
    mark_outcome(
        db,
        level_job,
        Close::Done,
        outcome,
        message.as_deref(),
        None,
        &context,
    )
    .await?;

    // ---- the judge
    let first_no = first_numbers(&drafts, 1);
    let checked =
        judge_and_fix(run, check_job, output, &mut drafts, &first_no, formats, &[]).await?;
    record_check(&run.progress, &checked).await;
    let context = run.check_context(&[(
        "要檢查的題目",
        format!("{} 題", drafts.iter().map(|d| d.items.len()).sum::<usize>()),
    )]);
    mark_outcome(
        db,
        check_job,
        Close::Held,
        checked.outcome,
        checked.message.as_deref(),
        checked.interaction_id,
        &context,
    )
    .await?;

    // ---- assembly, in code: one block per level, in Bloom order
    let blocks: Vec<Block> = drafts
        .iter()
        .enumerate()
        .map(|(i, d)| {
            level_block(
                &format!("r{}b{}", run.run_no, i + 1),
                d,
                material,
                output,
                &levels,
                ws.brief
                    .based_on
                    .as_ref()
                    .and_then(|base| base.block(d.bloom)),
            )
        })
        .collect();
    // A level that kept fewer questions than asked (the others failed their checks twice) says
    // so; before, the worksheet was silently one question short.
    let mut notices: Vec<String> = plan
        .iter()
        .zip(&drafts)
        .filter(|((_, n), d)| d.failure.is_none() && d.items.len() < *n)
        .map(|((b, n), d)| {
            format!(
                "『{}』層次要出 {n} 題，只留下 {} 題（其他題目沒有通過檢查）。可以在那一區按「重新產生」，或自己補。",
                b.label(),
                d.items.len()
            )
        })
        .collect();
    notices.extend(checked.notices);
    let mut content = super::content_from_latest(run, blocks, chosen, levels, notices).await?;
    if output.shows_objectives() {
        // T1: every version of a 差異化學習單 starts with the shared objectives.
        content.show_objectives = true;
    } else {
        content.student_order = Vec::new();
    }
    let relabelled = content.notices.len();
    // No pictures are queued for a worksheet made per Bloom level (as before #152).
    super::save_generated(
        run,
        content,
        false,
        json!({
            "output": output.as_str(),
            "bloom": plan.iter().map(|(b, n)| json!([b.as_str(), n])).collect::<Vec<_>>(),
            "failed_blocks": failed, "relabelled": relabelled,
        }),
    )
    .await
}

// ---------------------------------------------------------------- one block again

/// The Bloom level a block was made for, when the worksheet was made per Bloom level: the
/// block's `bloom`, else its fixed title, else the level most of its questions carry.
pub(super) fn level_of_block(input: &RunInput, block: &Block) -> Option<Bloom> {
    let output = input
        .content
        .generation_settings(&input.worksheet.settings)
        .output;
    if !output.by_bloom() {
        return None;
    }
    block
        .bloom
        .or_else(|| bl::level_of_title(&block.title))
        .or_else(|| {
            let mut counts: BTreeMap<Bloom, usize> = BTreeMap::new();
            for b in block.items.iter().filter_map(|i| i.bloom) {
                *counts.entry(b).or_default() += 1;
            }
            counts
                .into_iter()
                .max_by_key(|(b, n)| (*n, std::cmp::Reverse(*b)))
                .map(|(b, _)| b)
        })
}

/// The progress and the work of regenerating one level's block of run `run_no`.
pub(super) async fn begin_block(
    state: &AppState,
    input: RunInput,
    old: Block,
    level: Bloom,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let output = input
        .content
        .generation_settings(&input.worksheet.settings)
        .output;
    let steps = [
        Step::new(level_key(level), &level_label(output, level, true)),
        Step::new(JobStep::BloomCheck.as_str(), L_CHECK),
    ];
    let tracker = open_progress(state, worksheet_id, run_no, steps).await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let hold = ids.get(&JobStep::BloomCheck).copied();
        let run = Run::new(&state2, input, run_no, hold, progress).await?;
        regenerate(&run, &ids, old, level).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
}

async fn regenerate(
    run: &Run,
    jobs: &HashMap<JobStep, i64>,
    old: Block,
    b: Bloom,
) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    let content = &run.input.content;
    // The settings of the generation this block belongs to.
    let settings = content.generation_settings(&ws.settings);
    let output = settings.output;
    let levels = if !content.levels.is_empty() {
        content.levels.clone()
    } else {
        output.levels(settings)
    };
    let count = if old.items.is_empty() {
        bl::plan(settings)
            .into_iter()
            .find(|(l, _)| *l == b)
            .map_or(1, |(_, n)| n)
    } else {
        old.items.len()
    }
    .clamp(1, *crate::worksheet::QUESTION_COUNT_RANGE.end() as usize);
    let formats = formats_for(output, b, &settings.answer_formats);
    let others: Vec<String> = content
        .blocks
        .iter()
        .filter(|x| x.id != old.id)
        .flat_map(|x| x.items.iter().map(|i| i.prompt.clone()))
        .collect();
    let result = level_call(
        run,
        jobs[&JobStep::Bloom],
        LevelRequest {
            output,
            info: step_for(output, b, false),
            bloom: b,
            count,
            formats: &formats,
            earlier: &others,
            redo: None,
        },
    )
    .await?;
    let context = run.context(&[("Bloom 層次", b.label().to_string())]);
    let Ok((out, interaction_id)) =
        close(run, jobs[&JobStep::Bloom], level_key(b), result, &context).await?
    else {
        skip(run, jobs.get(&JobStep::BloomCheck), SKIPPED).await?;
        return Ok(());
    };
    let mut drafts = vec![LevelDraft::from_output(b, out)];
    let position = content
        .blocks
        .iter()
        .position(|x| x.id == old.id)
        .unwrap_or(0);
    let before: usize = content.blocks[..position]
        .iter()
        .map(|x| x.items.len())
        .sum();
    let checked = judge_and_fix(
        run,
        jobs[&JobStep::BloomCheck],
        output,
        &mut drafts,
        &[before + 1],
        &settings.answer_formats,
        &others,
    )
    .await?;
    record_check(&run.progress, &checked).await;
    let context = run.check_context(&[("要檢查的題目", format!("{} 題", drafts[0].items.len()))]);
    mark_outcome(
        db,
        jobs[&JobStep::BloomCheck],
        Close::Held,
        checked.outcome,
        checked.message.as_deref(),
        checked.interaction_id,
        &context,
    )
    .await?;
    let base = ws
        .brief
        .based_on
        .as_ref()
        .and_then(|b| b.block(drafts[0].bloom));
    let block = level_block(&old.id, &drafts[0], &ws.material, output, &levels, base);
    replace_block(run, &old, block, interaction_id, checked.notices).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worksheet::{BaseQuestion, GEN_OBJECTIVES};

    /// The progress strings the four per-level tables held before they were built from the
    /// level's label.
    #[test]
    fn level_steps_keep_their_progress_text() {
        let old: [(Output, bool, [[&str; 3]; 6]); 4] = [
            (
                Output::Worksheet,
                false,
                [
                    [
                        "bloom:remember",
                        "正在出『記憶』層次的題目",
                        "『記憶』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:understand",
                        "正在出『理解』層次的題目",
                        "『理解』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:apply",
                        "正在出『應用』層次的題目",
                        "『應用』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:analyze",
                        "正在出『分析』層次的題目",
                        "『分析』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:evaluate",
                        "正在出『評鑑』層次的題目",
                        "『評鑑』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:create",
                        "正在出『創造』層次的題目",
                        "『創造』層次有題目沒有通過檢查，正在修正",
                    ],
                ],
            ),
            (
                Output::Worksheet,
                true,
                [
                    [
                        "bloom_check",
                        "正在重出層次不符的『記憶』題目",
                        "正在修正重出的『記憶』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『理解』題目",
                        "正在修正重出的『理解』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『應用』題目",
                        "正在修正重出的『應用』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『分析』題目",
                        "正在修正重出的『分析』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『評鑑』題目",
                        "正在修正重出的『評鑑』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『創造』題目",
                        "正在修正重出的『創造』題目",
                    ],
                ],
            ),
            (
                Output::Tiered,
                false,
                [
                    [
                        "bloom:remember",
                        "正在出『記憶』層次的題目與三個版本的支持",
                        "『記憶』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:understand",
                        "正在出『理解』層次的題目與三個版本的支持",
                        "『理解』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:apply",
                        "正在出『應用』層次的題目與三個版本的支持",
                        "『應用』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:analyze",
                        "正在出『分析』層次的題目與三個版本的支持",
                        "『分析』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:evaluate",
                        "正在出『評鑑』層次的題目與三個版本的支持",
                        "『評鑑』層次有題目沒有通過檢查，正在修正",
                    ],
                    [
                        "bloom:create",
                        "正在出『創造』層次的題目與三個版本的支持",
                        "『創造』層次有題目沒有通過檢查，正在修正",
                    ],
                ],
            ),
            (
                Output::Tiered,
                true,
                [
                    [
                        "bloom_check",
                        "正在重出層次不符的『記憶』題目",
                        "正在修正重出的『記憶』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『理解』題目",
                        "正在修正重出的『理解』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『應用』題目",
                        "正在修正重出的『應用』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『分析』題目",
                        "正在修正重出的『分析』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『評鑑』題目",
                        "正在修正重出的『評鑑』題目",
                    ],
                    [
                        "bloom_check",
                        "正在重出層次不符的『創造』題目",
                        "正在修正重出的『創造』題目",
                    ],
                ],
            ),
        ];
        for (output, redo, rows) in old {
            for (b, [progress, phase, repair]) in Bloom::ALL.into_iter().zip(rows) {
                let info = step_for(output, b, redo);
                assert_eq!(
                    (info.progress, info.phase, info.repair_phase),
                    (progress, phase, repair)
                );
            }
        }
    }

    #[test]
    fn chosen_reports_the_distribution() {
        let s = Settings {
            output: Output::Comprehension,
            ..Settings::default()
        };
        let plan = bl::plan(&s);
        let c = chosen_for(&s, &plan);
        assert_eq!(
            c.reasons[0],
            "Bloom：記憶 2、理解 2、應用 1、分析 1、評鑑 1、創造 1"
        );
        assert_eq!(c.item_budget, 8);
        assert_eq!(c.settings.levels, [Level::Standard]);
        assert_eq!(c.settings.question_count, Some(8));
        assert!(c.settings.normalised().is_ok());
        let few = Settings {
            output: Output::Comprehension,
            question_count: Some(4),
            ..Settings::default()
        };
        let c = chosen_for(&few, &bl::plan(&few));
        assert!(
            c.reasons
                .iter()
                .any(|r| r == "題數：共 4 題，比層次少，所以從淺到深挑 4 個層次，各 1 題。"),
            "{:?}",
            c.reasons
        );
        let t = Settings {
            output: Output::Tiered,
            ..Settings::default()
        };
        let c = chosen_for(&t, &bl::plan(&t));
        assert_eq!(c.settings.levels, Level::ALL);
        assert!(c.reasons.iter().any(|r| r == tiered::TIERED_REASON));
        assert_eq!(first_numbers(&[], 1), Vec::<usize>::new());
    }

    #[test]
    fn a_comprehension_generation_does_not_claim_a_word_bank() {
        use crate::worksheet::{
            GENERATION_OPTIONS, GEN_EXAMPLE, GEN_FRAMES, GEN_GUIDING, GEN_WARMUP, GEN_WORD_LIST,
        };
        // The worksheet's defaults (加入暖身活動、提供字詞表、提供句型框架) ride along unseen.
        let s = Settings {
            output: Output::Comprehension,
            generation: GENERATION_OPTIONS.map(String::from).to_vec(),
            ..Settings::default()
        };
        let c = chosen_for(&s, &bl::plan(&s));
        assert_eq!(
            c.settings.generation,
            [GEN_OBJECTIVES, GEN_GUIDING, GEN_EXAMPLE]
        );
        assert!(c.settings.normalised().is_ok());
        // The teacher's own settings keep them, for when the full worksheet is made again.
        assert_eq!(s.generation.len(), GENERATION_OPTIONS.len());
        // A 差異化學習單 keeps what was ticked.
        let t = Settings {
            output: Output::Tiered,
            ..s.clone()
        };
        let c = chosen_for(&t, &bl::plan(&t));
        assert!([GEN_WARMUP, GEN_WORD_LIST, GEN_FRAMES]
            .iter()
            .all(|g| c.settings.wants(g)));
    }

    // The level a 差異化學習單 continues (#538). Written by Qwen4-35B-A3B-NVFP4; reviewed by Claude.
    #[test]
    fn a_level_continuing_a_version_is_given_its_block() {
        let base = BasedOn {
            version_no: 4,
            blocks: vec![BaseBlock {
                bloom: Some(Bloom::Understand),
                title: "Think about meaning".into(),
                instructions: "Circle the best answer.".into(),
                questions: vec![
                    BaseQuestion {
                        answer_format: "選擇題".into(),
                        prompt: "What does flood mean?".into(),
                    },
                    BaseQuestion {
                        answer_format: "".into(),
                        prompt: "Why did they leave?".into(),
                    },
                ],
            }],
            ..Default::default()
        };

        let r = level_request("Make it easier", Some(&base), Bloom::Understand);
        assert!(r.starts_with("Make it easier\n\n"), "starts_with: {r:?}");
        assert!(
            r.contains("第 4 版的「Think about meaning」"),
            "version and title: {r:?}"
        );
        assert!(
            r.contains("\n作答指示：Circle the best answer.\n"),
            "instructions: {r:?}"
        );
        assert!(
            r.contains("\n1.（選擇題）What does flood mean?"),
            "first question: {r:?}"
        );
        assert!(r.ends_with("\n2.Why did they leave?"), "ends_with: {r:?}");

        let blank = level_request("  ", Some(&base), Bloom::Understand);
        assert!(
            blank.starts_with("這一個層次延續第 4 版"),
            "blank request: {blank:?}"
        );

        let other_level = level_request("Make it easier", Some(&base), Bloom::Apply);
        assert_eq!(
            other_level,
            or_none("Make it easier"),
            "other level: {other_level:?}"
        );

        let no_base = level_request("Make it easier", None, Bloom::Understand);
        assert_eq!(no_base, or_none("Make it easier"), "no base: {no_base:?}");
    }

    #[test]
    fn a_kept_instruction_names_only_formats_the_new_questions_have() {
        let base = |s: &str| BaseBlock {
            instructions: s.into(),
            ..Default::default()
        };

        assert_eq!(
            kept_instruction(&base(" Circle the best answer. "), &["簡答題"]),
            None,
            "instruction names a format the new questions lack"
        );
        assert_eq!(
            kept_instruction(&base(" Circle the best answer. "), &["選擇題", "簡答題"]),
            Some("Circle the best answer.".to_string()),
            "instruction names a format the new questions have"
        );
        assert_eq!(
            kept_instruction(
                &base("In this part, you will think about the text."),
                &["簡答題"]
            ),
            Some("In this part, you will think about the text.".to_string()),
            "instruction names no format"
        );
        assert_eq!(
            kept_instruction(&base("   "), &["簡答題"]),
            None,
            "blank instruction"
        );
    }
}
