//! Saving one edited part of a 課堂活動 (issue #351): the teacher rewrites the 學習目標, the
//! 課前準備, one 教學步驟 or the 複習與評量 on its own card, and [`save_part`] checks the edit
//! with [`super::plan_part`] and writes it back into the turn's `result`, keeping everything else
//! stored there. The model's own output stays in `ai_interactions`; every edit is also kept as a
//! `teacher_decisions` row for the research log.

use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::prep::plan::ActivityPlan;
use crate::prep::plan_part::{apply_part, normalised, part_label, part_value, PartKind, PartRef};
use crate::prep::store;
use crate::prep::{KIND_ACTIVITY, KIND_KIT, STATUS_RUNNING};

/// The body of `PUT /api/prep-sessions/:id/turns/:turn_id/plan`: which part, the part as the
/// teacher began editing it and the part as edited (`index` only for a step).
#[derive(Debug, Deserialize)]
pub struct SavePart {
    #[serde(flatten)]
    pub part: PartRef,
    pub before: Value,
    pub after: Value,
}

const MSG_NOT_ACTIVITY: &str = "這一輪不是課堂活動。";
const MSG_NOT_DONE: &str = "課堂活動還沒有完成，還不能修改。";
const MSG_CHANGED: &str = "這一部分剛剛被改過了，請看過最新的內容再改。";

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
    kind: String,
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

    if turn.kind != KIND_ACTIVITY && turn.kind != KIND_KIT {
        return Err(AppError::bad_request(MSG_NOT_ACTIVITY));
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
        record["after"] = after_value;
        sqlx::query(
            "INSERT INTO teacher_decisions
                (ai_interaction_id, teacher_id, item_index, decision, revised_content)
             VALUES ($1, $2, 0, 'revise', $3)",
        )
        .bind(interaction_id)
        .bind(teacher_id)
        .bind(record.to_string())
        .execute(&mut *tx)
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
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(true)
}
