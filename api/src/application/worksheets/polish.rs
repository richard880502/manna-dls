//! A one-field suggestion. Confirming it writes the worksheet version and the research decision
//! in one transaction. A suggestion never changes the worksheet on its own.
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json;

use crate::ai::{
    interactions::Links,
    schema::{obj, s_max},
};
use crate::application::generation::{call_in, nothing, Call, Checked};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::sop::ObjectiveType;
use crate::teaching_context::{owned_lesson, resolved_profile};
use crate::worksheet::{ai, store, Content, Origin, Settings};
use crate::AppState;

const KEY: &str = "worksheet_text_polish";
const MAX_CHARS: usize = crate::validation::MAX_FIELD_CHARS;
const CHANGED: &str = "這個欄位已修改，請用最新文字重新潤飾。";

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "field", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Target {
    Instructions {
        block_id: String,
    },
    BlockTitle {
        block_id: String,
    },
    ItemSupport {
        block_id: String,
        item_id: String,
        kind: Support,
    },
    Prompt {
        block_id: String,
        item_id: String,
    },
    Objective {
        objective_id: String,
    },
    ObjectiveSetting {
        kind: ObjectiveType,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Support {
    Hint,
    Frame,
}

impl Target {
    fn label(&self) -> &'static str {
        match self {
            Self::Instructions { .. } => "作答指示",
            Self::Prompt { .. } => "題目",
            Self::BlockTitle { .. } => "區塊標題",
            Self::ItemSupport {
                kind: Support::Hint,
                ..
            } => "提示",
            Self::ItemSupport {
                kind: Support::Frame,
                ..
            } => "句型框架",
            Self::Objective { .. } => "學生版學習目標",
            Self::ObjectiveSetting { kind } => kind.label(),
        }
    }

    fn max_chars(&self) -> usize {
        if matches!(self, Self::ObjectiveSetting { .. }) {
            crate::objectives::MAX_FIELD_CHARS
        } else {
            MAX_CHARS
        }
    }

    /// The two editable settings keep trimmed, nonempty lines. All rendered fields keep their
    /// original whitespace, so the version and research record store exactly what was approved.
    fn normalise(&self, text: String) -> AppResult<String> {
        if matches!(self, Self::ObjectiveSetting { .. }) {
            return Ok(
                crate::objectives::normalised_field(self.label(), Some(&text))
                    .map_err(AppError::bad_request)?
                    .unwrap_or_default(),
            );
        }
        Ok(text)
    }

    fn find<'a>(
        &self,
        content: &'a mut Content,
        settings: &'a mut Settings,
    ) -> AppResult<(&'a mut String, Option<&'a mut Origin>)> {
        let missing = || AppError::not_found("找不到可潤飾的欄位。");
        let block_id = match self {
            Self::Objective { objective_id } => {
                let goal = content
                    .objectives
                    .iter_mut()
                    .find(|o| o.id == *objective_id)
                    .ok_or_else(missing)?;
                return Ok((&mut goal.student_facing_en, Some(&mut goal.origin)));
            }
            Self::ObjectiveSetting { kind } => {
                let field = match kind {
                    ObjectiveType::Content => &mut settings.content_objective,
                    ObjectiveType::Language => &mut settings.language_objective,
                };
                return Ok((field.as_mut().ok_or_else(missing)?, None));
            }
            Self::Instructions { block_id }
            | Self::BlockTitle { block_id }
            | Self::Prompt { block_id, .. }
            | Self::ItemSupport { block_id, .. } => block_id,
        };
        let block = content
            .blocks
            .iter_mut()
            .find(|b| b.id == *block_id)
            .ok_or_else(missing)?;
        match self {
            Self::Prompt { item_id, .. } | Self::ItemSupport { item_id, .. } => {
                let item = block
                    .items
                    .iter_mut()
                    .find(|i| i.id == *item_id)
                    .ok_or_else(missing)?;
                let text = match self {
                    Self::ItemSupport {
                        kind: Support::Hint,
                        ..
                    } => &mut item.hint,
                    Self::ItemSupport {
                        kind: Support::Frame,
                        ..
                    } => &mut item.frame,
                    _ => &mut item.prompt,
                };
                Ok((text, Some(&mut item.origin)))
            }
            Self::BlockTitle { .. } => Ok((&mut block.title, Some(&mut block.origin))),
            _ => Ok((&mut block.instructions, Some(&mut block.origin))),
        }
    }

    fn permits(&self, original: &str, proposed: &str) -> bool {
        proposed.chars().count() <= self.max_chars() && valid_text(original, proposed)
    }

    /// Settings-derived objectives keep their stable IDs. Preserve any independently edited
    /// student-facing line and the other objective kind when one setting changes.
    fn update_setting_views(&self, content: &mut Content, settings: &Settings) {
        let Self::ObjectiveSetting { kind } = self else {
            return;
        };
        let derived = crate::objectives::from_settings(settings);
        for goal in content
            .objectives
            .iter_mut()
            .filter(|goal| goal.kind == *kind)
        {
            if let Some(next) = derived.iter().find(|next| next.id == goal.id) {
                if goal.student_facing_en == goal.text {
                    goal.student_facing_en.clone_from(&next.student_facing_en);
                }
                goal.text.clone_from(&next.text);
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suggestion {
    text: String,
}

// Protect fill-in runs, digits (including question labels), and punctuation used as table/list
// delimiters. Compare them per line so they cannot get shuffled between questions.
static STRUCTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:(?:[A-Za-z]|\p{N}+)[.)、．）]|[-*•]|[（(][A-Za-z0-9]+[)）])\s+|[_＿]+|\[\s*\]|\(\s*\)|（\s*）|\p{N}+|\p{Zs}{2,}|\t+|\|").expect("field structure regex")
});

