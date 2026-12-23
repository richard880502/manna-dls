//! Teacher-owned worksheet editing commands, independent of HTTP extraction and views.
use super::{check_template_output, checked_request, library_material};
use crate::ai::decisions::{self, NewDecision};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::materials::store::{
    self as material_store, LinkTarget, MaterialText, MSG_BAD_SELECTION,
};
use crate::materials::PastedMaterial;
use crate::serde_support::double_option;
use crate::validation::max_chars_400;
use crate::worksheet::ai as ws_ai;
use crate::worksheet::exam_sentences;
use crate::worksheet::template::{prefill_settings, store as tpl_store};
use crate::worksheet::{
    auto_filename, auto_title, safe_filename, still_hold, suggest_direct, Brief, Content, Material,
    Settings, SettingsPatch, GEN_OBJECTIVES, MAX_TITLE_CHARS,
};
use crate::worksheet::{images, store, thumbnail, vocab};
use crate::AppState;
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
pub struct SaveWorksheet {
    pub title: Option<String>,
    pub filename: Option<String>,
    /// The fields given replace the current ones (a full `WorksheetSettings` replaces them all).
    pub settings: Option<SettingsPatch>,
    pub brief: Option<Brief>,
    pub content: Option<Content>,
    /// 「教師的要求」; `null` or "" clears it.
    #[serde(default, deserialize_with = "double_option")]
    pub request: Option<Option<String>>,
    /// A template to follow (its current version; the settings are re-derived from it), or
    /// `null` to stop using one (the settings stay).
    #[serde(default, deserialize_with = "double_option")]
    pub template_id: Option<Option<i64>>,
    /// The version the editor last saw. With `content`: when a newer version exists and the
    /// content differs from it, nothing is saved (409, 「請重新載入」). Leaving it out saves as
    /// before (the last save wins).
    pub base_version_no: Option<i32>,
}

