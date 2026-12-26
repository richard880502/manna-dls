//! 「差異化學習單」 (#632): the run that adds the 基礎版 and 進階版 to a finished worksheet and
//! saves them as a new version of it. One job (`differentiate`); one model call per chunk of at
//! most [`df::CHUNK_QUESTIONS`] questions, in order. The 一般版 is never changed, a question is
//! never dropped, and a teacher's edits made while the model was writing are kept.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use super::{
    adapt, begin, check_material, close, expire_stale, jobs as run_jobs, notify_ready, run_step,
    start as start_run, Failed, JobStep, Opened, Pipeline, Planned, Run, RunInput, StepCall,
    StepInfo, L_VERSIONS,
};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::progress::Step;
use crate::text::{clip_chars, or_blank, or_none};
use crate::worksheet::assemble::{printed_option, project};
use crate::worksheet::checks::pattern_leak::{before_rule, LeakRule};
use crate::worksheet::checks::pattern_words::{self, Slot};
use crate::worksheet::checks::{evaluate_differentiate, DiffQuestion, Differentiated, Fallback};
use crate::worksheet::differentiate::{self as df, RawDifferentiated};
use crate::worksheet::{
    store, Audience, Block, Content, Item, Level, PatternStep, RealExample, WordStep,
};
use crate::AppState;

pub const MSG_NOT_MADE: &str = "先把一般版做好，再做差異化學習單。";
pub const MSG_NO_QUESTION: &str =
    "這份學習單還沒有題目。請先在任一區塊按「加一題」寫好題目，再做差異化學習單。";
pub const MSG_BUSY: &str = "學習單正在產生，等它做完再做差異化學習單。";

const STEP: StepInfo = StepInfo {
    key: df::KEY,
    scaffold: df::SCAFFOLD,
    schema_name: df::KEY,
    phase: "正在寫基礎版和進階版",
    repair_phase: "有題目沒有通過檢查，正在修正",
    progress: JobStep::Versions.as_str(),
    retry_note: true,
};

/// 「差異化學習單」 on a worksheet: refuses what cannot be differentiated, else opens the run.
pub async fn start(state: &AppState, input: RunInput) -> AppResult<()> {
    let ws = &input.worksheet;
    adapt::ensure_not_adapting(&state.db, ws.id).await?;
    expire_stale(state, &[ws.id]).await?;
    if run_jobs::has_open(&state.db, ws.id).await? {
        return Err(AppError::Conflict(MSG_BUSY.to_string()));
    }
    if !ws.generated {
        return Err(AppError::Conflict(MSG_NOT_MADE.to_string()));
    }
    check_material(&state.db, ws).await?;
    if numbers(&df::standard_only(&input.content)).is_empty() {
        return Err(AppError::Conflict(MSG_NO_QUESTION.to_string()));
    }
    if !start_run(state, input, Planned::Generation(Pipeline::Versions)).await? {
        return Err(AppError::Conflict(MSG_BUSY.to_string()));
    }
    Ok(())
}

pub(super) async fn begin_versions(state: &AppState, input: RunInput, opened: Opened) {
    let steps = [Step::new(JobStep::Versions.as_str(), L_VERSIONS)];
    begin(state, input, opened, steps, |run, ids| async move {
        generate(&run, ids[&JobStep::Versions], false).await
    })
    .await;
}

/// question id → its number on the 一般版's sheet, for the questions it prints.
fn numbers(standard: &Content) -> HashMap<String, usize> {
    project("", standard, Level::Standard, Audience::Teacher)
        .blocks
        .iter()
        .flat_map(|b| b.items.iter().map(|i| (i.id.clone(), i.no)))
        .collect()
}

/// The questions of each call: at most [`df::CHUNK_QUESTIONS`], in order, a block kept whole
/// when it fits.
fn chunks<'a>(
    standard: &'a Content,
    printed: &HashMap<String, usize>,
) -> Vec<Vec<(&'a Block, &'a Item)>> {
    let mut out: Vec<Vec<(&Block, &Item)>> = vec![Vec::new()];
    // The fixed-step sheets' steps that are the same in every version are not sent.
    let differs = |b: &&Block| b.enabled && !b.same_in_all_versions();
    // Nor are the real sentences and exam questions the teacher picked.
    let picks: &[RealExample] = standard
        .chosen
        .as_ref()
        .map_or(&[], |c| &c.settings.real_examples);
    for b in standard.blocks.iter().filter(differs) {
        let items: Vec<(&Block, &Item)> = b
            .items
            .iter()
            .filter(|i| printed.contains_key(&i.id))
            .filter(|i| !picks.iter().any(|p| p.quoted_by(i)) && !b.matches_phrases(i))
            .map(|i| (b, i))
            .collect();
        for piece in items.chunks(df::CHUNK_QUESTIONS) {
            let room = out.last().map_or(0, |c| df::CHUNK_QUESTIONS - c.len());
            if piece.len() > room {
                out.push(Vec::new());
            }
            if let Some(last) = out.last_mut() {
                last.extend_from_slice(piece);
            }
        }
    }
    out.retain(|c| !c.is_empty());
    out
}

