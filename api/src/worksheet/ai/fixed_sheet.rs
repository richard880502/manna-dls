//! What the pipelines of the fixed-step sheets (單字學習單, 句型學習單) do the same way: the one
//! objective, the prompt variables every call has, saving the assembled sheet, putting one block
//! made again back in its place, and keeping the old one when nothing came of it.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::{Failed, Run};
use crate::ai::pipeline::AiContextItem;
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::lesson_text::ObjectiveType;
use crate::teaching_context::track_label;
use crate::worksheet::store::{self, VersionSource};
use crate::worksheet::{Block, Chosen, Content, Level, Objective, Origin};

/// The id of the one objective of the sheet.
pub(super) const OBJECTIVE_ID: &str = "o1";

/// The one objective of the sheet, written by code: `line` for the teacher and the students.
pub(super) fn objective(line: String) -> Objective {
    Objective {
        id: OBJECTIVE_ID.to_string(),
        kind: ObjectiveType::Language,
        text: line.clone(),
        student_facing_en: line,
        origin: Origin::Ai,
        sop_id: None,
    }
}

/// The prompt variables every call of these sheets has.
pub(super) fn base_vars(run: &Run) -> HashMap<&'static str, String> {
    HashMap::from([
        ("school_track", track_label(&run.input.track).to_string()),
        ("class_profile", run.class_profile_var()),
        ("teacher_notes_for_ai", run.notes_for_ai(true)),
        ("passage_numbered", run.input.worksheet.material.marked()),
    ])
}

/// A sheet put together in code.
pub(super) struct Assembled {
    pub(super) chosen: Chosen,
    pub(super) objective: Objective,
    pub(super) blocks: Vec<Block>,
    pub(super) vocabulary_at_end: bool,
    pub(super) notices: Vec<String>,
}

/// Saves the assembled sheet as a new version, like the other pipelines' `save_generated`, but
/// without what rewrites their sheets (share frames in turns, repeated steps, pictures): these
/// steps are fixed. `log` is added to what `worksheet_generated` records.
pub(super) async fn save(run: &Run, sheet: Assembled, log: Value) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    let latest = store::latest(db, ws.id).await?;
    let output = sheet.chosen.settings.output;
    let count = sheet.blocks.len();
    let mut content = Content {
        objectives: vec![sheet.objective],
        show_objectives: true,
        blocks: sheet.blocks,
        levels: vec![Level::Standard],
        student_order: latest.content.student_order,
        vocabulary_at_end: sheet.vocabulary_at_end,
        vocabulary_language: latest.content.vocabulary_language,
        chosen: Some(sheet.chosen),
        differentiated_from: None,
        notices: sheet.notices,
        class_design: None,
    };
    content.normalise().map_err(|e| {
        AppError::Internal(anyhow::anyhow!(
            "generated worksheet failed validation: {e}"
        ))
    })?;
    let saved = store::save(db, ws.id, &content, None, &VersionSource::Generate).await?;
    store::set_generated(db, ws.id).await?;
    super::notify_ready(run, "worksheet_ready").await;
    let mut entry = json!({
        "worksheet_id": ws.id, "run_no": run.run_no, "version_no": saved.version_no,
        "blocks": count, "levels": [Level::Standard], "output": output,
    });
    if let (Some(entry), Value::Object(log)) = (entry.as_object_mut(), log) {
        entry.extend(log);
    }
    log_usage(db, ws.teacher_id, "worksheet_generated", entry).await?;
    Ok(())
}

/// Puts the new block in the old one's place, in every version the worksheet has. `adjust` sees
/// the content about to be saved, the block as it was and the new one. `action` names the edit
/// of a block made by code alone.
#[allow(clippy::too_many_arguments)]
pub(super) async fn put_back(
    run: &Run,
    old: &Block,
    block: &mut Block,
    interaction_id: Option<i64>,
    notices: Vec<String>,
    action: &'static str,
    adjust: impl FnOnce(&mut Content, &Block, &mut Block),
) -> AppResult<()> {
    let db = run.db();
    let ws = &run.input.worksheet;
    let mut tx = db.begin().await?;
    let mut next: Content = store::lock_latest(&mut tx, ws.id).await?.content;
    let Some(previous) = next.blocks.iter().find(|b| b.id == old.id).cloned() else {
        return Ok(());
    };
    block.id = previous.id.clone();
    block.enabled = previous.enabled;
    block.title = previous.title.clone();
    block.objective_ids = previous.objective_ids.clone();
    // A 差異化學習單 has the new block in all its versions, with the same questions.
    let levels = if next.levels.is_empty() {
        vec![Level::Standard]
    } else {
        next.levels.clone()
    };
    for (i, item) in block.items.iter_mut().enumerate() {
        item.id = format!("{}-r{}i{}", old.id, run.run_no, i + 1);
        item.levels = levels.clone();
    }
    for (i, s) in block.scaffolds.iter_mut().enumerate() {
        s.id = format!("{}-r{}s{}", old.id, run.run_no, i + 1);
        s.levels = levels.clone();
    }
    adjust(&mut next, &previous, block);
    if let Some(slot) = next.blocks.iter_mut().find(|b| b.id == old.id) {
        *slot = block.clone();
    }
    let block_ids = vec![old.id.clone()];
    next.notices.extend(notices);
    next.notices.dedup();
    next.normalise().map_err(|e| {
        AppError::Internal(anyhow::anyhow!("regenerated block failed validation: {e}"))
    })?;
    let source = match interaction_id {
        Some(interaction_id) => VersionSource::Regenerate {
            interaction_id,
            block_ids,
        },
        // Made by code alone: there is no call to name.
        None => VersionSource::Edit {
            action: Some(action),
            block_ids: Some(block_ids),
        },
    };
    let saved = store::save_in_tx(&mut tx, ws.id, &next, None, &source).await?;
    store::push_history(&mut *tx, ws.id, &previous, interaction_id).await?;
    tx.commit().await?;
    log_usage(
        db,
        ws.teacher_id,
        "worksheet_block_regenerated",
        json!({
            "worksheet_id": ws.id, "block_id": old.id, "kind": old.kind,
            "run_no": run.run_no, "version_no": saved.version_no,
        }),
    )
    .await?;
    Ok(())
}

/// A block made again that came to nothing: the old one stays, and the teacher is told why.
/// Without a `failure` the call (`interaction_id`) delivered nothing usable.
pub(super) async fn keep_old(
    run: &Run,
    job_id: i64,
    key: &str,
    failure: Option<Failed>,
    interaction_id: Option<i64>,
    context: &[AiContextItem],
) -> AppResult<()> {
    let Failed {
        outcome,
        interaction_id,
        reason,
    } = failure.unwrap_or_else(|| Failed {
        outcome: "blocked",
        interaction_id,
        reason: "沒有可以用的內容".to_string(),
    });
    let message = format!("這一區沒有重新產生成功（{reason}），原本的內容沒有改。");
    run.progress.fail(key, &message).await;
    run.record_outcome(job_id, outcome, Some(&message), interaction_id, context)
        .await?;
    Ok(())
}