fn edges(line: &str) -> (&str, &str) {
    (
        &line[..line.len() - line.trim_start().len()],
        &line[line.trim_end().len()..],
    )
}

fn valid_text(original: &str, proposed: &str) -> bool {
    if proposed.is_empty()
        || proposed.trim().is_empty()
        || proposed.chars().count() > MAX_CHARS
        || proposed
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return false;
    }
    let original_lines = original.split('\n');
    let proposed_lines = proposed.split('\n');
    original_lines.clone().count() == proposed_lines.clone().count()
        && original_lines.zip(proposed_lines).all(|(a, b)| {
            edges(a) == edges(b)
                && a.trim().is_empty() == b.trim().is_empty()
                && STRUCTURE
                    .find_iter(a)
                    .map(|m| m.as_str())
                    .eq(STRUCTURE.find_iter(b).map(|m| m.as_str()))
        })
}

#[derive(Serialize)]
pub(crate) struct Preview {
    id: i64,
    original: String,
    suggestion: String,
}

pub(crate) async fn preview(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    target: Target,
    expected: String,
) -> AppResult<Preview> {
    let db = &state.db;
    let mut ws = store::owned(db, id, teacher_id).await?;
    if ai::is_running(state, id).await? {
        return Err(AppError::Conflict(
            "Manna 正在產生學習單，請稍後再試。".into(),
        ));
    }
    let mut version = store::latest(db, id).await?;
    let original = target
        .find(&mut version.content, &mut ws.settings)?
        .0
        .clone();
    if original != target.normalise(expected)? {
        return Err(AppError::Conflict(CHANGED.into()));
    }
    if !target.permits(&original, &original)
        || !original.contains(|c: char| c.is_ascii_alphabetic())
    {
        return Err(AppError::bad_request("請先填寫可潤飾的英文文字。"));
    }
    let lesson = match ws.lesson_id {
        Some(lesson_id) => Some(owned_lesson(db, lesson_id, teacher_id).await?),
        None => None,
    };
    let profile = resolved_profile(
        db,
        teacher_id,
        ws.class_id,
        lesson
            .as_ref()
            .map_or("", |l| l.unit_class_profile.as_str()),
    )
    .await?;
    let c = Call {
        key: KEY,
        scaffold: "SC-WORKSHEET-TEXT-POLISH",
        schema_name: KEY,
        schema: obj(vec![("text", s_max(target.max_chars()))]),
        vars: HashMap::from([
            ("field", target.label().to_owned()),
            ("original", original.clone()),
            ("class_profile", profile.text),
        ]),
        required: vec![
            ("original", "原文"),
            ("class_profile", "班級特性"),
            ("field", "欄位"),
        ],
        redact: vec![("original", "原文"), ("class_profile", "班級特性")],
        fake_context: json!({"task": KEY, "original": original}),
        max_tokens: 3500,
        temperature: 0.1,
        links: Links::worksheet(id),
        ..Default::default()
    };
    let (suggestion, interaction) = call_in(
        state,
        teacher_id,
        (lesson.map(|l| l.unit_id), ws.lesson_id),
        c,
        |_| vec![],
        |raw: &Suggestion| {
            let valid = target.permits(&original, &raw.text);
            Checked {
                output: valid.then(|| raw.text.clone()),
                problems: if valid {
                    vec![]
                } else {
                    vec!["請保持原來的題號、數字、換行、縮排和填答空格。".into()]
                },
            }
        },
        nothing,
    )
    .await?
    .map_err(|failure| AppError::bad_request(failure.into_message()))?;
    let proposal = sqlx::query_scalar(
        "INSERT INTO worksheet_text_polishes(worksheet_id, interaction_id, target, original, suggestion)
         VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(id).bind(interaction).bind(Json(target)).bind(&original).bind(&suggestion)
    .fetch_one(db).await?;
    Ok(Preview {
        id: proposal,
        original,
        suggestion,
    })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Choice {
    Adopt,
    Revise,
    Reject,
}

impl Choice {
    fn as_str(self) -> &'static str {
        match self {
            Self::Adopt => "adopt",
            Self::Revise => "revise",
            Self::Reject => "reject",
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct Decision {
    choice: Choice,
    text: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Saved {
    version_no: Option<i32>,
}

#[derive(sqlx::FromRow)]
struct Proposal {
    interaction_id: i64,
    target: Json<Target>,
    original: String,
    suggestion: String,
    decision: Option<String>,
    final_text: Option<String>,
    version_no: Option<i32>,
}

pub(crate) async fn decide(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    proposal_id: i64,
    req: Decision,
) -> AppResult<Saved> {
    store::owned(&state.db, id, teacher_id).await?;
    if req.choice != Choice::Reject {
        ai::is_running(state, id).await?;
    }
    let mut tx = state.db.begin().await?;
    store::lock(&mut tx, id).await?;
    let mut ws = store::owned(&mut *tx, id, teacher_id).await?;
    let p: Proposal = sqlx::query_as(
        "SELECT interaction_id, target, original, suggestion, decision, final_text, version_no
         FROM worksheet_text_polishes WHERE id=$1 AND worksheet_id=$2 FOR UPDATE",
    )
    .bind(proposal_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("找不到這次潤飾。"))?;
    let choice = req.choice.as_str();
    let mut text = match (req.choice, req.text) {
        (Choice::Adopt, None) => p.suggestion.clone(),
        (Choice::Revise, Some(text)) if p.target.permits(&p.original, &text) => {
            p.target.normalise(text)?
        }
        (Choice::Reject, None) => p.original.clone(),
        _ => {
            return Err(AppError::bad_request(
                "請保留原來的題號、數字、換行、縮排和填答空格。",
            ))
        }
    };
    if let Some(decision) = p.decision {
        if decision == choice
            && (req.choice == Choice::Reject || p.final_text.as_deref() == Some(&text))
        {
            return Ok(Saved {
                version_no: p.version_no,
            });
        }
        return Err(AppError::Conflict("這次潤飾已經處理過了。".into()));
    }
    let mut latest = store::latest(&mut *tx, id).await?;
    let version_no = if req.choice == Choice::Reject {
        if let Ok((current, _)) = p.target.find(&mut latest.content, &mut ws.settings) {
            text.clone_from(current);
        }
        None
    } else {
        let running: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM worksheet_jobs j WHERE j.worksheet_id=$1 AND j.status <> 'done'
             AND j.run_no=(SELECT MAX(run_no) FROM worksheet_jobs WHERE worksheet_id=$1))",
        ).bind(id).fetch_one(&mut *tx).await?;
        if running {
            return Err(AppError::Conflict(
                "Manna 正在產生學習單，請稍後再試。".into(),
            ));
        }
        let (current, origin) = p.target.find(&mut latest.content, &mut ws.settings)?;
        if *current != p.original {
            return Err(AppError::Conflict(CHANGED.into()));
        }
        if *current != text {
            current.clone_from(&text);
            if let Some(origin) = origin.filter(|origin| **origin == Origin::Ai) {
                *origin = Origin::AiEdited;
            }
            if let Target::ObjectiveSetting { kind } = p.target.0 {
                p.target
                    .update_setting_views(&mut latest.content, &ws.settings);
                let key = match kind {
                    ObjectiveType::Content => "content_objective",
                    ObjectiveType::Language => "language_objective",
                };
                sqlx::query("UPDATE worksheets SET settings=jsonb_set(settings, ARRAY[$2::text], to_jsonb($3::text)), updated_at=now() WHERE id=$1")
                    .bind(id).bind(key).bind(&text).execute(&mut *tx).await?;
            }
            latest =
                store::insert_version(&mut tx, id, &latest.content, &store::VersionSource::edit())
                    .await?;
        }
        Some(latest.version_no)
    };
    sqlx::query(
        "UPDATE worksheet_text_polishes SET decision=$2, final_text=$3, version_no=$4 WHERE id=$1",
    )
    .bind(proposal_id)
    .bind(choice)
    .bind(&text)
    .bind(version_no)
    .execute(&mut *tx)
    .await?;
    log_usage(&mut *tx, teacher_id, "worksheet_text_polish_decided", json!({
        "worksheet_id": id, "target": p.target.0, "proposal_id": proposal_id, "interaction_id": p.interaction_id,
        "original": p.original, "suggestion": p.suggestion, "decision": choice, "final_text": text, "version_no": version_no,
    })).await?;
    tx.commit().await?;
    Ok(Saved { version_no })
}
