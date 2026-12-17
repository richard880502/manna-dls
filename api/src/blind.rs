//! 模型盲測 (#615): the rounds, their models and which model each new prep session gets.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::ai::AiSettings;
use crate::audit::log_usage;
use crate::error::{AppError, AppResult};

type When = DateTime<Utc>;

/// One model of a round, as the PI sees it.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RoundModel {
    pub id: i64,
    pub provider: String,
    pub model: String,
    pub settings: Value, // AiSettings::to_json
    pub weight: i32,
    pub stopped_at: Option<DateTime<Utc>>,
    pub sessions: i64, // prep sessions assigned to it
    pub teachers: i64, // distinct teachers among them
    pub test_latency_ms: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Round {
    pub id: i64,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub models: Vec<RoundModel>, // by position
}

/// What a prep session's turns run with.
#[derive(Debug, Clone, PartialEq)]
pub enum Comparison {
    /// Not in a round (made outside one): the platform's model, nothing recorded.
    None,
    /// Its model is still compared: these settings, recorded as `blind_model_id`.
    Compared { model_id: i64, settings: AiSettings },
    /// Its model was stopped or its round ended: the platform's model, recorded as `blind_excluded`.
    Excluded,
}

/// Picks the model a teacher gets: among the models whose count for this teacher, divided by its
/// weight, is lowest (so every teacher goes round all of them, in proportion), one at random.
/// `candidates`: (model id, weight >= 1, sessions of this teacher in this round with that model).
/// `roll` is a random number (any u64); `None` without candidates.
/// Compare count_a/weight_a with count_b/weight_b exactly as count_a * weight_b vs count_b *
/// weight_a (i64, no floats). Among the lowest, pick index `roll % n` of them in the order given.
pub fn pick(candidates: &[(i64, i32, i64)], roll: u64) -> Option<i64> {
    // (count, weight): a/wa < b/wb exactly when a·wb < b·wa, so no division.
    let usable = || {
        candidates
            .iter()
            .filter(|c| c.1 >= 1)
            .map(|&(id, weight, count)| (id, count, i64::from(weight)))
    };
    let (_, best_count, best_weight) =
        usable().reduce(|best, c| if c.1 * best.2 < best.1 * c.2 { c } else { best })?;
    let lowest: Vec<i64> = usable()
        .filter(|c| c.1 * best_weight == best_count * c.2)
        .map(|c| c.0)
        .collect();
    lowest.get((roll % lowest.len() as u64) as usize).copied()
}

/// The open round with its models (`None` when no round is open).
pub async fn open_round(db: &PgPool) -> AppResult<Option<Round>> {
    let id: Option<i64> = sqlx::query_scalar("SELECT id FROM blind_rounds WHERE ended_at IS NULL")
        .fetch_optional(db)
        .await?;
    let Some(id) = id else {
        return Ok(None);
    };
    Ok(Some(round(db, id).await?))
}

/// A round by id with its models (404 when missing).
pub async fn round(db: &PgPool, id: i64) -> AppResult<Round> {
    let head: Option<(i64, DateTime<Utc>, Option<DateTime<Utc>>)> =
        sqlx::query_as("SELECT id, started_at, ended_at FROM blind_rounds WHERE id = $1")
            .bind(id)
            .fetch_optional(db)
            .await?;
    let Some((id, started_at, ended_at)) = head else {
        return Err(AppError::not_found("找不到這個盲測回合。"));
    };
    let models = sqlx::query_as::<_, RoundModel>(
        "SELECT m.id, m.provider, m.model, m.settings, m.weight, m.stopped_at, t.latency_ms AS test_latency_ms,
                count(a.session_id) AS sessions, count(DISTINCT a.teacher_id) AS teachers
           FROM blind_round_models m JOIN blind_model_tests t ON t.id = m.test_id
           LEFT JOIN prep_session_models a ON a.model_id = m.id
          WHERE m.round_id = $1 GROUP BY m.id, t.latency_ms ORDER BY m.position",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    Ok(Round {
        id,
        started_at,
        ended_at,
        models,
    })
}

