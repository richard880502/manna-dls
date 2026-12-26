//! The generation of a 單字學習單 (#642): one job (step `words`) with a call per four words, one
//! for the pairs of phrases ([`super::vocab_phrases`]) and, when 加選活動 were chosen, one more
//! for all of them. The sheet is assembled in code
//! ([`crate::worksheet::assemble::vocab_sheet`]), so it lists exactly the teacher's words
//! however the calls go. 重新產生 of one block makes that step again.

use futures_util::stream::{self, StreamExt, TryStreamExt};
use serde_json::json;

use super::candidates::whole_sentences;
use super::fixed_sheet::{self, Assembled, OBJECTIVE_ID};
use super::{
    begin, run_step, vocab_phrases, Failed, JobStep, Opened, Run, RunInput, StepCall, StepInfo,
    StepResult,
};
use crate::error::{AppError, AppResult};
use crate::progress::Step;
use crate::vocabulary;
use crate::worksheet::assemble::vocab_extras::{
    extras_notices, failed_notice, no_topic_notice, without_topic,
};
use crate::worksheet::assemble::vocab_phrases::WordPhrases;
use crate::worksheet::assemble::vocab_sheet::{quoted, step_name, SheetWordData, VocabSheet};
use crate::worksheet::checks::vocab_sheet::{
    evaluate_extras, evaluate_words, extras_schema, find_form, words_schema, CleanExtras,
    CleanWord, RawExtras, RawWords, WordFacts,
};
use crate::worksheet::exam_read::{self, answered_by, is_whole, whole_stem, ExamRead, Filled};
use crate::worksheet::key_vocab::listed_pos_of;
use crate::worksheet::material::Material;
use crate::worksheet::{
    Block, Chosen, Content, ExampleKind, Level, Objective, Output, Settings, WordExtra, WordStep,
    MSG_NEED_WORDS,
};
use crate::AppState;

pub(super) const KEY_WORDS: &str = "vocab_sheet_words";
pub(super) const KEY_EXTRAS: &str = "vocab_sheet_extras";
/// The progress step of the extras.
pub(super) const PROGRESS_EXTRAS: &str = "word_extras";
pub const L_WORDS: &str = "準備每個字的練習";
pub const L_EXTRAS: &str = "加上你選的活動";

/// Words per call, and calls at a time.
const CHUNK: usize = 4;
const MAX_PARALLEL: usize = 3;
const WORDS_MAX_TOKENS: u32 = 4000;
/// For up to 30 words; every word more adds its synonyms and its place in a group.
const EXTRAS_MAX_TOKENS: u32 = 2500;
const EXTRAS_WORDS: usize = 30;
const EXTRAS_WORD_TOKENS: u32 = 60;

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
    fixed_sheet::objective(line)
}

/// An exam paper is read with its vocabulary questions as sentences; the saved material stays
/// as it is.
async fn read_exam(run: &mut Run) -> AppResult<ExamRead> {
    let ws = &run.input.worksheet;
    let read = exam_read::read(&run.state, ws.teacher_id, Some(ws.id), &ws.material).await?;
    let Some(read) = read else {
        return Ok(ExamRead::default());
    };
    run.input.worksheet.material = read.material.clone();
    run.paragraphs = read
        .material
        .paragraphs
        .iter()
        .map(|p| p.text.clone())
        .collect();
    run.passage = run.paragraphs.join("\n");
    Ok(read)
}

/// What the teacher should look at before printing a sheet made from an exam paper.
fn exam_notices(read: &ExamRead, facts: &[&WordFacts]) -> Vec<String> {
    let mut out = Vec::new();
    let judged: Vec<String> = facts
        .iter()
        .filter(|f| {
            let own = f.real.is_none().then_some(f.sentence.as_ref()).flatten();
            own.is_some_and(|s| read.filled.iter().any(|q| q.sentence == *s))
        })
        .map(|f| f.word.clone())
        .collect();
    if !judged.is_empty() {
        out.push(format!(
            "{}的句子取自教材的詞彙題，空格裡的答案由 AI 判斷，請看過再印。",
            quoted(&judged)
        ));
    }
    if read.unsolved > 0 {
        out.push(format!(
            "教材裡有 {} 題詞彙題沒有判斷出正解，沒有拿來當句子。",
            read.unsolved
        ));
    }
    out
}

