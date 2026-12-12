//! The prompt context turns share: the session's material, class profile and recent turns.

use serde_json::{json, Value};

use super::store::{self, SessionRow, TurnRow};
use super::{
    chip_label, is_worksheet_kind, CurriculumRef, KIND_ACTIVITY, KIND_ASK, KIND_CHAT, KIND_KIT,
    KIND_RESOURCES,
};
use crate::curriculum::CurriculumItem;
use crate::error::{AppError, AppResult};
use crate::materials::store as material_store;
use crate::materials::store::MaterialText;
use crate::prompts;
use crate::teaching_context::resolved_profile;
use crate::text::clip_chars;
use crate::worksheet::material::SOURCE_LIBRARY;
use crate::worksheet::store::{self as ws_store};
use crate::worksheet::Material;
use crate::AppState;

/// The session's material with its paragraphs, if it still exists (the teacher's own or a
/// platform one) and has text.
pub(super) async fn material(
    db: &sqlx::PgPool,
    session: &SessionRow,
) -> AppResult<Option<Material>> {
    let Some(id) = session.material_id else {
        return Ok(None);
    };
    let Ok(row) = material_store::readable(db, id, session.teacher_id).await else {
        return Ok(None);
    };
    if !row.has_paragraphs() {
        return Ok(None);
    }
    let stored = MaterialText::from(row);
    // 只選要用的段落: the session's selection, if any of it is still in the material.
    if !session.options.0.paragraph_ids.is_empty() {
        if let Some((m, _)) = Material::from_library_selection(
            SOURCE_LIBRARY,
            None,
            &stored,
            &session.options.0.paragraph_ids,
        ) {
            return Ok(Some(m));
        }
    }
    Ok(Some(
        Material::from_library(SOURCE_LIBRARY, None, &stored).0,
    ))
}

pub(super) async fn class_profile(
    state: &AppState,
    session: &SessionRow,
) -> AppResult<(String, Value)> {
    let profile = match resolved_profile(&state.db, session.teacher_id, session.class_id, "").await
    {
        Ok(p) => p,
        // A class deleted meanwhile: no class context.
        Err(AppError::NotFound(_)) => {
            resolved_profile(&state.db, session.teacher_id, None, "").await?
        }
        Err(e) => return Err(e),
    };
    Ok((profile.text.clone(), profile.snapshot()))
}

pub(super) fn curriculum_ref(i: &CurriculumItem) -> CurriculumRef {
    let text = if i.content.trim().is_empty() {
        i.title.trim()
    } else {
        i.content.trim()
    };
    CurriculumRef {
        code: i.item_code.clone(),
        text: clip_chars(text, 300),
    }
}

/// Material title and its first two paragraphs: the query for curriculum retrieval.
pub(super) fn material_query(m: &Material) -> String {
    let mut parts = vec![m.title.clone()];
    parts.extend(m.paragraphs.iter().take(2).map(|p| p.text.clone()));
    clip_chars(&parts.join("\n"), 4000)
}

/// What is logged of a query that contains material text: its length and a hash.
pub(super) fn logged_material_query(query: &str) -> String {
    clip_chars(&prompts::redacted("備課對話教材", query), 2000)
}

/// A worksheet in a line: its block titles.
async fn worksheet_summary(db: &sqlx::PgPool, worksheet_id: Option<i64>) -> String {
    let Some(id) = worksheet_id else {
        return "學習單".to_string();
    };
    let content = ws_store::latest(db, id).await.map(|v| v.content).ok();
    let titles: Vec<String> = content
        .map(|c| {
            c.blocks
                .iter()
                .filter(|b| b.enabled && !b.title.trim().is_empty())
                .map(|b| b.title.trim().to_string())
                .collect()
        })
        .unwrap_or_default();
    if titles.is_empty() {
        "學習單（還沒有區塊）".to_string()
    } else {
        format!("學習單區塊：{}", titles.join("、"))
    }
}

/// What an earlier turn said, in a line (the reply text, a worksheet's block titles, a plan's
/// steps).
async fn turn_summary(db: &sqlx::PgPool, t: &TurnRow) -> AppResult<String> {
    if t.status == super::STATUS_FAILED {
        return Ok("（這一次沒有完成）".to_string());
    }
    if t.status == super::STATUS_RUNNING {
        return Ok("（還在處理中）".to_string());
    }
    let r = t.result.clone().unwrap_or(Value::Null);
    let text = match t.kind.as_str() {
        KIND_KIT => format!(
            "教學套件：{}；{}",
            r["title"].as_str().unwrap_or("教學活動規劃"),
            worksheet_summary(db, t.worksheet_id).await
        ),
        k if is_worksheet_kind(k) => worksheet_summary(db, t.worksheet_id).await,
        KIND_ACTIVITY => {
            let steps: Vec<String> = r["steps"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|s| {
                            format!(
                                "{}：{}",
                                s["phase"].as_str().unwrap_or_default(),
                                s["title"].as_str().unwrap_or_default()
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            format!(
                "{}（{}）",
                r["title"].as_str().unwrap_or("教學活動規劃"),
                steps.join("；")
            )
        }
        KIND_RESOURCES => {
            let codes: Vec<&str> = r["curriculum"]
                .as_array()
                .map(|a| a.iter().filter_map(|c| c["code"].as_str()).collect())
                .unwrap_or_default();
            if codes.is_empty() {
                "沒有找到相關的課綱條目".to_string()
            } else {
                format!("找到的課綱條目：{}", codes.join("、"))
            }
        }
        KIND_ASK => r["answer"].as_str().unwrap_or_default().to_string(),
        KIND_CHAT => {
            let changes: Vec<String> = r["changes"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|c| {
                            format!(
                                "{}（{}）",
                                c["label"].as_str().unwrap_or_default(),
                                c["summary"].as_str().unwrap_or_default()
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let answer = clip_chars(r["answer"].as_str().unwrap_or_default().trim(), 300);
            if changes.is_empty() {
                answer
            } else {
                format!("{answer} ｜改了：{}", changes.join("；"))
            }
        }
        _ => r["reply"].as_str().unwrap_or_default().to_string(),
    };
    Ok(clip_chars(
        text.trim(),
        if t.kind == KIND_CHAT { 700 } else { 300 },
    ))
}

/// The last `n` turns before `seq` as the model reads them (what the teacher asked and a line
/// of what came back), as values for the trace and as text for the prompt.
pub(super) async fn recent_turns_n(
    db: &sqlx::PgPool,
    session_id: i64,
    seq: i32,
    n: usize,
) -> AppResult<(Vec<Value>, String)> {
    let mut recent = Vec::new();
    for t in &store::recent_turns(db, session_id, seq, n).await? {
        recent.push(json!({
            "kind": t.kind,
            "request": clip_chars(&t.request, 300),
            "summary": turn_summary(db, t).await?,
        }));
    }
    let text = if recent.is_empty() {
        "（這是這段對話的第一個問題）".to_string()
    } else {
        recent
            .iter()
            .map(|r| {
                format!(
                    "- {}｜教師：{}｜結果：{}",
                    chip_label(r["kind"].as_str().unwrap_or_default()),
                    r["request"].as_str().unwrap_or_default(),
                    r["summary"].as_str().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok((recent, text))
}