/// Assigns a model to a new prep session when a round is open and has models that are not
/// stopped; returns the model id (`None` when nothing was assigned). One transaction: lock the
/// teacher's row (`SELECT id FROM teachers WHERE id = $1 FOR UPDATE`) so two sessions created at
/// once count each other, read the open round's models that are not stopped with this teacher's
/// session count per model, `pick` with `rand::random::<u64>()`, insert into
/// `prep_session_models`, and `log_usage(&mut *tx, teacher_id, "blind_model_assigned",
/// json!({"session_id", "round_id", "model_id"}))`. The log payload holds ids only, never the
/// model's name.
pub async fn assign(db: &PgPool, session_id: i64, teacher_id: i64) -> AppResult<Option<i64>> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT id FROM teachers WHERE id = $1 FOR UPDATE")
        .bind(teacher_id)
        .execute(&mut *tx)
        .await?;
    let round_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM blind_rounds WHERE ended_at IS NULL")
            .fetch_optional(&mut *tx)
            .await?;
    let Some(round_id) = round_id else {
        tx.commit().await?;
        return Ok(None);
    };
    let candidates: Vec<(i64, i32, i64)> = sqlx::query_as(
        "SELECT m.id, m.weight, count(a.session_id) FROM blind_round_models m
           LEFT JOIN prep_session_models a ON a.model_id = m.id AND a.teacher_id = $2
          WHERE m.round_id = $1 AND m.stopped_at IS NULL GROUP BY m.id ORDER BY m.position",
    )
    .bind(round_id)
    .bind(teacher_id)
    .fetch_all(&mut *tx)
    .await?;
    let Some(model_id) = pick(&candidates, rand::random::<u64>()) else {
        tx.commit().await?;
        return Ok(None);
    };
    sqlx::query(
        "INSERT INTO prep_session_models (session_id, round_id, model_id, teacher_id)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(session_id)
    .bind(round_id)
    .bind(model_id)
    .bind(teacher_id)
    .execute(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "blind_model_assigned",
        json!({ "session_id": session_id, "round_id": round_id, "model_id": model_id }),
    )
    .await?;
    tx.commit().await?;
    Ok(Some(model_id))
}

/// What the session's turns run with now (see [`Comparison`]): its row in `prep_session_models`
/// joined with its model and round; `Compared` when the model is not stopped and the round not
/// ended (settings from `AiSettings::from_json`; a value that does not parse counts as
/// `Excluded`).
pub async fn for_session(db: &PgPool, session_id: i64) -> AppResult<Comparison> {
    let row: Option<(i64, Value, Option<When>, Option<When>)> = sqlx::query_as(
        "SELECT a.model_id, m.settings, m.stopped_at, r.ended_at
           FROM prep_session_models a
           JOIN blind_round_models m ON m.id = a.model_id
           JOIN blind_rounds r ON r.id = a.round_id
          WHERE a.session_id = $1",
    )
    .bind(session_id)
    .fetch_optional(db)
    .await?;
    let Some((model_id, settings, stopped_at, ended_at)) = row else {
        return Ok(Comparison::None);
    };
    if stopped_at.is_some() || ended_at.is_some() {
        return Ok(Comparison::Excluded);
    }
    match AiSettings::from_json(&settings) {
        Some(settings) => Ok(Comparison::Compared { model_id, settings }),
        None => Ok(Comparison::Excluded),
    }
}

