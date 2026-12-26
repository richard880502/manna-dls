//! 「加選活動」 of a finished 單字學習單 (#687): makes only the activities asked for, with the
//! words the sheet was made with, and puts each in its place. One job, like a block made again;
//! its `block_id` says what is being added, so a run the queue replays knows it too.

use serde_json::json;

use super::vocab_sheet::{call_extras, keep_sheet_words, sheet_family, L_EXTRAS, PROGRESS_EXTRAS};
use super::{begin, fixed_sheet, Failed, JobStep, Opened, Run, RunInput};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::progress::Step;
use crate::worksheet::assemble::vocab_extras::{
    extras_notices, failed_notice, no_topic_notice, place_activity, reletter, without_topic,
};
use crate::worksheet::assemble::vocab_sheet::VocabSheet;
use crate::worksheet::store::{self, VersionSource};
use crate::worksheet::{Block, Content, WordExtra};
use crate::AppState;

pub const MSG_NOT_WORD_SHEET: &str = "只有單字學習單可以加選活動。";
pub const MSG_NONE_CHOSEN: &str = "請先勾選要加的活動。";
pub const MSG_ALREADY_THERE: &str = "你選的活動已經在學習單上了。";
pub const MSG_RUN_OPEN: &str = "學習單正在產生，等它做完再加活動。";

const MARK: &str = "add:";

/// The `block_id` of the job that adds these activities; no block has such an id.
pub(super) fn job_mark(extras: &[WordExtra]) -> String {
    let ids: Vec<String> = extras
        .iter()
        .filter_map(|e| Some(json!(e).as_str()?.to_string()))
        .collect();
    format!("{MARK}{}", ids.join(","))
}

/// The activities a job adds; `None` for the id of a block.
pub(super) fn marked(block_id: &str) -> Option<Vec<WordExtra>> {
    let ids = block_id.strip_prefix(MARK)?;
    Some(
        ids.split(',')
            .filter_map(|id| serde_json::from_value(json!(id)).ok())
            .collect(),
    )
}

/// The activities to make: those asked for that the sheet does not have (a part switched off
/// is still on it).
pub(super) fn wanted(content: &Content, extras: &[WordExtra]) -> AppResult<Vec<WordExtra>> {
    if content.blocks.iter().all(|b| b.word_step.is_none()) {
        return Err(AppError::bad_request(MSG_NOT_WORD_SHEET));
    }
    if extras.is_empty() {
        return Err(AppError::bad_request(MSG_NONE_CHOSEN));
    }
    let left: Vec<WordExtra> = crate::worksheet::normalise_extras(extras)
        .into_iter()
        .filter(|e| !on_sheet(content, *e))
        .collect();
    if left.is_empty() {
        return Err(AppError::bad_request(MSG_ALREADY_THERE));
    }
    Ok(left)
}

fn on_sheet(content: &Content, extra: WordExtra) -> bool {
    content
        .blocks
        .iter()
        .any(|b| b.word_step == Some(extra.step()))
}

/// The progress and the work of adding `extras`.
pub(super) async fn begin_add(
    state: &AppState,
    mut input: RunInput,
    extras: Vec<WordExtra>,
    opened: Opened,
) {
    let job_id = opened.ids[&JobStep::Words];
    keep_sheet_words(&mut input);
    let steps = [Step::new(PROGRESS_EXTRAS, L_EXTRAS)];
    begin(state, input, opened, steps, move |mut run, _| async move {
        run.class_design = None;
        add(&run, job_id, &extras).await
    })
    .await;
}

