//! The phrases of the words of a 單字學習單 (#687): the material's, else the one the bundled
//! corpora have most, and one call that looks for gaps more than one word could fill.

use serde_json::json;

use super::candidates::whole_sentences;
use super::{run_step, JobStep, Run, StepCall, StepInfo};
use crate::error::AppResult;
use crate::worksheet::assemble::vocab_phrases::{WordPhrase, WordPhrases};
use crate::worksheet::assemble::vocab_sheet::SheetWordData;
use crate::worksheet::checks::phrases::{
    evaluate_gaps, gapped, gaps_schema, in_sets, with_one_answer, AlsoFits, Pair, RawGaps,
    MIN_PAIRS,
};
use crate::worksheet::checks::sheet_text::copied_from;
use crate::worksheet::exam_read::{is_whole, whole_stem, Filled};
use crate::worksheet::examples;

const KEY_CHECK: &str = "vocab_sheet_phrase_check";
/// For the shortest list; every gap more adds its number and its words.
const CHECK_TOKENS: u32 = 500;
const CHECK_GAP_TOKENS: u32 = 50;

const CHECK: StepInfo = StepInfo {
    key: KEY_CHECK,
    scaffold: "SC-VOCAB-PHRASES",
    schema_name: "vocab_sheet_phrase_check",
    phase: "正在檢查片語的配對",
    repair_phase: "片語的配對沒有檢查完，正在再看一次",
    progress: JobStep::Words.as_str(),
    retry_note: false,
};

/// The phrase the model copied for a word, with the sentence of the material that has it.
fn of_material(run: &Run, filled: &[Filled], data: &SheetWordData) -> Option<WordPhrase> {
    let copy = data.clean.as_ref()?.collocation.as_ref()?;
    let own = data.facts.sentence.as_ref();
    let sentence = own
        .filter(|s| data.facts.real.is_none() && copied_from(&copy.text, s))
        .cloned()
        .or_else(|| {
            run.input
                .worksheet
                .material
                .paragraphs
                .iter()
                .find_map(|p| {
                    let sentence = whole_sentences(&p.text)
                        .into_iter()
                        .find(|s| is_whole(s) && copied_from(&copy.text, s))?;
                    let stem = whole_stem(filled, &p.id, &sentence).map(str::to_string);
                    Some(stem.unwrap_or(sentence))
                })
        })?;
    Some(WordPhrase {
        word: data.facts.word.clone(),
        form: copy.form.clone(),
        sentence,
        real: None,
    })
}

/// Every word with its phrase, and the sets to match.
pub(super) async fn find(
    run: &Run,
    job_id: i64,
    data: &[SheetWordData],
    filled: &[Filled],
) -> AppResult<WordPhrases> {
    let mut found: Vec<Option<WordPhrase>> =
        data.iter().map(|w| of_material(run, filled, w)).collect();
    let missing: Vec<usize> = (0..data.len()).filter(|&i| found[i].is_none()).collect();
    let words = missing.iter().map(|&i| data[i].facts.word.clone());
    let common = examples::phrases(run.db(), run.lexicon.clone(), words.collect()).await?;
    let mut out = WordPhrases::default();
    for (i, common) in missing.into_iter().zip(common) {
        let word = data[i].facts.word.clone();
        let Some(common) = common else {
            out.without.push(word);
            continue;
        };
        found[i] = Some(WordPhrase {
            word,
            form: common.form,
            sentence: common.example.text.clone(),
            real: Some(common.example),
        });
    }
    out.list = found.into_iter().flatten().collect();
    match_them(run, job_id, &mut out).await?;
    Ok(out)
}

/// The matching sets of the list, without the pairs that have a second right answer.
async fn match_them(run: &Run, job_id: i64, out: &mut WordPhrases) -> AppResult<()> {
    let (words, pairs): (Vec<&str>, Vec<Pair>) = out
        .list
        .iter()
        .filter_map(|p| {
            let (gap, answer) = gapped(&p.form, &p.word)?;
            Some((p.word.as_str(), Pair { gap, answer }))
        })
        .unzip();
    if pairs.len() < MIN_PAIRS {
        return Ok(());
    }
    let ranges = in_sets(pairs.len());
    let sets: Vec<Vec<Pair>> = ranges.iter().map(|r| pairs[r.clone()].to_vec()).collect();
    let Some(judged) = check(run, job_id, &sets).await? else {
        out.unchecked = true;
        return Ok(());
    };
    let known = examples::also_fit(sets.clone()).await?;
    let (mut open, mut matched) = (Vec::new(), Vec::new());
    for (((range, set), judged), known) in ranges.into_iter().zip(sets).zip(judged).zip(known) {
        let also: AlsoFits = judged
            .into_iter()
            .zip(known)
            .map(|(judged, known)| [judged, known].concat())
            .collect();
        let kept = with_one_answer(&also);
        let left = (0..set.len()).filter(|i| !kept.contains(i));
        open.extend(left.map(|i| words[range.start + i].to_string()));
        if kept.len() >= MIN_PAIRS {
            matched.push(kept.into_iter().map(|i| set[i].clone()).collect());
        }
    }
    out.open = open;
    out.sets = matched;
    Ok(())
}

/// The words the model says could stand in each gap; `None` when it did not answer for all.
async fn check(run: &Run, job_id: i64, sets: &[Vec<Pair>]) -> AppResult<Option<Vec<AlsoFits>>> {
    let mut number = 0;
    let mut gaps = Vec::new();
    let list: Vec<String> = (1..)
        .zip(sets)
        .map(|(n, set)| {
            let words: Vec<&str> = set.iter().map(|p| p.answer.as_str()).collect();
            let mut words_in_order = words.clone();
            words_in_order.sort_unstable();
            let lines: Vec<String> = set
                .iter()
                .map(|p| {
                    number += 1;
                    gaps.push(json!({ "number": number, "answer": p.answer, "words": words }));
                    format!("{number}. {}", p.gap)
                })
                .collect();
            format!(
                "第 {n} 組\n可以填的字：{}\n{}",
                words_in_order.join(", "),
                lines.join("\n")
            )
        })
        .collect();
    let call = StepCall {
        vars: [("gap_list", list.join("\n\n"))].into(),
        schema: gaps_schema(sets),
        // The prompt does not have the teacher's request: the tests' markers stand in it.
        fake_context: json!({ "task": KEY_CHECK, "gaps": gaps, "request": run.request }),
        supplied_material_id: None,
        max_tokens: CHECK_TOKENS + CHECK_GAP_TOKENS * number as u32,
    };
    let result = run_step(run, &CHECK, job_id, call, |raw: &RawGaps| {
        evaluate_gaps(raw, sets)
    })
    .await?;
    Ok(result.ok().map(|(also, _)| also))
}