/// Records on the turn what it runs with: `blind_model_id` for `Compared`, `blind_excluded = true`
/// for `Excluded`, nothing for `None`.
pub async fn mark_turn(db: &PgPool, turn_id: i64, comparison: &Comparison) -> AppResult<()> {
    match comparison {
        Comparison::None => Ok(()),
        Comparison::Compared { model_id, .. } => {
            sqlx::query("UPDATE prep_turns SET blind_model_id = $1 WHERE id = $2")
                .bind(model_id)
                .bind(turn_id)
                .execute(db)
                .await?;
            Ok(())
        }
        Comparison::Excluded => {
            sqlx::query("UPDATE prep_turns SET blind_excluded = true WHERE id = $1")
                .bind(turn_id)
                .execute(db)
                .await?;
            Ok(())
        }
    }
}

/// Whether the session's new turns are compared (the page shows a one-line notice):
/// `for_session` is `Compared`.
pub async fn comparing(db: &PgPool, session_id: i64) -> AppResult<bool> {
    Ok(matches!(
        for_session(db, session_id).await?,
        Comparison::Compared { .. }
    ))
}

/// Records a model test (the 模型盲測 card's 測試), passed or not; returns its id.
pub async fn record_test(
    db: &PgPool,
    actor_id: i64,
    settings: &Value,
    result: &Result<i32, String>,
) -> AppResult<i64> {
    let (ok, latency_ms, message) = match result {
        Ok(ms) => (true, Some(*ms), None),
        Err(why) => (false, None, Some(why.as_str())),
    };
    Ok(sqlx::query_scalar(
        "INSERT INTO blind_model_tests (actor_id, settings, ok, latency_ms, message)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(actor_id)
    .bind(settings)
    .bind(ok)
    .bind(latency_ms)
    .bind(message)
    .fetch_one(db)
    .await?)
}

/// A recorded test as a new round reads it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TestRow {
    pub id: i64,
    pub ok: bool,
    pub settings: Value,
    /// Made in the last 60 minutes.
    pub fresh: bool,
}