/// Whether a question asks for a sentence of the student's own (#689).
fn own_sentence(block: &Block, item: &Item) -> bool {
    block.word_step == Some(WordStep::Write)
        || block.pattern_step == Some(PatternStep::Use)
        || df::asks_own_sentence(&item.prompt)
}

/// The fixed words of the pattern a 句型學習單 teaches; none on any other sheet.
fn pattern_of(standard: &Content) -> Vec<Slot> {
    let chosen = standard.chosen.as_ref();
    chosen
        .and_then(|c| c.settings.pattern.as_ref())
        .map(|ask| pattern_words::fixed_words(&ask.pattern))
        .unwrap_or_default()
}

/// `pattern`: [`pattern_of`] the sheet.
fn question_of(block: &Block, item: &Item, pattern: &[Slot]) -> DiffQuestion {
    let tier = item.tier(Level::Standard);
    let mut answer = tier.map_or(item.answer.trim(), |t| t.answer.trim());
    if answer.is_empty() {
        answer = item.answer.trim();
    }
    DiffQuestion {
        id: item.id.clone(),
        block: block.id.clone(),
        format: item.format().map(String::from).unwrap_or_default(),
        prompt: item.prompt.trim().to_string(),
        options: if crate::worksheet::uses_choices(item.format().map(String::from).as_deref()) {
            item.options.clone()
        } else {
            Vec::new()
        },
        answer: answer.to_string(),
        has_hint: !item.hint.trim().is_empty(),
        has_frame: !item.frame.trim().is_empty(),
        own_sentence: own_sentence(block, item),
        targets: if block.word_step.is_some() {
            df::quoted_words(&item.prompt)
        } else {
            Vec::new()
        },
        pattern: block.pattern_step.map(|_| pattern.to_vec()),
    }
}

fn question_text(q: &DiffQuestion, item: &Item) -> String {
    let mut text = format!("id {}（{}", q.id, or_blank(&q.format));
    if let Some(bloom) = item.bloom {
        text.push_str(&format!("，{}", bloom.label()));
    }
    if q.own_sentence {
        text.push_str("，學生自己造句");
    }
    text.push_str(&format!("）\n  題目：{}", clip_chars(&q.prompt, 600)));
    if !q.options.is_empty() {
        let options: Vec<String> = q
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| printed_option(&clip_chars(o, 200), i))
            .collect();
        text.push_str(&format!("\n  選項：{}", options.join(" ")));
    }
    if item.format() == Some(crate::worksheet::AnswerFormat::Table) {
        let table = item.table_or_default();
        let headings: Vec<&str> = table
            .columns
            .iter()
            .chain(&table.row_labels)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        text.push_str(&format!("\n  表格標題：{}", or_blank(&headings.join("、"))));
    }
    text.push_str(&format!(
        "\n  參考答案：{}\n  一般版的提示：{}\n  一般版的句型：{}",
        or_none(&clip_chars(&q.answer, 400)),
        or_none(&clip_chars(item.hint.trim(), 300)),
        or_none(&clip_chars(item.frame.trim(), 600)),
    ));
    text
}

/// The words the 語言目標 name. None on a 句型學習單: its objective is the rule, whose words
/// would reach the students as a word bank before they found it.
fn objective_words(run: &Run, standard: &Content) -> Vec<String> {
    if standard.blocks.iter().any(|b| b.pattern_step.is_some()) {
        return Vec::new();
    }
    df::objective_words(&standard.objectives, &run.input.worksheet.settings)
}

