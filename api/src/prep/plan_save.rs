//! Saving one edited part of a 課堂活動 (issue #351): the teacher rewrites the 學習目標, the
//! 課前準備, one 教學步驟 or the 複習與評量 on its own card, and [`save_part`] checks the edit
//! with [`super::plan_part`] and writes it back into the turn's `result`, keeping everything else
//! stored there. The model's own output stays in `ai_interactions`; every edit is also kept as a
//! `teacher_decisions` row for the research log.
//!
//! Step 3 (issue #351): the same part may come from 「問 Manna」 ([`super::plan_ask`]). When the
//! body carries `from_ask`, the ask's `ai_interactions` row is checked and the adoption is kept as
//! a `teacher_decisions` row on that interaction (`adopt`, or `revise` when the teacher changed
//! Manna's proposal first).

use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::ai::decisions::{self, NewDecision};
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::prep::plan::ActivityPlan;
use crate::prep::plan_part::{apply_part, normalised, part_label, part_value, PartKind, PartRef};
use crate::prep::store;
use crate::prep::{TurnKind, STATUS_RUNNING};

/// The body of `PUT /api/prep-sessions/:id/turns/:turn_id/plan`: which part, the part as the
/// teacher began editing it and the part as edited (`index` only for a step). `from_ask` is set
/// when the part is Manna's own proposal (issue #351 step 3).
#[derive(Debug, Deserialize)]
pub struct SavePart {
    #[serde(flatten)]
    pub part: PartRef,
    pub before: Value,
    pub after: Value,
    pub from_ask: Option<FromAsk>,
}

/// Which 「問 Manna」 proposal a saved part came from: the ask's `ai_interactions` row and whether
/// the teacher changed the proposal before saving it.
#[derive(Debug, Deserialize)]
pub struct FromAsk {
    pub interaction_id: i64,
    pub edited: bool,
}

const MSG_NOT_ACTIVITY: &str = "這一輪不是課堂活動。";
const MSG_NOT_DONE: &str = "課堂活動還沒有完成，還不能修改。";
const MSG_CHANGED: &str = "這一部分剛剛被改過了，請看過最新的內容再改。";
const MSG_NO_ASK: &str = "找不到這個 Manna 的建議。";

/// The keys of the stored plan a part is written to; the other keys stay as they are.
fn part_keys(part: PartKind) -> &'static [&'static str] {
    match part {
        PartKind::Goals => &["goals"],
        PartKind::Prepare => &[
            "key_vocabulary",
            "materials",
            "higher_order_questions",
            "background",
        ],
        PartKind::Step => &["steps"],
        PartKind::Review => &["review", "assessment"],
    }
}

#[derive(sqlx::FromRow)]
struct LockedTurn {
    #[sqlx(try_from = "String")]
    kind: TurnKind,
    status: String,
    result: Option<Value>,
    interaction_id: Option<i64>,
    session_id: i64,
}