pub async fn tests(db: &PgPool, ids: &[i64]) -> AppResult<Vec<TestRow>> {
    Ok(sqlx::query_as(
        "SELECT id, ok, settings, created_at > now() - interval '60 minutes' AS fresh
           FROM blind_model_tests WHERE id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(db)
    .await?)
}

/// One model of a round about to start, from its passing test.
#[derive(Debug, Clone)]
pub struct NewModel {
    pub test_id: i64,
    pub settings: Value,
    pub provider: String,
    pub model: String,
    pub weight: i32,
}

pub const MSG_ROUND_OPEN: &str = "已經有一輪盲測在進行，要先結束才能開始新的一輪。";

/// Starts a round with these models (in this order) and logs `blind_round_started`; 409 while
/// another round is open. Returns the round's id.
pub async fn start(db: &PgPool, actor_id: i64, models: &[NewModel]) -> AppResult<i64> {
    let mut tx = db.begin().await?;
    let round_id: i64 =
        sqlx::query_scalar("INSERT INTO blind_rounds (started_by) VALUES ($1) RETURNING id")
            .bind(actor_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(db) if db.is_unique_violation() => {
                    AppError::Conflict(MSG_ROUND_OPEN.to_string())
                }
                other => AppError::from(other),
            })?;
    let mut listed = Vec::with_capacity(models.len());
    for (position, m) in models.iter().enumerate() {
        let model_id: i64 = sqlx::query_scalar(
            "INSERT INTO blind_round_models
                (round_id, position, settings, provider, model, weight, test_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
        )
        .bind(round_id)
        .bind(position as i32)
        .bind(&m.settings)
        .bind(&m.provider)
        .bind(&m.model)
        .bind(m.weight)
        .bind(m.test_id)
        .fetch_one(&mut *tx)
        .await?;
        listed.push(json!({ "model_id": model_id, "provider": m.provider,
                            "model": m.model, "weight": m.weight }));
    }
    log_usage(
        &mut *tx,
        actor_id,
        "blind_round_started",
        json!({ "round_id": round_id, "models": listed }),
    )
    .await?;
    tx.commit().await?;
    Ok(round_id)
}

/// Stops one model of an open round and logs `blind_model_stopped`: 404 when the model is not in
/// that round, 409 when the round has ended or the model is already stopped.
pub async fn stop_model(db: &PgPool, actor_id: i64, round_id: i64, model_id: i64) -> AppResult<()> {
    let mut tx = db.begin().await?;
    let current: Option<(Option<When>, Option<When>)> = sqlx::query_as(
        "SELECT r.ended_at, m.stopped_at FROM blind_rounds r
           JOIN blind_round_models m ON m.round_id = r.id
          WHERE r.id = $1 AND m.id = $2 FOR UPDATE OF m",
    )
    .bind(round_id)
    .bind(model_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (ended, stopped) = current.ok_or_else(|| {
        AppError::NotFound(format!(
            "這個模型不在第 {round_id} 輪盲測的名單裡，請重新整理名單。"
        ))
    })?;
    if ended.is_some() {
        return Err(AppError::Conflict(format!(
            "第 {round_id} 輪盲測已經結束了，不能停用模型。"
        )));
    }
    if stopped.is_some() {
        return Err(AppError::Conflict(
            "這個模型已經停用了，不需要再停用一次。".to_string(),
        ));
    }
    sqlx::query("UPDATE blind_round_models SET stopped_at = now(), stopped_by = $2 WHERE id = $1")
        .bind(model_id)
        .bind(actor_id)
        .execute(&mut *tx)
        .await?;
    log_usage(
        &mut *tx,
        actor_id,
        "blind_model_stopped",
        json!({ "round_id": round_id, "model_id": model_id }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Ends a round and logs `blind_round_ended`: 404 for an unknown round, 409 when it has ended.
pub async fn end(db: &PgPool, actor_id: i64, round_id: i64) -> AppResult<()> {
    round(db, round_id).await?;
    let mut tx = db.begin().await?;
    let ended: Option<When> = sqlx::query_scalar(
        "UPDATE blind_rounds SET ended_at = now(), ended_by = $2
          WHERE id = $1 AND ended_at IS NULL RETURNING ended_at",
    )
    .bind(round_id)
    .bind(actor_id)
    .fetch_optional(&mut *tx)
    .await?;
    if ended.is_none() {
        return Err(AppError::Conflict(format!(
            "第 {round_id} 輪盲測已經結束了，不需要再結束一次。"
        )));
    }
    log_usage(
        &mut *tx,
        actor_id,
        "blind_round_ended",
        json!({ "round_id": round_id }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::pick;

    #[test]
    fn no_candidates_is_none() {
        assert_eq!(pick(&[], 3), None);
    }

    #[test]
    fn ties_are_broken_by_the_roll() {
        let candidates = [(11i64, 1i32, 0i64), (22i64, 1i32, 0i64)];
        assert_eq!(pick(&candidates, 0), Some(11));
        assert_eq!(pick(&candidates, 1), Some(22));
        assert_eq!(pick(&candidates, 2), Some(11));
    }

    #[test]
    fn zero_counts_tie_whatever_the_weights() {
        let candidates = [(11i64, 2i32, 0i64), (22i64, 1i32, 0i64)];
        assert_eq!(pick(&candidates, 0), Some(11));
        assert_eq!(pick(&candidates, 1), Some(22));
    }

    #[test]
    fn weights_are_respected_over_a_sequence() {
        let ids = [11i64, 22i64];
        let weights = [3i32, 1i32];
        let mut counts = [0i64; 2];
        for roll in [0u64, 0, 0, 0, 1, 0, 0, 0] {
            let candidates: Vec<(i64, i32, i64)> =
                (0..2).map(|i| (ids[i], weights[i], counts[i])).collect();
            let picked = pick(&candidates, roll).expect("a candidate");
            let at = ids
                .iter()
                .position(|&id| id == picked)
                .expect("one of the candidates");
            counts[at] += 1;
        }
        assert_eq!(counts, [6, 2]);
    }
}