/// A block with its number of questions: one call may have only some of them. `steps_written`: an
/// earlier call wrote its steps.
fn block_text(b: &Block, count: usize, steps_written: bool) -> String {
    let steps: Vec<&str> = b
        .scaffolds
        .iter()
        .filter(|s| s.kind_type == crate::worksheet::ScaffoldType::Procedural)
        .flat_map(|s| s.steps.iter().map(String::as_str))
        .collect();
    format!(
        "區塊 {}：{}\n  題數：{count}\n  作答指示：{}\n  步驟：{}{}",
        b.id,
        or_blank(b.title.trim()),
        or_none(&clip_chars(b.instructions.trim(), 300)),
        or_none(&clip_chars(&steps.join(" / "), 600)),
        if steps_written {
            "\n  這一區的 steps 已經寫好，這一次不用寫"
        } else {
            ""
        },
    )
}

/// What all the calls of a run made.
#[derive(Default)]
struct Written {
    out: Differentiated,
    /// Questions of the calls that failed.
    unanswered: Vec<String>,
    calls: usize,
    failed: usize,
    interaction_id: Option<i64>,
    /// Why the last failed call failed, and how.
    failure: Option<(&'static str, String)>,
}

async fn write(run: &Run, job_id: i64, standard: &Content) -> AppResult<Written> {
    let printed = numbers(standard);
    let words = objective_words(run, standard);
    let pattern = pattern_of(standard);
    let chunks = chunks(standard, &printed);
    let mut all = Written {
        calls: chunks.len(),
        ..Written::default()
    };
    for (i, chunk) in chunks.iter().enumerate() {
        run.progress
            .count(JobStep::Versions.as_str(), i, chunks.len())
            .await;
        let questions: Vec<DiffQuestion> = chunk
            .iter()
            .map(|(b, item)| question_of(b, item, &pattern))
            .collect();
        let nos: Vec<usize> = questions.iter().map(|q| printed[&q.id]).collect();
        let ids: Vec<String> = questions.iter().map(|q| q.id.clone()).collect();
        let mut blocks: Vec<&Block> = Vec::new();
        for (b, _) in chunk {
            if !blocks.iter().any(|x| x.id == b.id) {
                blocks.push(b);
            }
        }
        let count = |b: &Block| {
            b.items
                .iter()
                .filter(|i| printed.contains_key(&i.id))
                .count()
        };
        // The steps are the block's: the first call that has it writes them.
        let steps_written =
            |b: &Block| all.out.steps.contains_key(&b.id) || all.out.fixed_steps.contains(&b.id);
        let step_blocks: Vec<(String, usize)> = blocks
            .iter()
            .filter(|b| !steps_written(b))
            .map(|b| (b.id.clone(), count(b)))
            .collect();
        let step_ids: Vec<String> = step_blocks.iter().map(|(id, _)| id.clone()).collect();
        let vars: HashMap<&'static str, String> = HashMap::from([
            ("passage_numbered", run.input.worksheet.material.numbered()),
            (
                "objectives",
                crate::objectives::summary_lines(&standard.objectives),
            ),
            ("class_profile", run.class_profile_var()),
            (
                "teacher_request",
                or_none(&crate::cefr::for_prompt(&run.request)),
            ),
            (
                "block_context",
                blocks
                    .iter()
                    .map(|b| block_text(b, count(b), steps_written(b)))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            (
                "questions",
                questions
                    .iter()
                    .zip(chunk)
                    .map(|(q, (_, item))| question_text(q, item))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            ("objective_words", or_none(&words.join(", "))),
        ]);
        let fake_context = json!({
            "task": df::KEY,
            "questions": questions.iter().map(|q| json!({
                "id": q.id, "prompt": q.prompt, "options": q.options,
                "own_sentence": q.own_sentence,
            })).collect::<Vec<Value>>(),
            "blocks": step_ids,
            "run_no": run.run_no,
        });
        let result = run_step(
            run,
            &STEP,
            job_id,
            StepCall {
                vars,
                schema: df::schema(&ids, &step_ids),
                fake_context,
                max_tokens: df::max_tokens(ids.len()),
                supplied_material_id: None,
            },
            |raw: &RawDifferentiated| evaluate_differentiate(raw, &questions, &nos, &step_blocks),
        )
        .await?;
        match result {
            Ok((output, interaction_id)) => {
                all.interaction_id = Some(interaction_id);
                all.out.made.extend(output.made);
                all.out.steps.extend(output.steps);
                all.out.fallbacks.extend(output.fallbacks);
                all.out.fixed_steps.extend(output.fixed_steps);
            }
            Err(Failed {
                outcome,
                interaction_id,
                reason,
            }) => {
                all.failed += 1;
                all.interaction_id = interaction_id.or(all.interaction_id);
                all.failure = Some((outcome, reason));
                all.unanswered.extend(ids);
            }
        }
    }
    Ok(all)
}

/// Both versions of the questions no call answered: the 一般版's words and a generic share frame.
fn unanswered(standard: &Content, ids: &[String]) -> Vec<df::Made> {
    let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
    standard
        .blocks
        .iter()
        .flat_map(|b| b.items.iter().map(move |i| (b, i)))
        .filter(|(_, i)| ids.contains(i.id.as_str()))
        .map(|(b, i)| {
            let tier = |level| df::fallback_tier(level, &i.answer, own_sentence(b, i));
            df::Made {
                id: i.id.clone(),
                basic: tier(Level::Basic),
                advanced: tier(Level::Advanced),
                suggested_start: String::new(),
                suggested_share: String::new(),
            }
        })
        .collect()
}

/// What the teacher reads about everything that fell back, each thing once.
fn notices(standard: &Content, written: &Written) -> Vec<String> {
    let numbers = numbers(standard);
    let no = |id: &str| numbers.get(id).copied().unwrap_or_default();
    let mut list: Vec<(usize, usize, String)> = written
        .out
        .fallbacks
        .iter()
        .map(|(id, level, kind)| {
            let (no, level) = (no(id), level.label());
            let text = match kind {
                Fallback::Missing => {
                    format!("第 {no} 題的基礎版和進階版沒有做好，用字先照一般版。")
                }
                Fallback::Wording => format!("第 {no} 題的{level}用字沒有做好，先照一般版。"),
                Fallback::Choices => format!("第 {no} 題的{level}選項沒有做好，先照一般版。"),
                Fallback::Start => {
                    format!("第 {no} 題的{level}引導問題不夠，請老師補上。")
                }
                Fallback::Share => {
                    format!("第 {no} 題的{level}分享句型沒有做好，先用通用的句型。")
                }
            };
            (no, *kind as usize, text)
        })
        .collect();
    list.sort();
    let mut out: Vec<String> = list.into_iter().map(|(_, _, t)| t).collect();
    if !written.unanswered.is_empty() {
        let mut nos: Vec<usize> = written.unanswered.iter().map(|id| no(id)).collect();
        nos.sort_unstable();
        let nos: Vec<String> = nos.iter().map(usize::to_string).collect();
        out.push(format!(
            "第 {} 題的基礎版和進階版沒有產生成功，用字先照一般版；可以再按一次「差異化學習單」。",
            nos.join("、")
        ));
    }
    for id in &written.out.fixed_steps {
        let title = standard.block(id).map_or("", |b| b.title.trim());
        out.push(format!(
            "「{title}」基礎版和進階版的步驟沒有做好，先用固定的步驟。"
        ));
    }
    out.dedup();
    out
}

/// The content with both versions on the 一般版 of `latest`.
fn assembled(run: &Run, latest: &Content, written: &Written, from: i32) -> Content {
    let standard = df::standard_only(latest);
    let mut made = written.out.made.clone();
    made.extend(unanswered(&standard, &written.unanswered));
    let words = objective_words(run, &standard);
    let notes = notices(&standard, written);
    let mut content = df::with_versions(standard, &made, &written.out.steps, &words, from);
    // What an earlier run said about its versions no longer applies.
    content
        .notices
        .retain(|n| !n.contains("基礎版") && !n.contains("進階版"));
    content.notices.extend(notes);
    keep_rule_hidden(latest, &mut content);
    content
}

/// 自己找規則: what a version added above the rule and would tell it comes off again. The steps
/// there are never sent to the model and their fixed help tells nothing; a block the teacher
/// added may be sent.
fn keep_rule_hidden(before: &Content, content: &mut Content) {
    let Some(rule) = LeakRule::of(before) else {
        return;
    };
    if !rule.adds_leak(before, content) {
        return;
    }
    let early: HashSet<String> = before_rule(content).map(|b| b.id.clone()).collect();
    for b in content.blocks.iter_mut().filter(|b| early.contains(&b.id)) {
        for i in &mut b.items {
            for t in &mut i.tiers {
                let tells = [&t.prompt, &t.share]
                    .into_iter()
                    .chain(&t.options)
                    .chain(&t.support)
                    .chain(&t.word_bank)
                    .chain(&t.start)
                    .any(|text| rule.gives_away(text));
                if tells {
                    *t = crate::worksheet::ItemTier {
                        level: t.level,
                        answer: std::mem::take(&mut t.answer),
                        ..Default::default()
                    };
                }
            }
        }
        b.scaffolds.retain(|s| {
            !s.steps
                .iter()
                .chain([&s.content])
                .any(|text| rule.gives_away(text))
        });
    }
}

/// Writes both versions of the latest 一般版 and saves them as a new version. `generating`: the
/// run also wrote that 一般版, so the bell says the worksheet is ready even when this fails.
pub(super) async fn generate(run: &Run, job_id: i64, generating: bool) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    let made_from = store::latest(db, ws.id).await?;
    let standard = df::standard_only(&made_from.content);
    let written = write(run, job_id, &standard).await?;
    let context = run.context(&[("題數", format!("{} 題", numbers(&standard).len()))]);
    // Nothing was written at all: the run failed and the worksheet stays as it is.
    if written.failed == written.calls {
        let (outcome, reason) = written
            .failure
            .clone()
            .unwrap_or(("error", "沒有題目可以做".to_string()));
        let failed = Failed {
            outcome,
            interaction_id: written.interaction_id,
            reason,
        };
        let key = JobStep::Versions.as_str();
        let _ = close::<()>(run, job_id, key, Err(failed), &context).await?;
        if generating {
            notify_ready(run, "worksheet_differentiated").await;
        }
        return Ok(());
    }
    run.progress
        .count(JobStep::Versions.as_str(), written.calls, written.calls)
        .await;
    run.progress.done(JobStep::Versions.as_str()).await;
    run.record_outcome(job_id, "shown", None, written.interaction_id, &context)
        .await?;