async fn add(run: &Run, job_id: i64, extras: &[WordExtra]) -> AppResult<()> {
    let words = &run.input.worksheet.settings.words;
    let context = run.context(&[("單字", words.join(", "))]);
    let family = sheet_family(run);
    let data = super::vocab_sheet::review_data(run, &[]);
    let (got, interaction_id) = match call_extras(run, job_id, extras, &family, &data).await? {
        Ok(made) => made,
        Err(Failed {
            outcome,
            interaction_id,
            reason,
        }) => {
            let message = format!("活動沒有加上去（{reason}），學習單沒有改。");
            run.progress.fail(PROGRESS_EXTRAS, &message).await;
            return Ok(run
                .record_outcome(job_id, outcome, Some(&message), interaction_id, &context)
                .await?);
        }
    };
    let sheet = VocabSheet {
        words: &data,
        extras: &got,
        phrases: &Default::default(),
        seed: run.input.worksheet.id,
        lex: run.lexicon.as_deref(),
        picks: &[],
    };
    let unrelated = without_topic(extras, &got);
    let mut blocks = Vec::new();
    let mut missing = Vec::new();
    for extra in extras {
        match sheet.block(extra.step()) {
            Some(block) => blocks.push((*extra, block)),
            None if unrelated.contains(extra) => missing.push(no_topic_notice(*extra)),
            // Literal with no matches is reported through extras_notices, not a
            // generic failure.
            None if *extra == WordExtra::Literal => {}
            None => missing.push(failed_notice(*extra)),
        }
    }
    if blocks.is_empty() {
        let mut all_missing = missing;
        all_missing.extend(extras_notices(&got));
        let message = all_missing.concat();
        run.progress.fail(PROGRESS_EXTRAS, &message).await;
        return Ok(run
            .record_outcome(job_id, "blocked", Some(&message), interaction_id, &context)
            .await?);
    }
    run.progress.done(PROGRESS_EXTRAS).await;
    run.record_outcome(job_id, "shown", None, interaction_id, &context)
        .await?;
    let mut notices = missing;
    notices.extend(extras_notices(&got));
    put_in(run, blocks, interaction_id, notices).await
}

/// Puts the new parts into the worksheet as it is now, in one version; every other part stays
/// as the teacher has it, but for the letter of its title.
async fn put_in(
    run: &Run,
    blocks: Vec<(WordExtra, Block)>,
    interaction_id: Option<i64>,
    notices: Vec<String>,
) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    let mut tx = db.begin().await?;
    let mut next = store::lock_latest(&mut tx, ws.id).await?.content;
    // A 差異化學習單 has the new part in all its versions, as every part made again.
    let levels = next.printed_levels();
    let objectives = next
        .blocks
        .iter()
        .find(|b| b.word_step.is_some())
        .map_or_else(
            || vec![fixed_sheet::OBJECTIVE_ID.to_string()],
            |b| b.objective_ids.clone(),
        );
    let mut added = Vec::new();
    let mut block_ids = Vec::new();
    for (extra, mut block) in blocks {
        // Back on the sheet meanwhile (a version restored).
        if on_sheet(&next, extra) {
            continue;
        }
        // Its own id each time: one taken off and added again does not go on with the old one's
        // history.
        block.id = format!("{}-r{}", block.id, run.run_no);
        block.objective_ids = objectives.clone();
        for (i, item) in block.items.iter_mut().enumerate() {
            item.id = format!("{}-i{}", block.id, i + 1);
            item.levels = levels.clone();
        }
        for (i, s) in block.scaffolds.iter_mut().enumerate() {
            s.id = format!("{}-s{}", block.id, i + 1);
            s.levels = levels.clone();
        }
        block_ids.push(block.id.clone());
        added.push(extra);
        place_activity(&mut next.blocks, block);
    }
    if added.is_empty() {
        return Ok(());
    }
    reletter(&mut next.blocks);
    if let Some(chosen) = &mut next.chosen {
        let all = [chosen.settings.word_extras.as_slice(), &added].concat();
        chosen.settings.word_extras = crate::worksheet::normalise_extras(&all);
    }
    // What was said when one of these came to nothing is over.
    let over: Vec<String> = added
        .iter()
        .flat_map(|e| [failed_notice(*e), no_topic_notice(*e)])
        .collect();
    next.notices.retain(|n| !over.contains(n));
    for n in notices {
        if !next.notices.contains(&n) {
            next.notices.push(n);
        }
    }
    store::normalise_own(&mut next, "added activities")?;
    let source = VersionSource::AddActivities {
        interaction_id,
        block_ids: block_ids.clone(),
    };
    let saved = store::save_in_tx(&mut tx, ws.id, &next, None, &source).await?;
    // The whole sheet made again has them too.
    store::add_word_extras(&mut tx, ws.id, &added).await?;
    tx.commit().await?;
    log_usage(
        db,
        ws.teacher_id,
        "worksheet_activities_added",
        json!({
            "worksheet_id": ws.id, "block_ids": block_ids, "word_extras": added,
            "run_no": run.run_no, "version_no": saved.version_no,
        }),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_job_says_what_it_adds() {
        let extras = [WordExtra::Sorting, WordExtra::RelationMap];
        let mark = job_mark(&extras);
        assert_eq!(mark, "add:sorting,relation_map");
        assert_eq!(marked(&mark), Some(extras.to_vec()));
        assert_eq!(marked("vs-sorting"), None);
    }
}
