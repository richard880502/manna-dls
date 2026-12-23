//! 滿意度調查 (#616): one rating per rated result turn — a 1–5 score, reason codes, an optional
//! comment, or a skip. A turn is rated only when it ran with a compared model, is `done` and is a
//! result kind (學習單／評量／理解／分級學習單／課堂活動／教學套件).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;

use super::kind::TurnKind;
use super::store;
use super::STATUS_DONE;
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};
use crate::AppState;

/// The reason codes, in the order the web shows them.
pub const REASONS: [&str; 6] = [
    "difficulty",
    "wrong_content",
    "off_text",
    "not_as_asked",
    "format",
    "too_slow",
];

const MSG_TURN_NOT_FOUND: &str = "找不到這個輪次。";
const MSG_NOT_RATEABLE: &str = "這個結果不需要評分。";
const MSG_SCORE: &str = "分數要是 1 到 5。";
const MSG_COMMENT: &str = "留言最多 500 字。";

/// A turn's rating, as the API sends it (no model name, no model id).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Rating {
    pub score: Option<i16>,
    pub reasons: Vec<String>,
    pub comment: Option<String>,
    pub skipped: bool,
    pub worksheet_version_no: Option<i32>,
}

/// The body of `PUT …/rating`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveRating {
    pub score: i16,
    #[serde(default)]
    pub reasons: Vec<String>,
    #[serde(default)]
    pub comment: Option<String>,
}

/// Whether a turn's result can be rated: a compared, `done` result turn.
pub fn rateable(kind: TurnKind, status: &str, compared: bool) -> bool {
    compared
        && status == STATUS_DONE
        && matches!(
            kind,
            TurnKind::Worksheet
                | TurnKind::Assessment
                | TurnKind::Comprehension
                | TurnKind::Tiered
                | TurnKind::Vocabulary
                | TurnKind::Pattern
                | TurnKind::Activity
                | TurnKind::Kit
        )
}

#[derive(sqlx::FromRow)]
struct RatingRow {
    turn_id: i64,
    score: Option<i16>,
    reasons: Vec<String>,
    comment: Option<String>,
    skipped: bool,
    worksheet_version_no: Option<i32>,
}

impl From<RatingRow> for Rating {
    fn from(r: RatingRow) -> Self {
        Self {
            score: r.score,
            reasons: r.reasons,
            comment: r.comment,
            skipped: r.skipped,
            worksheet_version_no: r.worksheet_version_no,
        }
    }
}

#[derive(sqlx::FromRow)]
struct TurnLite {
    #[sqlx(try_from = "String")]
    kind: TurnKind,
    status: String,
    worksheet_id: Option<i64>,
    blind_model_id: Option<i64>,
}

const RATING_COLS: &str = "turn_id, score, reasons, comment, \
     (skipped_at IS NOT NULL AND score IS NULL) AS skipped, worksheet_version_no";

/// The turns' ratings, read once for all of them.
pub async fn for_turns(db: &PgPool, turn_ids: &[i64]) -> AppResult<HashMap<i64, Rating>> {
    if turn_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<RatingRow> = sqlx::query_as(&format!(
        "SELECT {RATING_COLS} FROM prep_turn_ratings WHERE turn_id = ANY($1)"
    ))
    .bind(turn_ids)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.turn_id, r.into())).collect())
}

async fn read(db: &PgPool, turn_id: i64) -> AppResult<Rating> {
    let row: RatingRow = sqlx::query_as(&format!(
        "SELECT {RATING_COLS} FROM prep_turn_ratings WHERE turn_id = $1"
    ))
    .bind(turn_id)
    .fetch_one(db)
    .await?;
    Ok(row.into())
}

/// The turn's kind and worksheet id, after the owner check; 404 when the session or the turn is
/// not the teacher's, 409 when the turn is not rateable.
async fn rateable_turn(
    db: &PgPool,
    teacher_id: i64,
    session_id: i64,
    turn_id: i64,
) -> AppResult<(TurnKind, Option<i64>)> {
    store::owned(db, session_id, teacher_id).await?;
    let turn: TurnLite = sqlx::query_as(
        "SELECT kind, status, worksheet_id, blind_model_id FROM prep_turns
          WHERE id = $1 AND session_id = $2",
    )
    .bind(turn_id)
    .bind(session_id)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(MSG_TURN_NOT_FOUND))?;
    if !rateable(turn.kind, &turn.status, turn.blind_model_id.is_some()) {
        return Err(AppError::Conflict(MSG_NOT_RATEABLE.to_string()));
    }
    Ok((turn.kind, turn.worksheet_id))
}