/// The sentence of the article a word is taught with, and its paragraph: the vocabulary question
/// it answers, else the first sentence that has it.
fn sentence_of(material: &Material, filled: &[Filled], word: &str) -> Option<(String, String)> {
    if let Some(q) = answered_by(filled, word) {
        return Some((q.sentence.clone(), q.paragraph_id.clone()));
    }
    material.paragraphs.iter().find_map(|p| {
        let sentence = whole_sentences(&p.text)
            .into_iter()
            .find(|s| is_whole(s) && find_form(s, word).is_some())?;
        let stem = whole_stem(filled, &p.id, &sentence).map(str::to_string);
        Some((stem.unwrap_or(sentence), p.id.clone()))
    })
}

/// What the code knows of each word: its level in the 大考中心 list and the article's sentence.
fn facts(run: &Run, filled: &[Filled]) -> Vec<WordFacts> {
    let material = &run.input.worksheet.material;
    let lex = run.lexicon.as_deref();
    run.input
        .worksheet
        .settings
        .words
        .iter()
        .map(|word| {
            let found = sentence_of(material, filled, word);
            let lower = word.to_lowercase();
            // Without it in the article, a picked sentence with the word itself.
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

/// The words of one call, and by name the sheet's others: none of `taught` may be a clue.
fn word_list(facts: &[WordFacts], taught: &[String]) -> String {
    let others: Vec<&str> = taught
        .iter()
        .map(String::as_str)
        .filter(|t| !facts.iter().any(|f| f.word == *t))
        .collect();
    let others = (!others.is_empty()).then(|| {
        format!(
            "（這份學習單其他要教的字，這次不用寫，也不要當 clue_word 或 other_words：{}）",
            others.join(", ")
        )
    });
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
                .map(|s| match f.real.as_ref().map(|r| r.source) {
                    Some(source) if source.is_corpus() => format!("真實例句：{s}"),
                    Some(_) => format!("歷屆試題裡的句子：{s}"),
                    None => format!("文章裡的句子：{s}"),
                })
                .unwrap_or_else(|| "文章裡沒有這個字，請寫 context_sentence。".to_string());
            format!("- {}{level}\n  {sentence}", f.word)
        })
        .chain(others)
        .collect::<Vec<_>>()
        .join("\n")
}

struct Words {
    data: Vec<SheetWordData>,
    /// The interaction of the first call that delivered.
    interaction_id: Option<i64>,
    /// The words of the calls that delivered nothing, and why the first one did.
    failed: Vec<String>,
    failure: Option<Failed>,
}

/// Call A for every word, four words a call.
async fn call_words(run: &Run, job_id: i64, filled: &[Filled]) -> AppResult<Words> {
    let all = facts(run, filled);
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
                let mut vars = fixed_sheet::base_vars(run);
                vars.insert("word_list", word_list(&chunk, taught));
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
            Ok((output, interaction_id)) => {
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
            Err(failed) => {
                out.failure.get_or_insert(failed);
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

/// The edited word table is the context the teacher reads when adding or remaking an activity.
pub(super) fn review_data(run: &Run, filled: &[Filled]) -> Vec<SheetWordData> {
    let mut data = bare_words(run, filled);
    for w in &mut data {
        if let Some(v) = run
            .input
            .content
            .blocks
            .iter()
            .flat_map(|b| &b.vocabulary)
            .find(|v| v.word.eq_ignore_ascii_case(&w.facts.word) && !v.context.trim().is_empty())
        {
            w.facts.sentence = Some(v.context.clone());
        }
    }
    data
}

fn extra_words(data: &[SheetWordData]) -> String {
    data.iter()
        .map(|w| {
            let facts = &w.facts;
            let level = facts
                .level
                .map(|l| format!("（大考中心第 {l} 級）"))
                .unwrap_or_default();
            let sentence = facts
                .sentence
                .as_deref()
                .map(|s| crate::text::clip_chars(s, 399))
                .unwrap_or_default();
            format!("- {}{level} {sentence}", facts.word)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Call B: the chosen extras, one call for all words. `family`: the words' families, which no
/// synonym may be.
// #687 · meta-models/Muse-Glimmer-1.5-30B · Resolve reviewed examples locally, even in a mixed request.
pub(super) async fn call_extras(
    run: &Run,
    job_id: i64,
    extras: &[WordExtra],
    family: &[String],
    data: &[SheetWordData],
) -> AppResult<Result<(CleanExtras, Option<i64>), Failed>> {
    let has_literal = extras.contains(&WordExtra::Literal);
    let mut local = CleanExtras::default();
    if has_literal {
        local.literal = crate::worksheet::examples::literal::prepare(
            run.db(),
            &run.input.worksheet.settings.words,
        )
        .await?;
    }
    let model_extras: Vec<WordExtra> = extras
        .iter()
        .copied()
        .filter(|e| *e != WordExtra::Literal)
        .collect();
    if model_extras.is_empty() {
        return Ok(Ok((local, None)));
    }
    match call_model_extras(run, job_id, &model_extras, family, data).await? {
        Ok((mut got, id)) => {
            got.literal = local.literal;
            Ok(Ok((got, Some(id))))
        }
        Err(failed) if has_literal => {
            // The local pairs stand; missing_extras reports the model extras.
            Ok(Ok((local, failed.interaction_id)))
        }
        Err(failed) => Ok(Err(failed)),
    }
}

async fn call_model_extras(
    run: &Run,
    job_id: i64,
    extras: &[WordExtra],
    family: &[String],
    data: &[SheetWordData],
) -> AppResult<StepResult<CleanExtras>> {
    let words = run.input.worksheet.settings.words.clone();
    let mut forms = words.clone();
    forms.extend_from_slice(family);
    let chosen: Vec<&str> = extras.iter().map(|e| e.label()).collect();
    let mut vars = fixed_sheet::base_vars(run);
    vars.insert(
        "word_list",
        if extras.contains(&WordExtra::Synonyms) {
            extra_words(data)
        } else {
            words.join(", ")
        },
    );
    vars.insert("extras", chosen.join("、"));
    // Glosses for each suggestion need room even when several activities share the call.
    let review_tokens = if extras.contains(&WordExtra::Synonyms) {
        100 * words.len() as u32
    } else {
        0
    };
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
        max_tokens: EXTRAS_MAX_TOKENS
            + review_tokens
            + EXTRAS_WORD_TOKENS * words.len().saturating_sub(EXTRAS_WORDS) as u32,
    };
    run_step(run, &EXTRAS, job_id, call, |raw: &RawExtras| {
        evaluate_extras(raw, &words, &forms, extras)
    })
    .await
}

fn family_of(data: &[SheetWordData]) -> Vec<String> {
    data.iter()
        .filter_map(|w| w.clean.as_ref())
        .flat_map(|c| c.family.iter().map(|(m, _)| m.clone()))
        .collect()
}

/// The extras chosen that came to nothing. Words without a common topic have no map, which is
/// no failure.
fn missing_extras(extras: &[WordExtra], got: &CleanExtras) -> Vec<WordExtra> {
    extras
        .iter()
        .copied()
        .filter(|e| match e {
            WordExtra::Synonyms => got.synonyms.is_none(),
            WordExtra::Sorting => got.sorting.is_none(),
            WordExtra::MindMap => got.mind_map.is_none() && !got.no_topic,
            WordExtra::RelationMap => got.relation_map.is_none() && !got.no_topic,
            WordExtra::Literal => false,
        })
        .collect()
}

/// The words the family questions of the sheet offer, which no synonym may be.
pub(super) fn sheet_family(run: &Run) -> Vec<String> {
    run.input
        .content
        .blocks
        .iter()
        .filter(|b| b.word_step == Some(WordStep::Family))
        .flat_map(|b| b.items.iter().flat_map(|i| i.options.clone()))
        .collect()
}

/// The words with what the code knows of them, without a call.
pub(super) fn bare_words(run: &Run, filled: &[Filled]) -> Vec<SheetWordData> {
    facts(run, filled)
        .into_iter()
        .map(|facts| SheetWordData { facts, clean: None })
        .collect()
}

/// Work on one step of the sheet keeps to the words it was made with, and to their picks.
pub(super) fn keep_sheet_words(input: &mut RunInput) {
    if let Some(c) = &input.content.chosen {
        if !c.settings.words.is_empty() {
            input.worksheet.settings.real_examples = c.settings.real_examples.clone();
        }
    }
    input.worksheet.settings.words = sheet_words(input).to_vec();
}

// ---------------------------------------------------------------- a whole generation

/// The progress and the work of the 單字學習單.
pub(super) async fn begin_generation(state: &AppState, input: RunInput, opened: Opened) {
    let job_id = opened.ids[&JobStep::Words];
    let extras = !input.worksheet.settings.word_extras.is_empty();
    let steps = [
        Some(Step::new(JobStep::Words.as_str(), L_WORDS)),
        extras.then(|| Step::new(PROGRESS_EXTRAS, L_EXTRAS)),
    ];
    let steps = steps.into_iter().flatten();
    begin(state, input, opened, steps, move |mut run, _| async move {
        // No arrangement of the class: the steps are fixed.
        run.class_design = None;
        let exam = read_exam(&mut run).await?;
        generate(&run, job_id, &exam).await
    })
    .await;
}

async fn generate(run: &Run, job_id: i64, exam: &ExamRead) -> AppResult<()> {
    let settings = run.input.worksheet.settings.clone();
    let extra_list = settings.word_extras.clone();
    let words = call_words(run, job_id, &exam.filled).await?;
    let taught: Vec<&WordFacts> = words.data.iter().map(|w| &w.facts).collect();
    let mut notices = exam_notices(exam, &taught);
    let mut extras = CleanExtras::default();
    let family = family_of(&words.data);
    let (phrases, added) = tokio::try_join!(
        async {
            // No call came through: neither would the one the phrases need.
            if words.interaction_id.is_none() {
                return Ok(WordPhrases::default());
            }
            vocab_phrases::find(run, job_id, &words.data, &exam.filled).await
        },
        async {
            if extra_list.is_empty() {
                return Ok(None);
            }
            let added = call_extras(run, job_id, &extra_list, &family, &words.data).await?;
            Ok(Some(added))
        }
    )?;
    if let Some(added) = added {
        match added {
            Ok((got, _)) => {
                let failed: Vec<String> = missing_extras(&extra_list, &got)
                    .into_iter()
                    .map(failed_notice)
                    .collect();
                if failed.is_empty() {
                    run.progress.done(PROGRESS_EXTRAS).await;
                } else {
                    run.progress.fail(PROGRESS_EXTRAS, &failed.concat()).await;
                }
                notices.extend(failed);
                let unrelated = without_topic(&extra_list, &got);
                notices.extend(unrelated.into_iter().map(no_topic_notice));
                notices.extend(extras_notices(&got));
                extras = got;
            }
            Err(Failed { reason, .. }) => {
                let message =
                    format!("加選的活動沒有產生成功（{reason}），可以在「加選活動」再加一次。");
                run.progress.fail(PROGRESS_EXTRAS, &message).await;
                notices.extend(extra_list.iter().copied().map(failed_notice));
            }
        }
    }

    let sheet = VocabSheet {
        words: &words.data,
        extras: &extras,
        phrases: &phrases,
        seed: run.input.worksheet.id,
        lex: run.lexicon.as_deref(),
        picks: &settings.real_examples,
    };
    let blocks = sheet.blocks(&extra_list, OBJECTIVE_ID);
    notices.extend(sheet.notices());
    notices.extend(phrases.notices());

    let context = run.context(&[("單字", settings.words.join(", "))]);
    match &words.failure {
        Some(Failed {
            outcome,
            interaction_id,
            reason,
        }) => {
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
    opened: Opened,
) {
    let job_id = opened.ids[&JobStep::Words];
    keep_sheet_words(&mut input);
    let step = if block.word_step.and_then(extra_of).is_some() {
        Step::new(PROGRESS_EXTRAS, L_EXTRAS)
    } else {
        Step::new(JobStep::Words.as_str(), L_WORDS)
    };
    begin(state, input, opened, [step], move |mut run, _| async move {
        run.class_design = None;
        // The steps the code writes by itself need no sentence.
        let fixed = matches!(
            block.word_step,
            Some(
                WordStep::Rate
                    | WordStep::Exams
                    | WordStep::Share
                    | WordStep::RateAgain
                    | WordStep::Literal
            )
        );
        let exam = if fixed {
            ExamRead::default()
        } else {
            read_exam(&mut run).await?
        };
        regenerate(&run, job_id, &block, &exam.filled).await
    })
    .await;
}

/// The 加選活動 a step is, if it is one.
fn extra_of(step: WordStep) -> Option<WordExtra> {
    WordExtra::ALL.into_iter().find(|e| e.step() == step)
}

/// A step made again that comes to nothing keeps the old block.
async fn regenerate(run: &Run, job_id: i64, old: &Block, filled: &[Filled]) -> AppResult<()> {
    let Some(step) = old.word_step else {
        return Err(AppError::Internal(anyhow::anyhow!(
            "not a vocabulary block"
        )));
    };
    let mut extras = CleanExtras::default();
    let mut phrases = WordPhrases::default();
    let mut interaction_id = None;
    let mut failure = None;
    let mut notices = Vec::new();
    let data = match step {
        WordStep::Rate | WordStep::Exams | WordStep::Share | WordStep::RateAgain => {
            bare_words(run, filled)
        }
        WordStep::Synonyms
        | WordStep::Sorting
        | WordStep::MindMap
        | WordStep::RelationMap
        | WordStep::Literal => {
            let extra: Vec<WordExtra> = extra_of(step).into_iter().collect();
            let data = review_data(run, filled);
            match call_extras(run, job_id, &extra, &sheet_family(run), &data).await? {
                Ok((got, id)) if got.no_topic => {
                    failure = Some(Failed {
                        outcome: "blocked",
                        interaction_id: id,
                        reason: "這些字沒有共同的主題".to_string(),
                    });
                }
                Ok((got, id)) if step == WordStep::Literal && got.literal.pairs.is_empty() => {
                    failure = Some(Failed {
                        outcome: "blocked",
                        interaction_id: id,
                        reason: got
                            .literal
                            .notice()
                            .unwrap_or_else(|| "沒有產生成功".to_string()),
                    });
                }
                Ok((got, id)) => {
                    notices.extend(extras_notices(&got));
                    extras = got;
                    interaction_id = id;
                }
                Err(e) => failure = Some(e),
            }
            data
        }
        WordStep::Guess | WordStep::Family | WordStep::Chunks | WordStep::Write => {
            let words = call_words(run, job_id, filled).await?;
            interaction_id = words.interaction_id;
            if let Some(failed) = words.failure {
                if interaction_id.is_none() {
                    failure = Some(failed);
                } else {
                    notices.push(format!(
                        "{}的練習沒有產生成功（{}）。",
                        quoted(&words.failed),
                        failed.reason
                    ));
                }
            }
            if step == WordStep::Chunks && failure.is_none() {
                phrases = vocab_phrases::find(run, job_id, &words.data, filled).await?;
                notices.extend(phrases.notices());
            }
            words.data
        }
    };
    let sheet = VocabSheet {
        words: &data,
        extras: &extras,
        phrases: &phrases,
        seed: run.input.worksheet.id,
        lex: run.lexicon.as_deref(),
        picks: &run.input.worksheet.settings.real_examples,
    };
    let key = match extra_of(step) {
        Some(_) => PROGRESS_EXTRAS,
        None => JobStep::Words.as_str(),
    };
    let context = run.context(&[("單字", run.input.worksheet.settings.words.join(", "))]);
    let block = failure.is_none().then(|| sheet.block(step)).flatten();
    let Some(mut block) = block else {
        return fixed_sheet::keep_old(run, job_id, key, failure, interaction_id, &context).await;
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
    // These notes say which sentences are not the article's: the new ones are right.
    if !matches!(block.word_step, Some(WordStep::Guess | WordStep::Chunks)) {
        block.teacher_notes = previous.teacher_notes.clone();
    }
    // A mind map from when it was called a concept map gets its name with its new words.
    if block.word_step == Some(WordStep::MindMap) {
        let old = step_name(WordStep::RelationMap);
        if let Some(part) = block.title.strip_suffix(old) {
            block.title = format!("{part}{}", step_name(WordStep::MindMap));
        }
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
