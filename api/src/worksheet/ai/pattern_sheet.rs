//! The generation of a 句型學習單 (#642): one job (step `pattern`) with one call. The sheet is
//! assembled in code ([`crate::worksheet::assemble::pattern_sheet`]), so it is made also when
//! the call delivers nothing. 重新產生 of one block makes that step again.

use std::collections::HashMap;

use serde_json::json;

use super::candidates::whole_sentences;
use super::fixed_sheet::{self, Assembled};
use super::{
    drive, open_progress, run_step, JobStep, Run, RunInput, Start, StepCall, StepInfo, StepResult,
};
use crate::error::{AppError, AppResult};
use crate::lesson_text::ObjectiveType;
use crate::progress::Step;
use crate::teaching_context::track_label;
use crate::worksheet::assemble::pattern_sheet::{follow_contrast, PatternSheet};
use crate::worksheet::checks::pattern_leak::{student_texts, LeakRule};
use crate::worksheet::checks::pattern_sheet::{
    evaluate, level_cap, schema, without_model, ArticleSentence, CleanPattern, PatternFacts,
    RawPatternSheet,
};
use crate::worksheet::checks::pattern_words::fixed_words;
use crate::worksheet::{
    Block, Chosen, Content, Level, Objective, Origin, Output, PatternApproach, PatternAsk,
    PatternMemo, PatternStep, RealExample, Settings, MSG_NEED_PATTERN,
};
use crate::AppState;

pub(super) const KEY: &str = "pattern_sheet";
pub const L_PATTERN: &str = "準備句型的例句和練習";
const MAX_TOKENS: u32 = 5000;
const OBJECTIVE_ID: &str = "o1";

const PATTERN: StepInfo = StepInfo {
    key: KEY,
    scaffold: "SC-PATTERN-SHEET",
    schema_name: KEY,
    phase: "正在準備句型的例句和練習",
    repair_phase: "有幾個部分沒有通過檢查，正在修正",
    progress: JobStep::Pattern.as_str(),
    retry_note: true,
};

/// 400 when the pattern or its rule is missing.
pub(super) fn check_pattern(ask: Option<&PatternAsk>) -> AppResult<()> {
    match ask.map_or(Some(MSG_NEED_PATTERN), PatternAsk::missing) {
        Some(message) => Err(AppError::bad_request(message)),
        None => Ok(()),
    }
}

/// What the sheet teaches: what it was made with. A block made again keeps to it also when the
/// settings have changed since, so the steps agree.
pub(super) fn sheet_ask(input: &RunInput) -> Option<&PatternAsk> {
    input
        .content
        .chosen
        .as_ref()
        .and_then(|c| c.settings.pattern.as_ref())
        .or(input.worksheet.settings.pattern.as_ref())
}

/// The exam picks of the sheet: those it was made with, like its pattern.
fn sheet_picks(input: &RunInput) -> Vec<RealExample> {
    let chosen = input.content.chosen.as_ref();
    chosen
        .filter(|c| c.settings.pattern.is_some())
        .map_or(&input.worksheet.settings, |c| &c.settings)
        .real_examples
        .iter()
        .filter(|e| e.word.is_none())
        .cloned()
        .collect()
}

/// The one objective of the sheet, written by code from the confirmed rule.
fn objective(ask: &PatternAsk) -> Objective {
    let function = ask.function.trim_end_matches(['.', ' ']);
    // 「Say what …」 reads on after 「to」; 「I」 and names keep their capital.
    let mut chars = function.chars();
    let function = match (chars.next(), chars.next()) {
        (Some(a), Some(b)) if a.is_uppercase() && b.is_lowercase() => {
            format!("{}{}", a.to_lowercase(), &function[a.len_utf8()..])
        }
        _ => function.to_string(),
    };
    let function = function.strip_prefix("to ").unwrap_or(&function);
    let line = format!("I can use \"{}\" to {function}.", ask.form);
    Objective {
        id: OBJECTIVE_ID.to_string(),
        kind: ObjectiveType::Language,
        text: line.clone(),
        student_facing_en: line,
        origin: Origin::Ai,
        sop_id: None,
    }
}

