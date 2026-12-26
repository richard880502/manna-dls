//! 「問 Manna」 about one part of a 課堂活動 (issue #351, step 3).
//!
//! The teacher writes a question or a request about one part ([`super::plan_part`]); Manna answers
//! it and, when the teacher asked for a change, proposes that part rewritten. Nothing is saved by
//! asking: the teacher adopts the proposal with the same `PUT …/plan` ([`super::plan_save`]), so
//! Manna's rewrite goes through the same [`super::plan_part::apply_part`] rules as the teacher's
//! own edit.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::activity_outline;
use super::plan::{part_schema, tidy_script, ActivityPlan};
use super::plan_part::{apply_part, part_label, part_value, PartRef};
use super::revision;
use super::store::{SessionRow, TurnRow};
use super::{TurnKind, STATUS_RUNNING};
use crate::ai::interactions::Links;
use crate::ai::schema::{obj, s_max};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::generation::{call_in, nothing, prep_snapshot, Call, Checked};
use crate::text::{clean_text, NONE};
use crate::validation::max_chars_400;
use crate::worksheet::store as ws_store;
use crate::AppState;

/// The prompt key, and the schema name the gateway is given.
pub const KEY: &str = "prep_activity_part";

/// Manna's answer, in Traditional Chinese.
const REPLY_CHARS: usize = 600;

/// What a teacher reads when the turn has no plan to ask about yet.
const MSG_NOT_READY: &str = "課堂活動還沒有完成，還不能問 Manna。";

/// What the teacher writes: a question or a request about one part.
#[derive(Debug, Deserialize)]
pub struct AskPart {
    #[serde(flatten)]
    pub part: PartRef,
    pub request: String,
}

/// Manna's answer, and the part as it is and as she proposes it (`after` is `None` when she did
/// not change it).
#[derive(Debug, Serialize)]
pub struct PartAnswer {
    pub reply: String,
    pub before: Value,
    pub after: Option<Value>,
    pub interaction_id: i64,
}

/// The model's answer.
#[derive(Deserialize)]
struct RawAnswer {
    reply: String,
    changed: bool,
    #[serde(default)]
    part: Value,
}

/// The answer's schema: the reply, whether the part changed, and the whole part in the shape of
/// 「要改的部分」.
pub(crate) fn answer_schema(plan: &ActivityPlan, part: PartRef) -> Value {
    obj(vec![
        ("reply", s_max(REPLY_CHARS)),
        ("changed", json!({ "type": "boolean" })),
        ("part", part_schema(plan, part)),
    ])
}