    // Under the worksheet's lock: the teacher's edits since the run started are kept.
    let mut tx = db.begin().await?;
    let latest = store::lock_latest(&mut tx, ws.id).await?;
    let mut content = assembled(run, &latest.content, &written, made_from.version_no);
    store::normalise_own(&mut content, "differentiated worksheet")?;
    let saved = store::save_in_tx(
        &mut tx,
        ws.id,
        &content,
        None,
        &store::VersionSource::Differentiate,
    )
    .await?;
    tx.commit().await?;
    notify_ready(run, "worksheet_differentiated").await;
    log_usage(
        db,
        ws.teacher_id,
        "worksheet_differentiated",
        json!({
            "worksheet_id": ws.id, "run_no": run.run_no, "version_no": saved.version_no,
            "from_version_no": made_from.version_no, "calls": written.calls,
            "failed_calls": written.failed, "fallbacks": written.out.fallbacks.len(),
        }),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_told_the_blocks_questions_and_which_are_own_sentences() {
        let block = |step| Block {
            id: "b1".into(),
            word_step: step,
            ..Block::default()
        };
        let text = block_text(&block(None), 8, false);
        assert!(
            text.contains("題數：8") && !text.contains("已經寫好"),
            "{text}"
        );
        assert!(block_text(&block(None), 8, true).contains("steps 已經寫好"));

        let item = |prompt: &str| Item {
            id: "q1".into(),
            prompt: prompt.into(),
            options: vec!["(A) pay for".into()],
            answer_format: Some("選擇題".into()),
            ..Item::default()
        };
        let word = item("What does \"eventual\" mean here?");
        let q = question_of(&block(Some(WordStep::Guess)), &word, &[]);
        assert!(!q.own_sentence);
        assert_eq!(q.targets, ["eventual"]);
        let text = question_text(&q, &word);
        assert!(text.contains("選項：(A) pay for"), "{text}");
        assert!(!text.contains("學生自己造句"), "{text}");
        assert!(question_of(&block(None), &word, &[]).targets.is_empty());
        assert!(q.pattern.is_none());
        // A step where the students use the pattern knows its fixed words.
        let mut sheet = Content::default();
        assert!(pattern_of(&sheet).is_empty());
        let mut chosen = crate::worksheet::Chosen::default();
        chosen.settings.pattern = Some(crate::worksheet::PatternAsk {
            pattern: "so + adj. + that".into(),
            ..Default::default()
        });
        sheet.chosen = Some(chosen);
        let practice = Block {
            pattern_step: Some(PatternStep::Practice),
            ..Block::default()
        };
        assert_eq!(
            question_of(&practice, &word, &pattern_of(&sheet)).pattern,
            Some(vec![vec!["so".to_string()], vec!["that".to_string()]])
        );

        let q = question_of(
            &block(Some(WordStep::Write)),
            &item("Try \"eventual\"."),
            &[],
        );
        assert!(q.own_sentence);
        let own = item("Write your own sentence with \"eventual\".");
        let q = question_of(&block(None), &own, &[]);
        assert!(q.own_sentence);
        assert!(question_text(&q, &own).contains("學生自己造句"));
    }
}