/// `POST …/rating/shown`: records that the question was first shown (once per turn).
pub async fn shown(
    state: &AppState,
    teacher_id: i64,
    session_id: i64,
    turn_id: i64,
) -> AppResult<Rating> {
    rateable_turn(&state.db, teacher_id, session_id, turn_id).await?;
    sqlx::query(
        "INSERT INTO prep_turn_ratings (turn_id, teacher_id) VALUES ($1, $2)
         ON CONFLICT (turn_id) DO NOTHING",
    )
    .bind(turn_id)
    .bind(teacher_id)
    .execute(&state.db)
    .await?;
    read(&state.db, turn_id).await
}

/// `PUT …/rating`: saves the teacher's score, reasons and comment.
pub async fn save(
    state: &AppState,
    teacher_id: i64,
    session_id: i64,
    turn_id: i64,
    body: SaveRating,
) -> AppResult<Rating> {
    let (_, worksheet_id) = rateable_turn(&state.db, teacher_id, session_id, turn_id).await?;
    if !(1..=5).contains(&body.score) {
        return Err(AppError::bad_request(MSG_SCORE));
    }
    for code in &body.reasons {
        if !REASONS.contains(&code.as_str()) {
            return Err(AppError::bad_request(format!("不認得的原因：{code}")));
        }
    }
    // Deduplicated, in the order of [`REASONS`].
    let mut reasons: Vec<String> = Vec::new();
    for want in REASONS {
        if body.reasons.iter().any(|code| code.as_str() == want) {
            reasons.push(want.to_string());
        }
    }
    let comment = body
        .comment
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string);
    if comment.as_ref().is_some_and(|c| c.chars().count() > 500) {
        return Err(AppError::bad_request(MSG_COMMENT));
    }
    let version_no: Option<i32> = match worksheet_id {
        Some(id) => {
            sqlx::query_scalar(
                "SELECT max(version_no) FROM worksheet_versions WHERE worksheet_id = $1",
            )
            .bind(id)
            .fetch_optional(&state.db)
            .await?
        }
        None => None,
    };
    sqlx::query(
        "INSERT INTO prep_turn_ratings
             (turn_id, teacher_id, score, reasons, comment, worksheet_version_no, rated_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, now(), now())
         ON CONFLICT (turn_id) DO UPDATE SET
            score = EXCLUDED.score,
            reasons = EXCLUDED.reasons,
            comment = EXCLUDED.comment,
            worksheet_version_no = EXCLUDED.worksheet_version_no,
            rated_at = COALESCE(prep_turn_ratings.rated_at, now()),
            updated_at = now(),
            skipped_at = NULL",
    )
    .bind(turn_id)
    .bind(teacher_id)
    .bind(body.score)
    .bind(&reasons)
    .bind(&comment)
    .bind(version_no)
    .execute(&state.db)
    .await?;
    let rating = read(&state.db, turn_id).await?;
    log_usage(
        &state.db,
        teacher_id,
        "prep_turn_rated",
        json!({
            "session_id": session_id,
            "turn_id": turn_id,
            "score": rating.score,
            "reasons": rating.reasons,
            "commented": rating.comment.is_some(),
            "skipped": false,
        }),
    )
    .await?;
    Ok(rating)
}

/// `POST …/rating/skip`: the teacher skips this turn (keeps any score already saved).
pub async fn skip(
    state: &AppState,
    teacher_id: i64,
    session_id: i64,
    turn_id: i64,
) -> AppResult<Rating> {
    rateable_turn(&state.db, teacher_id, session_id, turn_id).await?;
    sqlx::query(
        "INSERT INTO prep_turn_ratings (turn_id, teacher_id, skipped_at, updated_at)
         VALUES ($1, $2, now(), now())
         ON CONFLICT (turn_id) DO UPDATE SET
            skipped_at = now(),
            updated_at = now()",
    )
    .bind(turn_id)
    .bind(teacher_id)
    .execute(&state.db)
    .await?;
    let rating = read(&state.db, turn_id).await?;
    log_usage(
        &state.db,
        teacher_id,
        "prep_turn_rated",
        json!({
            "session_id": session_id,
            "turn_id": turn_id,
            "score": rating.score,
            "reasons": rating.reasons,
            "commented": rating.comment.is_some(),
            "skipped": true,
        }),
    )
    .await?;
    Ok(rating)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_kinds_when_done_and_compared() {
        for kind in [
            TurnKind::Worksheet,
            TurnKind::Assessment,
            TurnKind::Comprehension,
            TurnKind::Tiered,
            TurnKind::Vocabulary,
            TurnKind::Pattern,
            TurnKind::Activity,
            TurnKind::Kit,
        ] {
            assert!(rateable(kind, STATUS_DONE, true), "{kind:?}");
        }
    }

    #[test]
    fn other_turns_are_not_rated() {
        for kind in [
            TurnKind::Chat,
            TurnKind::Ask,
            TurnKind::Revise,
            TurnKind::Resources,
        ] {
            assert!(!rateable(kind, STATUS_DONE, true), "{kind:?}");
        }
        assert!(!rateable(TurnKind::Kit, "running", true));
        assert!(!rateable(TurnKind::Kit, STATUS_DONE, false));
    }
}
