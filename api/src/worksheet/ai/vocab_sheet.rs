//! The generation of a 單字學習單 (#642): one job (step `words`) with a call per four words
//! and, when 加選活動 were chosen, one more call for all of them. The sheet is assembled in
//! code ([`crate::worksheet::assemble::vocab_sheet`]), so it lists exactly the teacher's words
//! however the calls go. 重新產生 of one block makes that step again.

use std::collections::HashMap;

use futures_util::stream::{self, StreamExt, TryStreamExt};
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
use crate::vocabulary;
use crate::worksheet::assemble::vocab_sheet::{SheetWordData, VocabSheet};
use crate::worksheet::checks::vocab_sheet::{
    evaluate_extras, evaluate_words, extras_schema, find_form, words_schema, CleanExtras,
    CleanWord, RawExtras, RawWords, WordFacts,
};
use crate::worksheet::key_vocab::listed_pos_of;
use crate::worksheet::{
    Block, Chosen, Content, ExampleKind, Level, Objective, Origin, Output, Settings, WordExtra,
    WordStep, MSG_NEED_WORDS,
};
use crate::AppState;

pub(super) const KEY_WORDS: &str = "vocab_sheet_words";
pub(super) const KEY_EXTRAS: &str = "vocab_sheet_extras";
/// The progress step of the extras.
const PROGRESS_EXTRAS: &str = "word_extras";
pub const L_WORDS: &str = "準備每個字的練習";
pub const L_EXTRAS: &str = "加上你選的活動";

/// Words per call, and calls at a time.
const CHUNK: usize = 4;
const MAX_PARALLEL: usize = 3;
const WORDS_MAX_TOKENS: u32 = 4000;
const EXTRAS_MAX_TOKENS: u32 = 2500;
const OBJECTIVE_ID: &str = "o1";

const WORDS: StepInfo = StepInfo {
    key: KEY_WORDS,
    scaffold: "SC-VOCAB-WORDS",
    schema_name: "vocab_sheet_words",
    phase: "正在為每個字準備練習",
    repair_phase: "有幾個字沒有通過檢查，正在修正",
    progress: JobStep::Words.as_str(),
    retry_note: false,
};
const EXTRAS: StepInfo = StepInfo {
    key: KEY_EXTRAS,
    scaffold: "SC-VOCAB-EXTRAS",
    schema_name: "vocab_sheet_extras",
    phase: "正在加上你選的活動",
    repair_phase: "正在修正加選的活動",
    progress: PROGRESS_EXTRAS,
    retry_note: false,
};

/// 400 when there is nothing to teach.
pub(super) fn check_words(words: &[String]) -> AppResult<()> {
    if words.is_empty() {
        return Err(AppError::bad_request(MSG_NEED_WORDS));
    }
    Ok(())
}

/// The words the sheet teaches: those it was made with. One step made again keeps to them also
/// when the settings have new ones since, so every list on the sheet stays the same.
pub(super) fn sheet_words(input: &RunInput) -> &[String] {
    match &input.content.chosen {
        Some(c) if !c.settings.words.is_empty() => &c.settings.words,
        _ => &input.worksheet.settings.words,
    }
}

/// The one objective of the sheet, written by code.
fn objective(words: &[String]) -> Objective {
    let line = if words.len() > 6 {
        format!("I can explain and use {} words from the text.", words.len())
    } else {
        format!("I can explain and use these words: {}.", words.join(", "))
    };
    Objective {
        id: OBJECTIVE_ID.to_string(),
        kind: ObjectiveType::Language,
        text: line.clone(),
        student_facing_en: line,
        origin: Origin::Ai,
        sop_id: None,
    }
}

