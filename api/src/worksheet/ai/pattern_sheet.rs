//! The generation of a 句型學習單 (#642): one job (step `pattern`) with one call. The sheet is
//! assembled in code ([`crate::worksheet::assemble::pattern_sheet`]), so it is made also when
//! the call delivers nothing. 重新產生 of one block makes that step again.

use serde_json::json;

use super::candidates::whole_sentences;
use super::fixed_sheet::{self, Assembled, OBJECTIVE_ID};
use super::{
    begin, run_step, Failed, JobStep, Opened, Run, RunInput, StepCall, StepInfo, StepResult,
};
use crate::error::{AppError, AppResult};
use crate::progress::Step;
use crate::worksheet::assemble::pattern_sheet::{follow_contrast, PatternSheet};
use crate::worksheet::checks::pattern_leak::{student_texts, LeakRule};
use crate::worksheet::checks::pattern_rule::{as_sentence, use_sentence};
use crate::worksheet::checks::pattern_sheet::{
    evaluate, level_cap, schema, without_model, ArticleSentence, CleanPattern, PatternFacts,
    RawPatternSheet,
};
use crate::worksheet::checks::pattern_words::fixed_words;
use crate::worksheet::{
    Block, Chosen, Content, Level, Objective, Output, PatternApproach, PatternAsk, PatternMemo,
    PatternStep, RealExample, Settings, MSG_NEED_PATTERN,
};
use crate::AppState;

pub(super) const KEY: &str = "pattern_sheet";
pub const L_PATTERN: &str = "準備句型的例句和練習";
const MAX_TOKENS: u32 = 5000;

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

/// The picks of the sheet: those it was made with, like its pattern.
fn sheet_picks(input: &RunInput) -> Vec<RealExample> {
    let chosen = input.content.chosen.as_ref();
    picks_of(
        chosen
            .filter(|c| c.settings.pattern.is_some())
            .map_or(&input.worksheet.settings, |c| &c.settings),
    )
}

/// The picked examples of `settings` that belong to no word.
fn picks_of(settings: &Settings) -> Vec<RealExample> {
    let picks = settings.real_examples.iter();
    picks.filter(|e| e.word.is_none()).cloned().collect()
}

/// How a rule's 「when we use it」 begins when what follows can follow 「I can use it to」.
const USED_TO: [&str; 5] = [
    "We use this pattern to ",
    "We use this pattern when we want to ",
    "We use this pattern when you want to ",
    "We use it to ",
    "This pattern is used to ",
];

/// The one objective of the sheet, written by code from the confirmed rule.
fn objective(ask: &PatternAsk) -> Objective {
    let sentences = whole_sentences(&use_sentence(&ask.function));
    let used_to = sentences
        .first()
        .and_then(|s| USED_TO.iter().find_map(|start| s.strip_prefix(start)));
    let what = used_to.map_or("in my own sentences".to_string(), |what| {
        format!("to {what}")
    });
    let line = format!("I can use \"{}\" {what}", ask.pattern);
    fixed_sheet::objective(as_sentence(&line))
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
        shows_wrong: None,
        also_options: run.class_memory.activity_options,
    }
}

/// The one call.
async fn call(run: &Run, job_id: i64, facts: &PatternFacts) -> AppResult<StepResult<CleanPattern>> {
    let ask = &facts.ask;
    let fixed: Vec<String> = facts.fixed.iter().map(|s| s.join(" / ")).collect();
    let approach = match ask.approach {
        PatternApproach::Discover => "自己找規則（學生看完例句自己寫規則，最後一頁才看到規則）",
        PatternApproach::RuleFirst => "先看規則再練習",
    };
    let mut vars = fixed_sheet::base_vars(run);
    vars.extend([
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
    run_step(run, &PATTERN, job_id, step_call, |raw: &RawPatternSheet| {
        evaluate(raw, facts, lex)
    })
    .await
}

fn memo_of(clean: &CleanPattern) -> PatternMemo {
    PatternMemo {
        names: clean.names.clone(),
        examples: clean.examples.clone(),
        contrast: clean.contrast.clone(),
        contrast_point: clean.contrast_point.clone(),
        contrast_from: clean.contrast_from.clone(),
    }
}

// ---------------------------------------------------------------- a whole generation

/// The progress and the work of the 句型學習單, or of making its step `block` again.
pub(super) async fn begin_sheet(
    state: &AppState,
    input: RunInput,
    block: Option<Block>,
    opened: Opened,
) {
    let job_id = opened.ids[&JobStep::Pattern];
    let step = Step::new(JobStep::Pattern.as_str(), L_PATTERN);
    begin(state, input, opened, [step], move |mut run, _| async move {
        // No arrangement of the class: the steps are fixed.
        run.class_design = None;
        match &block {
            Some(block) => regenerate(&run, job_id, block).await,
            None => generate(&run, job_id).await,
        }
    })
    .await;
}

async fn generate(run: &Run, job_id: i64) -> AppResult<()> {
    let ask = run
        .input
        .worksheet
        .settings
        .pattern
        .clone()
        .ok_or_else(|| AppError::bad_request(MSG_NEED_PATTERN))?;
    let picks = picks_of(&run.input.worksheet.settings);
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
        Err(Failed {
            outcome,
            interaction_id,
            reason,
        }) => {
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
        material: &run.input.worksheet.material,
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
    let mut failure = None;
    if !by_code {
        let mut facts = facts(run, &ask, picks.clone());
        // The guiding questions ask about the last sentence the sheet has.
        facts.shows_wrong = (step == PatternStep::Find).then_some(memo.contrast_from.is_some());
        match call(run, job_id, &facts).await? {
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
                memo.contrast_from = clean.contrast_from.clone();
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
        material: &run.input.worksheet.material,
        picks: &picks,
    };
    let block = (failure.is_none() && !nothing)
        .then(|| sheet.block(step))
        .filter(|b| !tells(&ask, &memo, b));
    let context = run.context(&[("句型", ask.pattern.clone())]);
    let Some(mut block) = block else {
        let key = JobStep::Pattern.as_str();
        return fixed_sheet::keep_old(run, job_id, key, failure, interaction_id, &context).await;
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
            // The look block's note says what is wrong in its new last sentence.
            if block.pattern_step == Some(PatternStep::Look) {
                follow_contrast(&mut next.blocks, &old_memo, &memo);
            } else {
                block.teacher_notes = previous.teacher_notes.clone();
            }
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
        for (function, objective_line) in [
            ("To say what happens.", "to say what happens."),
            ("compare two amounts", "to compare two amounts."),
            (
                "We use this pattern to say why. It is common in news.",
                "to say why.",
            ),
            (
                "We use this pattern when we want to say why.",
                "to say why.",
            ),
            (
                "We use this pattern when we are not sure.",
                "in my own sentences.",
            ),
            ("比較兩件事", "in my own sentences."),
        ] {
            let ask = PatternAsk {
                pattern: "so + adj. + that".to_string(),
                form: "Use \"so\" before an adjective.".to_string(),
                function: function.to_string(),
                ..PatternAsk::default()
            };
            assert_eq!(
                objective(&ask).student_facing_en,
                format!("I can use \"so + adj. + that\" {objective_line}")
            );
        }
    }
}