fn facts(run: &Run, ask: &PatternAsk, picked: Vec<RealExample>) -> PatternFacts {
    let article = run
        .input
        .worksheet
        .material
        .paragraphs
        .iter()
        .flat_map(|p| {
            whole_sentences(&p.text)
                .into_iter()
                .map(|text| ArticleSentence {
                    text,
                    paragraph_id: p.id.clone(),
                })
        })
        .collect();
    PatternFacts {
        ask: ask.clone(),
        fixed: fixed_words(&ask.pattern),
        article,
        picked,
        level_cap: level_cap(&run.request),
    }
}

/// The one call. `Err`: (outcome, call, reason).
type Called = Result<(CleanPattern, i64), (&'static str, Option<i64>, String)>;

async fn call(run: &Run, job_id: i64, facts: &PatternFacts) -> AppResult<Called> {
    let ask = &facts.ask;
    let fixed: Vec<String> = facts.fixed.iter().map(|s| s.join(" / ")).collect();
    let approach = match ask.approach {
        PatternApproach::Discover => "自己找規則（學生看完例句自己寫規則，最後一頁才看到規則）",
        PatternApproach::RuleFirst => "先看規則再練習",
    };
    let vars = HashMap::from([
        ("school_track", track_label(&run.input.track).to_string()),
        ("class_profile", run.class_profile_var()),
        ("teacher_notes_for_ai", run.notes_for_ai(true)),
        ("passage_numbered", run.input.worksheet.material.marked()),
        ("pattern", ask.pattern.clone()),
        (
            "rule",
            format!(
                "形式：{}\n意思：{}\n用法：{}",
                ask.form, ask.meaning, ask.function
            ),
        ),
        ("fixed_words", crate::text::or_none(&fixed.join("、"))),
        (
            "textbook_examples",
            crate::text::or_none(&ask.examples.join("\n")),
        ),
        ("approach", approach.to_string()),
    ]);
    let step_call = StepCall {
        vars,
        schema: schema(),
        fake_context: json!({
            "task": KEY,
            "pattern": ask.pattern,
            "fixed": facts.fixed,
            "textbook": ask.examples,
            "sentences": facts.article.iter().map(|a| &a.text).collect::<Vec<_>>(),
            "run_no": run.run_no,
        }),
        supplied_material_id: None,
        max_tokens: MAX_TOKENS,
    };
    let lex = run.lexicon.as_deref();
    let result = run_step(run, &PATTERN, job_id, step_call, |raw: &RawPatternSheet| {
        evaluate(raw, facts, lex)
    })
    .await?;
    Ok(match result {
        StepResult::Shown {
            interaction_id,
            output,
        } => Ok((output, interaction_id)),
        StepResult::Failed {
            outcome,
            interaction_id,
            reason,
        } => Err((outcome, interaction_id, reason)),
    })
}

fn memo_of(clean: &CleanPattern) -> PatternMemo {
    PatternMemo {
        names: clean.names.clone(),
        examples: clean.examples.clone(),
        contrast: clean.contrast.clone(),
        contrast_point: clean.contrast_point.clone(),
    }
}

// ---------------------------------------------------------------- a whole generation

/// The progress and the work of the 句型學習單 of run `run_no`.
pub(super) async fn begin_generation(
    state: &AppState,
    input: RunInput,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let job_id = ids[&JobStep::Pattern];
    let step = Step::new(JobStep::Pattern.as_str(), L_PATTERN);
    let tracker = open_progress(state, worksheet_id, run_no, [step]).await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let mut run = Run::new(&state2, input, run_no, Some(job_id), progress).await?;
        // No arrangement of the class: the steps are fixed.
        run.class_design = None;
        generate(&run, job_id).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
}

async fn generate(run: &Run, job_id: i64) -> AppResult<()> {
    let ask = run
        .input
        .worksheet
        .settings
        .pattern
        .clone()
        .ok_or_else(|| AppError::bad_request(MSG_NEED_PATTERN))?;
    let picks: Vec<RealExample> = run
        .input
        .worksheet
        .settings
        .real_examples
        .iter()
        .filter(|e| e.word.is_none())
        .cloned()
        .collect();
    let facts = facts(run, &ask, picks.clone());
    let called = call(run, job_id, &facts).await?;
    let context = run.context(&[("句型", ask.pattern.clone())]);
    let mut notices = Vec::new();
    let clean = match called {
        Ok((clean, interaction_id)) => {
            run.progress.done(JobStep::Pattern.as_str()).await;
            run.record_outcome(job_id, "shown", None, Some(interaction_id), &context)
                .await?;
            clean
        }
        Err((outcome, interaction_id, reason)) => {
            let message = format!(
                "Manna 這次沒有產生成功（{reason}）。例句、引導問題和規則先由程式排好，其他部分可以按各區的「重新產生」。"
            );
            notices.push(message.clone());
            run.progress.fail(JobStep::Pattern.as_str(), &message).await;
            run.record_outcome(job_id, outcome, Some(&message), interaction_id, &context)
                .await?;
            without_model(&facts)
        }
    };
    let memo = memo_of(&clean);
    let sheet = PatternSheet {
        ask: &ask,
        memo: &memo,
        clean: &clean,
        paragraphs: &run.input.worksheet.material.paragraphs,
        picks: &picks,
    };
    let blocks = sheet.blocks(OBJECTIVE_ID);
    notices.extend(sheet.notices());
    let chosen = Chosen {
        settings: Settings {
            output: Output::Pattern,
            pattern: Some(ask.clone()),
            real_examples: picks.clone(),
            levels: vec![Level::Standard],
            ..Settings::default()
        },
        auto: Vec::new(),
        item_budget: blocks.iter().map(|b| b.items.len()).sum(),
        reasons: Vec::new(),
        pattern_memo: Some(memo),
    };
    let log = json!({ "approach": ask.approach, "examples": ask.examples.len() });
    let assembled = Assembled {
        chosen,
        objective: objective(&ask),
        blocks,
        vocabulary_at_end: false,
        notices,
    };
    fixed_sheet::save(run, assembled, log).await
}

// ---------------------------------------------------------------- one block again

/// The progress and the work of making one step of a 句型學習單 again.
pub(super) async fn begin_block(
    state: &AppState,
    input: RunInput,
    block: Block,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let job_id = ids[&JobStep::Pattern];
    let step = Step::new(JobStep::Pattern.as_str(), L_PATTERN);
    let tracker = open_progress(state, worksheet_id, run_no, [step]).await;
    let state2 = state.clone();
    let progress = tracker.clone();
    let work = async move {
        let mut run = Run::new(&state2, input, run_no, Some(job_id), progress).await?;
        run.class_design = None;
        regenerate(&run, job_id, &block).await
    };
    drive(how, state, worksheet_id, run_no, tracker, work).await;
}

/// The names of both, each once.
fn with_names(mut names: Vec<String>, more: &[String]) -> Vec<String> {
    for n in more {
        if !names.iter().any(|x| x.eq_ignore_ascii_case(n)) {
            names.push(n.clone());
        }
    }
    names
}

/// Whether `block` tells the rule to a student who has not reached it.
fn tells(ask: &PatternAsk, memo: &PatternMemo, block: &Block) -> bool {
    block.pattern_step.is_some_and(PatternStep::before_rule)
        && LeakRule::of_sheet(ask, memo)
            .is_some_and(|rule| student_texts(block).into_iter().any(|t| rule.gives_away(t)))
}

/// A step made again that comes to nothing keeps the old block.
async fn regenerate(run: &Run, job_id: i64, old: &Block) -> AppResult<()> {
    let (Some(step), Some(ask)) = (old.pattern_step, sheet_ask(&run.input).cloned()) else {
        return Err(AppError::Internal(anyhow::anyhow!("not a pattern block")));
    };
    let mut memo = run
        .input
        .content
        .chosen
        .as_ref()
        .and_then(|c| c.pattern_memo.clone())
        .unwrap_or_default();
    let old_memo = memo.clone();
    let picks = sheet_picks(&run.input);
    let by_code = matches!(
        step,
        PatternStep::Read | PatternStep::Rule | PatternStep::Share
    );
    let mut clean = CleanPattern::default();
    let mut interaction_id = None;
    let mut failure: Option<(&'static str, Option<i64>, String)> = None;
    if !by_code {
        match call(run, job_id, &facts(run, &ask, picks.clone())).await? {
            Ok((got, id)) => {
                clean = got;
                interaction_id = Some(id);
            }
            Err(e) => failure = Some(e),
        }
    }
    if failure.is_none() && !by_code {
        memo.names = with_names(memo.names, &clean.names);
        if step == PatternStep::Look {
            memo.examples = clean.examples.clone();
            // Without a new contrast the old one stays, on both pages.
            if !clean.contrast.is_empty() {
                memo.contrast = clean.contrast.clone();
                memo.contrast_point = clean.contrast_point.clone();
            }
        }
    }
    let nothing = match step {
        PatternStep::Look => clean.examples.is_empty(),
        PatternStep::Find => clean.questions.is_empty(),
        PatternStep::Check => clean.checks.is_empty(),
        PatternStep::Practice => clean.practice.is_empty(),
        PatternStep::Use => clean.about_text.is_none() && clean.about_me.is_none(),
        PatternStep::Read | PatternStep::Rule | PatternStep::Share => false,
    };
    let sheet = PatternSheet {
        ask: &ask,
        memo: &memo,
        clean: &clean,
        paragraphs: &run.input.worksheet.material.paragraphs,
        picks: &picks,
    };
    let block = (failure.is_none() && !nothing)
        .then(|| sheet.block(step))
        .filter(|b| !tells(&ask, &memo, b));
    let context = run.context(&[("句型", ask.pattern.clone())]);
    let Some(mut block) = block else {
        let (outcome, id, reason) =
            failure.unwrap_or(("blocked", interaction_id, "沒有可以用的內容".to_string()));
        let message = format!("這一區沒有重新產生成功（{reason}），原本的內容沒有改。");
        run.progress.fail(JobStep::Pattern.as_str(), &message).await;
        run.record_outcome(job_id, outcome, Some(&message), id, &context)
            .await?;
        return Ok(());
    };
    run.progress.done(JobStep::Pattern.as_str()).await;
    run.record_outcome(job_id, "shown", None, interaction_id, &context)
        .await?;
    fixed_sheet::put_back(
        run,
        old,
        &mut block,
        interaction_id,
        Vec::new(),
        "rebuild_pattern_step",
        move |next: &mut Content, previous: &Block, block: &mut Block| {
            // The look block's note says why its new contrast differs.
            if block.pattern_step != Some(PatternStep::Look) {
                block.teacher_notes = previous.teacher_notes.clone();
            }
            follow_contrast(&mut next.blocks, &old_memo, &memo);
            if let Some(chosen) = &mut next.chosen {
                chosen.pattern_memo = Some(memo);
            }
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_objective_is_the_confirmed_rule() {
        let ask = PatternAsk {
            form: "so + adj. + that".to_string(),
            function: "To say what happens.".to_string(),
            ..PatternAsk::default()
        };
        assert_eq!(
            objective(&ask).student_facing_en,
            "I can use \"so + adj. + that\" to say what happens."
        );
    }
}