/// What the code knows of each word: its level in the 大考中心 list and the article's sentence.
fn facts(run: &Run) -> Vec<WordFacts> {
    let material = &run.input.worksheet.material;
    let lex = run.lexicon.as_deref();
    run.input
        .worksheet
        .settings
        .words
        .iter()
        .map(|word| {
            let found = material.paragraphs.iter().find_map(|p| {
                whole_sentences(&p.text)
                    .into_iter()
                    .find(|s| find_form(s, word).is_some())
                    .map(|s| (s, p.id.clone()))
            });
            let lower = word.to_lowercase();
            // Without it in the article, a picked exam sentence with the word itself.
            let real = found
                .is_none()
                .then(|| {
                    run.input.worksheet.settings.real_examples.iter().find(|e| {
                        e.word
                            .as_ref()
                            .is_some_and(|w| w.eq_ignore_ascii_case(word))
                            && e.kind == ExampleKind::Sentence
                            && !e.blank
                            && find_form(&e.text, word).is_some()
                    })
                })
                .flatten()
                .cloned();
            WordFacts {
                word: word.clone(),
                level: lex.and_then(|l| vocabulary::word_level(l, &lower).level),
                listed_pos: lex.map(|l| listed_pos_of(l, &lower)).unwrap_or_default(),
                paragraph_id: found.as_ref().map(|f| f.1.clone()),
                sentence: found
                    .map(|f| f.0)
                    .or_else(|| real.as_ref().map(|r| r.text.clone())),
                real,
            }
        })
        .collect()
}