pub async fn save(state: &AppState, teacher_id: i64, id: i64, req: SaveWorksheet) -> AppResult<()> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher_id).await?;
    let title = match req.title {
        Some(t) => {
            let t = t.trim().to_string();
            max_chars_400("標題", &t, MAX_TITLE_CHARS)?;
            t
        }
        None => ws.title.clone(),
    };
    let filename = match req.filename {
        Some(f) if f.trim().is_empty() => auto_filename(&ws.material, None),
        Some(f) => safe_filename(&f),
        None => ws.filename.clone(),
    };
    let mut settings = match &req.settings {
        Some(patch) => patch
            .apply(&ws.settings)
            .normalised()
            .map_err(AppError::bad_request)?,
        None => ws.settings.clone(),
    };
    let template = match req.template_id {
        Some(Some(template_id)) => {
            let (row, version_no, content) =
                tpl_store::ready_for_use(db, teacher_id, template_id).await?;
            settings = prefill_settings(&settings, &content);
            Some(Some((row.id, version_no)))
        }
        Some(None) => Some(None),
        None => None,
    };
    let has_template = match template {
        Some(t) => t.is_some(),
        None => ws.template_id.is_some(),
    };
    check_template_output(has_template, &settings)?;
    let pattern_of = |s: &Settings| s.pattern.as_ref().map(|p| p.pattern.clone());
    let pattern = pattern_of(&settings);
    let same_pattern = pattern == pattern_of(&ws.settings);
    // A new pattern leaves the old one's picks behind.
    if !same_pattern
        && req
            .settings
            .as_ref()
            .is_some_and(|p| p.real_examples.is_none())
    {
        settings.real_examples = still_hold(&settings.real_examples, false);
    }
    let known = still_hold(&ws.settings.real_examples, same_pattern);
    exam_sentences::resolve(db, &mut settings.real_examples, &known, pattern.as_deref()).await?;
    let request = match &req.request {
        Some(r) => Some(checked_request(r.as_deref().unwrap_or_default())?),
        None => None,
    };
    if template.is_some() && ws_ai::is_running(state, id).await? {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再換版型。".to_string(),
        ));
    }
    let brief = req.brief.unwrap_or_else(|| ws.brief.clone());
    // The version a 差異化學習單 continues is the server's (#538): a save keeps it as it is.
    brief.validate().map_err(AppError::bad_request)?;
    let mut changed: Vec<&'static str> = Vec::new();
    if req.content.is_some() {
        changed.push("content");
    }
    for (name, differs) in [
        ("title", title != ws.title),
        ("filename", filename != ws.filename),
        ("settings", settings != ws.settings),
        ("brief", brief != ws.brief),
    ] {
        if differs {
            changed.push(name);
        }
    }
    if request.is_some() {
        changed.push("request");
    }
    if template.is_some() {
        changed.push("template");
    }
    let mut content = req.content;
    // G1: new 內容目標／語言目標 in the settings replace the worksheet's objectives from the two
    // fields (on the content sent, or the latest version); objectives given where there were
    // none are shown at the top (T1). Not while Manna is generating: that run keeps its own.
    let objectives_changed = settings.content_objective != ws.settings.content_objective
        || settings.language_objective != ws.settings.language_objective;
    if objectives_changed && !ws_ai::is_running(state, id).await? {
        let had = !ws.settings.teacher_objectives().is_empty();
        if !had
            && !settings.teacher_objectives().is_empty()
            && !has_template
            && !settings.wants(GEN_OBJECTIVES)
        {
            settings.generation.push(GEN_OBJECTIVES.to_string());
            settings = settings.normalised().map_err(AppError::bad_request)?;
        }
        let mut base = match content.take() {
            Some(c) => c,
            None => store::latest(db, id).await?.content,
        };
        base.objectives = crate::objectives::synced(&base.objectives, &settings);
        content = Some(base);
    }
    if let Some(c) = &mut content {
        c.normalise().map_err(AppError::bad_request)?;
        let running = ws_ai::is_running(state, id).await?;
        if running {
            return Err(AppError::Conflict(
                "Manna 正在產生這份學習單，好了之後再改。".to_string(),
            ));
        }
        let lexicon = crate::vocabulary::active(state).await?;
        vocab::relookup_levels(c, lexicon.as_deref());
    }
    // Commit the settings and version together. A field polish uses this same lock, so
    // autosave cannot write the previous objectives after a newer polished version was saved.
    let mut tx = db.begin().await?;
    store::lock(&mut tx, id).await?;
    let current = store::owned(&mut *tx, id, teacher_id).await?;
    if current.settings.content_objective != ws.settings.content_objective
        || current.settings.language_objective != ws.settings.language_objective
    {
        return Err(AppError::Conflict(store::MSG_EDITED_ELSEWHERE.to_string()));
    }
    let version_no = match content {
        Some(c) => Some(
            store::save_in_tx(
                &mut tx,
                id,
                &c,
                req.base_version_no,
                &store::VersionSource::edit(),
            )
            .await?
            .version_no,
        ),
        None => None,
    };
    store::update_fields(&mut *tx, id, &title, &filename, &settings, &brief).await?;
    if let Some(r) = &request {
        store::set_request(&mut *tx, id, r).await?;
    }
    if let Some(t) = template {
        store::set_template(&mut *tx, id, t).await?;
    }
    // A save that changed nothing (the editor's autosave of the same fields) is not a step.
    if !changed.is_empty() {
        log_usage(
            &mut *tx,
            teacher_id,
            "worksheet_saved",
            json!({
                "worksheet_id": id, "changed": changed, "version_no": version_no,
                "template_id": template.map(|t| t.map(|(id, _)| id)),
            }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

pub async fn put_material(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    req: PastedMaterial,
) -> AppResult<()> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher_id).await?;
    req.check(MAX_TITLE_CHARS)?;
    ws_ai::adapt::ensure_not_adapting(db, id).await?;
    let running = ws_ai::is_running(state, id).await?;
    if running {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再換教材。".to_string(),
        ));
    }
    let (material, seq) =
        library_material(db, teacher_id, Some(&ws.material), ws.paragraph_seq, &req).await?;
    if let Some(material_id) = material.source.material_id {
        material_store::link(db, material_id, LinkTarget::Worksheet(id)).await?;
    }
    // What to make (output, Bloom levels, counts, objective) is the teacher's, not a suggestion
    // from the material: it carries over.
    set_material_snapshot(db, &ws, &material, seq).await?;
    log_usage(
        db,
        teacher_id,
        "worksheet_material_changed",
        json!({
            "worksheet_id": id, "material_source": material.source.kind,
            "material_id": material.source.material_id, "paragraphs": material.paragraphs.len(),
        }),
    )
    .await?;
    Ok(())
}