/// Saves `req` into the plan of the turn `turn_id`, in one transaction; `Ok(false)` when the edit
/// changed nothing. The route has already checked that the turn belongs to the teacher.
pub async fn save_part(
    db: &PgPool,
    teacher_id: i64,
    turn_id: i64,
    req: &SavePart,
) -> AppResult<bool> {
    let mut tx = db.begin().await?;
    let turn = sqlx::query_as::<_, LockedTurn>(
        "SELECT kind, status, result, interaction_id, session_id
           FROM prep_turns WHERE id = $1 FOR UPDATE",
    )
    .bind(turn_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(store::MSG_TURN_NOT_FOUND))?;

    if turn.kind != TurnKind::Activity && turn.kind != TurnKind::Kit {
        return Err(AppError::bad_request(MSG_NOT_ACTIVITY));
    }
    if let Some(from_ask) = &req.from_ask {
        let asked = sqlx::query_scalar::<_, i32>(
            "SELECT 1 FROM ai_interactions i
               JOIN prompt_versions v ON v.id = i.prompt_version_id
              WHERE i.id = $1 AND i.teacher_id = $2 AND i.prep_turn_id = $3
                AND v.prompt_key = $4",
        )
        .bind(from_ask.interaction_id)
        .bind(teacher_id)
        .bind(turn_id)
        .bind(crate::prep::plan_ask::KEY)
        .fetch_optional(&mut *tx)
        .await?
        .is_some();
        if !asked {
            return Err(AppError::bad_request(MSG_NO_ASK));
        }
    }
    if turn.status == STATUS_RUNNING {
        return Err(AppError::Conflict(MSG_NOT_DONE.into()));
    }
    let plan: ActivityPlan = turn
        .result
        .clone()
        .and_then(|r| serde_json::from_value(r).ok())
        .ok_or(AppError::Conflict(MSG_NOT_DONE.into()))?;
    let current = part_value(&plan, req.part).map_err(AppError::bad_request)?;

    let before = normalised(req.part, &req.before).map_err(AppError::bad_request)?;
    if before != current {
        return Err(AppError::Conflict(MSG_CHANGED.into()));
    }
    let mut edited = plan;
    apply_part(&mut edited, req.part, &req.after).map_err(AppError::bad_request)?;
    let after_value = part_value(&edited, req.part).map_err(AppError::bad_request)?;
    if after_value == current {
        return Ok(false);
    }

    // Only the part's own keys are replaced, so nothing else stored in `result` is lost.
    let edited_plan =
        serde_json::to_value(&edited).map_err(|e| AppError::Internal(anyhow::Error::new(e)))?;
    let mut stored = turn
        .result
        .clone()
        .filter(|r| r.is_object())
        .unwrap_or_else(|| json!({}));
    if let Some(keys) = edited_plan.as_object() {
        for key in part_keys(req.part.part) {
            if let Some(value) = keys.get(*key) {
                stored[*key] = value.clone();
            }
        }
    }
    sqlx::query("UPDATE prep_turns SET result = $2, plan_edited_at = now() WHERE id = $1")
        .bind(turn_id)
        .bind(&stored)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE prep_sessions SET updated_at = now() WHERE id = $1")
        .bind(turn.session_id)
        .execute(&mut *tx)
        .await?;

    if let Some(interaction_id) = turn.interaction_id {
        let mut record = serde_json::to_value(req.part)
            .map_err(|e| AppError::Internal(anyhow::Error::new(e)))?;
        record["label"] = json!(part_label(&edited, req.part));
        record["after"] = after_value.clone();
        decisions::record(
            &mut *tx,
            NewDecision {
                interaction_id,
                teacher_id,
                item_index: 0,
                decision: decisions::Decision::Revise,
                revised_content: Some(record.to_string()),
                reason: None,
                reason_note: None,
                thumbs: None,
            },
        )
        .await?;
    }
    // Adopting Manna's proposal is kept on the ask's own interaction, so the research log can tell
    // a proposal the teacher took as it is from one the teacher rewrote first.
    if let Some(from_ask) = &req.from_ask {
        let decision = if from_ask.edited {
            decisions::Decision::Revise
        } else {
            decisions::Decision::Adopt
        };
        let revised = if from_ask.edited {
            Some(after_value.to_string())
        } else {
            None
        };
        decisions::record(
            &mut *tx,
            NewDecision {
                interaction_id: from_ask.interaction_id,
                teacher_id,
                item_index: 0,
                decision,
                revised_content: revised,
                reason: None,
                reason_note: None,
                thumbs: None,
            },
        )
        .await?;
    }
    log_usage(
        &mut *tx,
        teacher_id,
        "prep_activity_part_edited",
        json!({
            "turn_id": turn_id,
            "session_id": turn.session_id,
            "part": req.part.part,
            "index": req.part.index,
            "kind": turn.kind,
            "from_ask": req.from_ask.is_some(),
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}