/// Asks Manna about one part of a 課堂活動. Nothing is saved: the teacher adopts the proposal with
/// the same `PUT …/plan`.
pub async fn ask(
    state: &AppState,
    session: &SessionRow,
    turn: &TurnRow,
    req: &AskPart,
) -> AppResult<PartAnswer> {
    let db = &state.db;
    if turn.kind != TurnKind::Activity && turn.kind != TurnKind::Kit {
        return Err(AppError::bad_request("這一輪不是課堂活動。"));
    }
    if turn.status == STATUS_RUNNING {
        return Err(AppError::Conflict(MSG_NOT_READY.into()));
    }
    let plan = plan_of(turn)?;
    let part = req.part;
    let before = part_value(&plan, part).map_err(AppError::bad_request)?;
    let request = req.request.trim().to_string();
    if request.is_empty() {
        return Err(AppError::bad_request("請寫下想問或想請 Manna 改的地方。"));
    }
    max_chars_400("想問或想請 Manna 改的地方", &request, 1000)?;
    // The material and the worksheet the plan was made from, when they are still the teacher's.
    let source = match turn.worksheet_id {
        Some(id) => match ws_store::owned(db, id, session.teacher_id).await {
            Ok(ws) => Some(ws),
            Err(AppError::NotFound(_)) => None,
            Err(e) => return Err(e),
        },
        None => None,
    };
    let material = match &source {
        Some(ws) => Some(ws.material.clone()),
        None => super::context::material(db, session).await?,
    };
    let (material_title, passage_numbered) = match &material {
        Some(m) => (m.display_title(), m.marked_for_class()),
        None => (String::new(), String::new()),
    };
    let mut worksheet_outline = String::new();
    if let Some(ws) = &source {
        let latest = ws_store::latest(db, ws.id).await?;
        let labels = revision::labels(ws, &latest.content);
        worksheet_outline = activity_outline::outline(&ws.title, &latest.content, &labels);
    }
    let (profile, _) = super::context::class_profile(state, session).await?;
    let c = Call {
        key: KEY,
        scaffold: "SC-PREP-ACTIVITY-PART",
        schema_name: KEY,
        schema: answer_schema(&plan, part),
        vars: HashMap::from([
            ("class_profile", crate::class_start::for_prompt(&profile)),
            ("material_title", or_missing(material_title)),
            ("passage_numbered", or_missing(passage_numbered)),
            ("worksheet_outline", or_missing(worksheet_outline)),
            ("plan_json", pretty(&plan)),
            ("part_label", part_label(&plan, part)),
            ("part_json", pretty(&before)),
            ("teacher_request", request.clone()),
        ]),
        required: vec![
            ("part_json", "要改的部分"),
            ("teacher_request", "老師的問題或要求"),
            ("plan_json", "整份課堂活動"),
        ],
        redact: vec![
            ("passage_numbered", "備課對話教材"),
            ("worksheet_outline", "由教材衍生的學習單內容"),
            ("class_profile", "班級特性"),
        ],
        fake_context: json!({ "task": KEY, "part": part.part, "value": before }),
        max_tokens: 6000,
        temperature: 0.3,
        snapshot: prep_snapshot(json!({
            "session_id": session.id,
            "turn_id": turn.id,
            "part": part.part,
            "index": part.index,
            "worksheet_id": turn.worksheet_id,
        })),
        links: Links {
            prep_turn_id: Some(turn.id),
            worksheet_id: turn.worksheet_id,
            ..Default::default()
        },
        ..Default::default()
    };
    let (answer, interaction_id) = call_in(
        state,
        session.teacher_id,
        (None, None),
        c,
        |_| vec![],
        |raw: &RawAnswer| {
            let reply = clean_text(&raw.reply, REPLY_CHARS);
            if reply.trim().is_empty() {
                return Checked {
                    output: None,
                    problems: vec!["回答是空的。".into()],
                };
            }
            if !raw.changed {
                return Checked {
                    output: Some((reply, None)),
                    problems: vec![],
                };
            }
            // Manna's rewrite goes through the teacher's own rules, on a copy of the plan.
            let mut proposed = plan.clone();
            match apply_part(&mut proposed, part, &raw.part) {
                Err(msg) => Checked {
                    output: None,
                    problems: vec![format!("改好的內容不符合規則：{msg}")],
                },
                Ok(()) => match proposed_value(&plan, &mut proposed, part) {
                    Err(msg) => Checked {
                        output: None,
                        problems: vec![format!("改好的內容不符合規則：{msg}")],
                    },
                    Ok(after) => Checked {
                        output: Some((reply, (after != before).then_some(after))),
                        problems: vec![],
                    },
                },
            }
        },
        nothing,
    )
    .await?
    .map_err(|failure| AppError::bad_request(failure.into_message()))?;
    let (reply, after) = answer;
    log_usage(
        db,
        session.teacher_id,
        "prep_activity_part_asked",
        json!({
            "turn_id": turn.id,
            "session_id": session.id,
            "part": part.part,
            "index": part.index,
            "kind": turn.kind,
            "changed": after.is_some(),
            "chars": request.chars().count(),
        }),
    )
    .await?;
    Ok(PartAnswer {
        reply,
        before,
        after,
        interaction_id,
    })
}

/// The part Manna rewrote, its new script lines tidied like those of a plan she wrote.
fn proposed_value(
    plan: &ActivityPlan,
    proposed: &mut ActivityPlan,
    part: PartRef,
) -> Result<Value, String> {
    if let Some(i) = part.index {
        if let Some(step) = proposed.steps.get_mut(i) {
            tidy_script(step, plan.steps.get(i));
        }
    }
    part_value(proposed, part)
}

/// The plan the turn produced, or the error a teacher reads when it has none yet.
fn plan_of(turn: &TurnRow) -> AppResult<ActivityPlan> {
    turn.plan()
        .ok_or_else(|| AppError::Conflict(MSG_NOT_READY.into()))
}

/// A prompt variable the session has none of: 「（沒有）」.
fn or_missing(text: String) -> String {
    if text.trim().is_empty() {
        NONE.to_string()
    } else {
        text
    }
}

fn pretty<T: Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}