/// Said when the block was changed after the step that would be taken back.
pub const MSG_CHANGED_AFTER_STEP: &str =
    "這一區在採用之後又改過了，沒辦法直接復原到採用前；先把這一區改回採用後的樣子，再按復原。";

pub async fn undo_block(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    block_id: &str,
) -> AppResult<()> {
    let db = &state.db;
    store::owned(db, id, teacher_id).await?;
    let running = ws_ai::is_running(state, id).await?;
    if running {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再復原。".to_string(),
        ));
    }
    let step = store::peek_history(db, id, block_id)
        .await?
        .ok_or_else(|| AppError::Conflict("這個區塊沒有上一版可以復原。".to_string()))?;
    let picture_undo = images::undo::PictureUndo::from_json(step.picture_undo.as_ref());
    if step.after_block.is_some() {
        images::undo::check(db, id, &picture_undo).await?;
    }
    let mut tx = db.begin().await?;
    let latest = crate::worksheet::store::lock_latest(&mut tx, id).await?;
    let mut content = latest.content;
    let Some(pos) = content.blocks.iter().position(|b| b.id == block_id) else {
        return Err(AppError::not_found("找不到這個區塊。"));
    };
    // A 採用 can only be taken back while the block is as it left it.
    if step
        .after_block
        .as_ref()
        .is_some_and(|a| *a != content.blocks[pos])
    {
        return Err(AppError::Conflict(MSG_CHANGED_AFTER_STEP.to_string()));
    }
    content.blocks[pos] = step.block.clone();
    content.normalise().map_err(AppError::bad_request)?;
    images::undo::revert(&mut tx, id, &picture_undo).await?;
    let source = store::VersionSource::UndoStep {
        history_id: step.id,
        proposal_id: step.proposal_id,
        interaction_id: step.interaction_id,
        undone_version_no: step.version_no,
        from_version_no: latest.version_no,
        block_ids: vec![block_id.to_string()],
    };
    let saved = store::insert_version(&mut tx, id, &content, &source).await?;
    let pictures = images::undo::snapshot(&mut *tx, id).await?;
    store::set_version_pictures(
        &mut *tx,
        id,
        saved.version_no,
        &images::undo::snapshot_pictures(&pictures),
    )
    .await?;
    store::mark_undone(&mut *tx, step.id, saved.version_no).await?;
    if let Some(proposal_id) = step.proposal_id {
        sqlx::query(
            "UPDATE worksheet_block_proposals SET undone_at = now()
              WHERE id = $1 AND worksheet_id = $2 AND undone_at IS NULL",
        )
        .bind(proposal_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(interaction_id) = step.interaction_id {
        // Going back is the teacher turning the regenerated block down.
        decisions::record(
            &mut *tx,
            NewDecision {
                interaction_id,
                teacher_id,
                item_index: 0,
                decision: decisions::Decision::Reject,
                revised_content: None,
                reason: None,
                reason_note: Some("學習單：復原上一版".into()),
                thumbs: None,
            },
        )
        .await?;
    }
    log_usage(
        &mut *tx,
        teacher_id,
        "worksheet_block_undone",
        json!({
            "worksheet_id": id, "block_id": block_id, "version_no": saved.version_no,
            "from_version_no": latest.version_no, "undone_version_no": step.version_no,
            "proposal_id": step.proposal_id, "interaction_id": step.interaction_id,
            "pictures_reverted": picture_undo.slots.len(),
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn delete(state: &AppState, teacher_id: i64, id: i64) -> AppResult<()> {
    let ws = store::owned(&state.db, id, teacher_id).await?;
    let mut tx = state.db.begin().await?;
    store::soft_delete(&mut *tx, id).await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "worksheet_deleted",
        json!({ "worksheet_id": id, "lesson_id": ws.lesson_id }),
    )
    .await?;
    tx.commit().await?;
    // The kept preview goes too; a failure there never undoes or blocks the delete.
    thumbnail::forget(state, &ws).await;
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct MaterialSelection {
    /// Paragraph ids of the library material to use; `null` or empty = all of them.
    pub paragraph_ids: Option<Vec<String>>,
}

/// Select a snapshot of the library material, keeping the teacher’s output settings.
pub async fn put_material_selection(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    req: MaterialSelection,
) -> AppResult<()> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher_id).await?;
    ws_ai::adapt::ensure_not_adapting(db, id).await?;
    let running = ws_ai::is_running(state, id).await?;
    if running {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再改要用的段落。".to_string(),
        ));
    }
    let Some(material_id) = ws.material.source.material_id else {
        return Err(AppError::bad_request(
            "這份學習單的教材不是從教材庫來的。請用「換教材」貼上要用的部分。",
        ));
    };
    let ids = crate::worksheet::material::clean_selection(
        req.paragraph_ids.as_deref().unwrap_or_default(),
    )
    .map_err(AppError::bad_request)?;
    let row = material_store::usable_text(db, material_id, teacher_id).await?;
    let stored = MaterialText::from(row);
    let kind = ws.material.source.kind.clone();
    let lesson_id = ws.material.source.lesson_id;
    let (material, seq) = match &ids {
        Some(ids) => Material::from_library_selection(&kind, lesson_id, &stored, ids)
            .ok_or_else(|| AppError::bad_request(MSG_BAD_SELECTION))?,
        None => Material::from_library(&kind, lesson_id, &stored),
    };
    set_material_snapshot(db, &ws, &material, seq.max(ws.paragraph_seq)).await?;
    log_usage(
        db,
        teacher_id,
        "worksheet_material_selection",
        json!({
            "worksheet_id": id, "material_id": material_id,
            "total": stored.paragraphs.len(), "selected": material.paragraphs.len(),
            "all": ids.is_none(),
        }),
    )
    .await?;
    Ok(())
}

/// Replacement and paragraph selection share how untouched settings follow new
/// suggestions, while teacher edits and custom names survive the snapshot change.
async fn set_material_snapshot(
    db: &sqlx::PgPool,
    ws: &store::Worksheet,
    material: &Material,
    seq: i32,
) -> AppResult<()> {
    let suggested = suggest_direct().with_focus_of(&ws.settings);
    // Selections the teacher never touched follow the new suggestion; her own stay.
    let settings = if ws.settings == ws.suggested {
        suggested.clone()
    } else {
        ws.settings.clone()
    };
    let title = if ws.title == auto_title(&ws.material) || ws.title.trim().is_empty() {
        auto_title(material)
    } else {
        ws.title.clone()
    };
    let filename = if ws.filename == auto_filename(&ws.material, None) {
        auto_filename(material, None)
    } else {
        ws.filename.clone()
    };
    store::set_material(
        db, ws.id, material, seq, &settings, &suggested, &title, &filename,
    )
    .await?;
    Ok(())
}

/// What 「補上中文字義」 did.
pub struct FilledMeanings {
    /// Said to the teacher when some words keep their English meaning.
    pub notice: Option<String>,
    /// How many rows got a Chinese meaning from the model.
    pub filled: usize,
}

/// Writes what the tables and word banks still lack with ONE model call: the Chinese meanings of
/// Key Vocabulary (after the switch to Chinese; the fixed hints of the task words need no call),
/// and the part of speech and meanings of the word banks. Saved as a new version. Nothing
/// missing: no call, no new version. It never fails the teacher: with AI off or a failed call
/// the words keep what they had and the answer says so.
pub async fn fill_vocabulary_meanings(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    scope: crate::worksheet::key_vocab::Scope,
) -> AppResult<FilledMeanings> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher_id).await?;
    let running = ws_ai::is_running(state, id).await?;
    if running {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再補上中文字義。".to_string(),
        ));
    }
    let latest = store::latest(db, id).await?;
    let mut content = latest.content.clone();
    let lexicon = crate::vocabulary::active(state).await?;
    let done = crate::worksheet::key_vocab::fill(
        state,
        teacher_id,
        id,
        ws.lesson_id,
        &mut content,
        lexicon.as_deref(),
        scope,
    )
    .await?;
    if done.changed {
        content.normalise().map_err(AppError::bad_request)?;
        let source = store::VersionSource::Edit {
            action: Some("fill_vocabulary_meanings"),
            block_ids: None,
        };
        let version = store::save(db, id, &content, Some(latest.version_no), &source).await?;
        log_usage(
            db,
            teacher_id,
            "worksheet_vocabulary_meanings_filled",
            json!({ "worksheet_id": id, "version_no": version.version_no,
                    "filled": done.filled }),
        )
        .await?;
    }
    Ok(FilledMeanings {
        notice: done.notice,
        filled: done.filled,
    })
}