fn word_list(facts: &[WordFacts]) -> String {
    facts
        .iter()
        .map(|f| {
            let level = f
                .level
                .map(|l| format!("（大考中心第 {l} 級）"))
                .unwrap_or_default();
            let sentence = f
                .sentence
                .as_ref()
                .map(|s| match f.real {
                    Some(_) => format!("歷屆試題裡的句子：{s}"),
                    None => format!("文章裡的句子：{s}"),
                })
                .unwrap_or_else(|| "文章裡沒有這個字，請寫 context_sentence。".to_string());
            format!("- {}{level}\n  {sentence}", f.word)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn base_vars(run: &Run) -> HashMap<&'static str, String> {
    HashMap::from([
        ("school_track", track_label(&run.input.track).to_string()),
        ("class_profile", run.class_profile_var()),
        ("teacher_notes_for_ai", run.notes_for_ai(true)),
    ])
}

struct Words {
    data: Vec<SheetWordData>,
    /// The interaction of the first call that delivered.
    interaction_id: Option<i64>,
    /// The words of the calls that delivered nothing, and why the first one did.
    failed: Vec<String>,
    failure: Option<(&'static str, Option<i64>, String)>,
}

/// Call A for every word, four words a call.
async fn call_words(run: &Run, job_id: i64) -> AppResult<Words> {
    let all = facts(run);
    let taught: Vec<String> = all.iter().map(|f| f.word.clone()).collect();
    let chunks: Vec<(usize, Vec<WordFacts>)> = all
        .chunks(CHUNK)
        .enumerate()
        .map(|(i, c)| (i * CHUNK, c.to_vec()))
        .collect();
    let results: Vec<(Vec<WordFacts>, StepResult<Vec<CleanWord>>)> = stream::iter(chunks)
        .map(|(first, chunk)| {
            let taught = &taught;
            async move {
                let names: Vec<String> = chunk.iter().map(|f| f.word.clone()).collect();
                let mut vars = base_vars(run);
                vars.insert("passage_numbered", run.input.worksheet.material.marked());
                vars.insert("word_list", word_list(&chunk));
                let fake_context = json!({
                    "task": KEY_WORDS,
                    "words": chunk.iter()
                        .map(|f| json!({ "word": f.word, "sentence": f.sentence }))
                        .collect::<Vec<_>>(),
                    "first": first,
                    "run_no": run.run_no,
                });
                let call = StepCall {
                    vars,
                    schema: words_schema(&names),
                    fake_context,
                    supplied_material_id: None,
                    max_tokens: WORDS_MAX_TOKENS,
                };
                let lex = run.lexicon.as_deref();
                let result = run_step(run, &WORDS, job_id, call, |raw: &RawWords| {
                    evaluate_words(raw, &chunk, taught, &run.paragraphs, lex)
                })
                .await?;
                Ok::<_, AppError>((chunk, result))
            }
        })
        .buffered(MAX_PARALLEL)
        .try_collect()
        .await?;
    let mut out = Words {
        data: Vec::new(),
        interaction_id: None,
        failed: Vec::new(),
        failure: None,
    };
    for (chunk, result) in results {
        match result {
            StepResult::Shown {
                interaction_id,
                output,
            } => {
                out.interaction_id.get_or_insert(interaction_id);
                out.data
                    .extend(
                        chunk
                            .into_iter()
                            .zip(output)
                            .map(|(facts, clean)| SheetWordData {
                                facts,
                                clean: Some(clean),
                            }),
                    );
            }
            StepResult::Failed {
                outcome,
                interaction_id,
                reason,
            } => {
                out.failure.get_or_insert((outcome, interaction_id, reason));
                out.failed.extend(chunk.iter().map(|f| f.word.clone()));
                out.data.extend(
                    chunk
                        .into_iter()
                        .map(|facts| SheetWordData { facts, clean: None }),
                );
            }
        }
    }
    Ok(out)
}

type Extras = Result<(CleanExtras, i64), (&'static str, Option<i64>, String)>;

/// Call B: the chosen extras, one call for all words. `family`: the words' families, which no
/// synonym may be.
async fn call_extras(
    run: &Run,
    job_id: i64,
    extras: &[WordExtra],
    family: &[String],
) -> AppResult<Extras> {
    let words = run.input.worksheet.settings.words.clone();
    let mut forms = words.clone();
    forms.extend_from_slice(family);
    let chosen: Vec<&str> = extras.iter().map(|e| e.label()).collect();
    let mut vars = base_vars(run);
    vars.insert("passage_numbered", run.input.worksheet.material.marked());
    vars.insert("word_list", words.join(", "));
    vars.insert("extras", chosen.join("、"));
    let call = StepCall {
        vars,
        schema: extras_schema(&words, extras),
        fake_context: json!({
            "task": KEY_EXTRAS,
            "words": words,
            "extras": extras,
            "run_no": run.run_no,
        }),
        supplied_material_id: None,
        max_tokens: EXTRAS_MAX_TOKENS,
    };
    let result = run_step(run, &EXTRAS, job_id, call, |raw: &RawExtras| {
        evaluate_extras(raw, &words, &forms, extras)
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

fn family_of(data: &[SheetWordData]) -> Vec<String> {
    data.iter()
        .filter_map(|w| w.clean.as_ref())
        .flat_map(|c| c.family.iter().map(|(m, _)| m.clone()))
        .collect()
}

fn quoted(words: &[String]) -> String {
    words.iter().map(|w| format!("「{w}」")).collect()
}

/// The extras chosen that came to nothing, by name.
fn missing_extras(extras: &[WordExtra], got: &CleanExtras) -> Vec<&'static str> {
    extras
        .iter()
        .filter(|e| match e {
            WordExtra::Synonyms => got.synonyms.is_none(),
            WordExtra::Sorting => got.sorting.is_none(),
            WordExtra::ConceptMap => got.concept_map.is_none(),
        })
        .map(|e| e.label())
        .collect()
}

// ---------------------------------------------------------------- a whole generation

/// The progress and the work of the 單字學習單 of run `run_no`.
pub(super) async fn begin_generation(
    state: &AppState,
    input: RunInput,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let job_id = ids[&JobStep::Words];
    let extras = !input.worksheet.settings.word_extras.is_empty();
    let steps = [
        Some(Step::new(JobStep::Words.as_str(), L_WORDS)),
        extras.then(|| Step::new(PROGRESS_EXTRAS, L_EXTRAS)),
    ];
    let tracker = open_progress(state, worksheet_id, run_no, steps.into_iter().flatten()).await;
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
    let settings = run.input.worksheet.settings.clone();
    let extra_list = settings.word_extras.clone();
    let words = call_words(run, job_id).await?;
    let mut notices = Vec::new();
    let mut extras = CleanExtras::default();
    if !extra_list.is_empty() {
        match call_extras(run, job_id, &extra_list, &family_of(&words.data)).await? {
            Ok((got, _)) => {
                let missing = missing_extras(&extra_list, &got);
                if missing.is_empty() {
                    run.progress.done(PROGRESS_EXTRAS).await;
                } else {
                    let message = format!(
                        "{}沒有產生成功，可以重新產生整份學習單。",
                        missing.join("、")
                    );
                    run.progress.fail(PROGRESS_EXTRAS, &message).await;
                    notices.push(message);
                }
                extras = got;
            }
            Err((_, _, reason)) => {
                let message =
                    format!("加選的活動沒有產生成功（{reason}），可以重新產生整份學習單。");
                run.progress.fail(PROGRESS_EXTRAS, &message).await;
                notices.push(message);
            }
        }
    }

    let sheet = VocabSheet {
        words: &words.data,
        extras: &extras,
        seed: run.input.worksheet.id,
        lex: run.lexicon.as_deref(),
        picks: &settings.real_examples,
    };
    let blocks = sheet.blocks(&extra_list, OBJECTIVE_ID);
    notices.extend(sheet.notices());

    let context = run.context(&[("單字", settings.words.join(", "))]);
    match &words.failure {
        Some((outcome, interaction_id, reason)) => {
            let message = format!(
                "{}的練習沒有產生成功（{reason}）。可以按各區的「重新產生」。",
                quoted(&words.failed)
            );
            notices.insert(0, message.clone());
            run.progress.fail(JobStep::Words.as_str(), &message).await;
            // Some words came out: the run delivered, with the message.
            let (outcome, interaction_id) = match words.interaction_id {
                Some(id) => ("shown", Some(id)),
                None => (*outcome, *interaction_id),
            };
            run.record_outcome(job_id, outcome, Some(&message), interaction_id, &context)
                .await?;
        }
        None => {
            run.progress.done(JobStep::Words.as_str()).await;
            run.record_outcome(job_id, "shown", None, words.interaction_id, &context)
                .await?;
        }
    }
    // Also when calls failed: the sheet is there, with its notices.
    save(run, blocks, notices).await
}

/// Saves the assembled sheet as a new version.
async fn save(run: &Run, blocks: Vec<Block>, notices: Vec<String>) -> AppResult<()> {
    let settings = &run.input.worksheet.settings;
    let chosen = Chosen {
        settings: Settings {
            output: Output::Vocabulary,
            words: settings.words.clone(),
            word_extras: settings.word_extras.clone(),
            real_examples: settings
                .real_examples
                .iter()
                .filter(|e| e.word.is_some())
                .cloned()
                .collect(),
            levels: vec![Level::Standard],
            ..Settings::default()
        },
        auto: Vec::new(),
        item_budget: blocks.iter().map(|b| b.items.len()).sum::<usize>() as _,
        reasons: Vec::new(),
        pattern_memo: None,
    };
    let sheet = Assembled {
        chosen,
        objective: objective(&settings.words),
        blocks,
        vocabulary_at_end: true,
        notices,
    };
    let log = json!({ "words": settings.words.len(), "word_extras": settings.word_extras });
    fixed_sheet::save(run, sheet, log).await
}

// ---------------------------------------------------------------- one block again

/// The progress and the work of making one step of a 單字學習單 again.
pub(super) async fn begin_block(
    state: &AppState,
    mut input: RunInput,
    block: Block,
    run_no: i32,
    ids: HashMap<JobStep, i64>,
    how: Start,
) {
    let worksheet_id = input.worksheet.id;
    let job_id = ids[&JobStep::Words];
    // The picks go with the words the sheet was made with.
    if let Some(c) = &input.content.chosen {
        if !c.settings.words.is_empty() {
            input.worksheet.settings.real_examples = c.settings.real_examples.clone();
        }
    }
    input.worksheet.settings.words = sheet_words(&input).to_vec();
    let extra = matches!(
        block.word_step,
        Some(WordStep::Synonyms | WordStep::Sorting | WordStep::ConceptMap)
    );
    let step = if extra {
        Step::new(PROGRESS_EXTRAS, L_EXTRAS)
    } else {
        Step::new(JobStep::Words.as_str(), L_WORDS)
    };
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

/// A step made again that comes to nothing keeps the old block.
async fn regenerate(run: &Run, job_id: i64, old: &Block) -> AppResult<()> {
    let Some(step) = old.word_step else {
        return Err(AppError::Internal(anyhow::anyhow!(
            "not a vocabulary block"
        )));
    };
    let all = facts(run);
    let bare = || -> Vec<SheetWordData> {
        all.iter()
            .map(|f| SheetWordData {
                facts: f.clone(),
                clean: None,
            })
            .collect()
    };
    let mut extras = CleanExtras::default();
    let mut interaction_id = None;
    let mut failure: Option<(&'static str, Option<i64>, String)> = None;
    let mut notices = Vec::new();
    let data = match step {
        WordStep::Rate | WordStep::Exams | WordStep::Share | WordStep::RateAgain => bare(),
        WordStep::Synonyms | WordStep::Sorting | WordStep::ConceptMap => {
            let extra = match step {
                WordStep::Synonyms => WordExtra::Synonyms,
                WordStep::Sorting => WordExtra::Sorting,
                _ => WordExtra::ConceptMap,
            };
            // The words the family questions offer may not be synonyms either.
            let family: Vec<String> = run
                .input
                .content
                .blocks
                .iter()
                .filter(|b| b.word_step == Some(WordStep::Family))
                .flat_map(|b| b.items.iter().flat_map(|i| i.options.clone()))
                .collect();
            match call_extras(run, job_id, &[extra], &family).await? {
                Ok((got, id)) => {
                    extras = got;
                    interaction_id = Some(id);
                }
                Err(e) => failure = Some(e),
            }
            bare()
        }
        WordStep::Guess | WordStep::Family | WordStep::Chunks | WordStep::Write => {
            let words = call_words(run, job_id).await?;
            interaction_id = words.interaction_id;
            if let Some((outcome, id, reason)) = words.failure {
                if interaction_id.is_none() {
                    failure = Some((outcome, id, reason));
                } else {
                    notices.push(format!(
                        "{}的練習沒有產生成功（{reason}）。",
                        quoted(&words.failed)
                    ));
                }
            }
            words.data
        }
    };
    let sheet = VocabSheet {
        words: &data,
        extras: &extras,
        seed: run.input.worksheet.id,
        lex: run.lexicon.as_deref(),
        picks: &run.input.worksheet.settings.real_examples,
    };
    let key = match step {
        WordStep::Synonyms | WordStep::Sorting | WordStep::ConceptMap => PROGRESS_EXTRAS,
        _ => JobStep::Words.as_str(),
    };
    let context = run.context(&[("單字", run.input.worksheet.settings.words.join(", "))]);
    let block = failure.is_none().then(|| sheet.block(step)).flatten();
    let Some(mut block) = block else {
        let (outcome, id, reason) =
            failure.unwrap_or(("blocked", interaction_id, "沒有可以用的內容".to_string()));
        let message = format!("這一區沒有重新產生成功（{reason}），原本的內容沒有改。");
        run.progress.fail(key, &message).await;
        run.record_outcome(job_id, outcome, Some(&message), id, &context)
            .await?;
        return Ok(());
    };
    run.progress.done(key).await;
    run.record_outcome(job_id, "shown", None, interaction_id, &context)
        .await?;
    if matches!(step, WordStep::Guess) {
        notices.extend(sheet.notices());
    }
    fixed_sheet::put_back(
        run,
        old,
        &mut block,
        interaction_id,
        notices,
        "rebuild_word_step",
        keep_what_was_there,
    )
    .await
}

fn keep_what_was_there(next: &mut Content, previous: &Block, block: &mut Block) {
    // The guess block's notes say which sentences Manna wrote: the new ones are right.
    if block.word_step != Some(WordStep::Guess) {
        block.teacher_notes = previous.teacher_notes.clone();
    }
    // What the new calls left empty keeps what the word table had.
    let table: Vec<_> = next
        .blocks
        .iter()
        .flat_map(|b| b.vocabulary.clone())
        .collect();
    for v in &mut block.vocabulary {
        let Some(was) = table.iter().find(|w| w.word.eq_ignore_ascii_case(&v.word)) else {
            continue;
        };
        if v.definition.is_empty() {
            v.definition = was.definition.clone();
        }
        if v.meaning_zh.is_empty() {
            v.meaning_zh = was.meaning_zh.clone();
        }
    }
}