/// Said when there is nothing to bring back.
pub const MSG_NO_WORD_TABLE: &str = "這一區沒有刪掉的字詞表可以恢復。";

/// 恢復字詞表: puts back the 字詞表 rows that were taken out of the block (by the teacher, or by
/// Manna at her request). The rows are the ones kept in `vocabulary_removed`; their levels come
/// from the word list again and the 指示用語 are found again by the code, so what comes back is
/// what the code would compute now. Saved as a new version like any other edit.
pub async fn restore_word_table(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    block_id: &str,
) -> AppResult<()> {
    let db = &state.db;
    store::owned(db, id, teacher_id).await?;
    let running = ws_ai::is_running(state, id).await?;
    if running {
        return Err(AppError::Conflict(
            "Manna 正在產生這份學習單，好了之後再恢復字詞表。".to_string(),
        ));
    }
    let latest = store::latest(db, id).await?;
    let mut content = latest.content.clone();
    let Some(block) = content.blocks.iter_mut().find(|b| b.id == block_id) else {
        return Err(AppError::not_found("找不到這個區塊。"));
    };
    if !block.vocabulary.is_empty() || block.vocabulary_removed.is_empty() {
        return Err(AppError::Conflict(MSG_NO_WORD_TABLE.to_string()));
    }
    let removed = std::mem::take(&mut block.vocabulary_removed);
    let had_task_words = removed.iter().any(|v| v.task_word);
    block.vocabulary = removed.into_iter().filter(|v| !v.task_word).collect();
    let lexicon = crate::vocabulary::active(state).await?;
    if had_task_words {
        crate::worksheet::task_words::refresh(&mut content, lexicon.as_deref());
    }
    content.normalise().map_err(AppError::bad_request)?;
    vocab::relookup_levels(&mut content, lexicon.as_deref());
    let restored = content
        .blocks
        .iter()
        .find(|b| b.id == block_id)
        .map_or(0, |b| b.vocabulary.len());
    if restored == 0 {
        return Err(AppError::Conflict(MSG_NO_WORD_TABLE.to_string()));
    }
    let source = store::VersionSource::Edit {
        action: Some("restore_word_table"),
        block_ids: Some(vec![block_id.to_string()]),
    };
    store::save(db, id, &content, Some(latest.version_no), &source).await?;
    log_usage(
        db,
        teacher_id,
        "worksheet_word_table_restored",
        json!({ "worksheet_id": id, "block_id": block_id, "words": restored }),
    )
    .await?;
    Ok(())
}
