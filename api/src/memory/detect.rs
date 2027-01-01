//! Noticing a lasting preference in what the teacher types to Manna, so that she can be asked
//! 「要記住這個習慣嗎？」 with one tap. Never silent: this only proposes a candidate
//! ([`super::candidates`]); remembering needs her confirmation.
//!
//! Only text the teacher typed as an instruction is looked at (a message, a revise instruction,
//! the worksheet request) and only while the PI's research switch is on. A cheap deterministic
//! prefilter ([`looks_persistent`]) decides whether the text goes to the model at all. The model
//! call runs in the background with the model pinned for the work it came with, and is logged
//! as its own `ai_interactions` row with the source.
use std::future::Future;
use std::pin::Pin;

use super::candidates::{self, Source};
use super::extraction::{self, MAX_INPUT_CHARS};
use super::persistent::looks_persistent;
use super::{list, CUSTOM, MAX_ACTIVE};
use crate::audit::log_usage;
use crate::error::AppResult;
use crate::text::collapse_ws;
use crate::AppState;

/// Suggestions waiting for an answer in one conversation or worksheet: past this nothing new is
/// proposed there. Not per teacher: suggestions left open in yesterday's conversation must not
/// keep today's from being asked.
const MAX_PENDING: i64 = 5;

/// How long the same words are not asked about again, wherever they are typed.
const REPEAT_WINDOW: &str = "15 minutes";

/// Digest of the text (whitespace-normalised): the same words are not asked about twice.
fn digest(text: &str) -> String {
    crate::auth::sha256_hex(collapse_ws(text))
}

type Job = Pin<Box<dyn Future<Output = AppResult<()>> + Send>>;

/// Look at what the teacher typed, in the background. Returns at once; never fails the request
/// it hangs off. Does nothing unless the research switch is on, AI is on, and the text passes
/// the prefilter.
pub async fn spawn(state: &AppState, teacher_id: i64, source: Source, text: &str) {
    let text: String = text.trim().chars().take(MAX_INPUT_CHARS).collect();
    // The model the work (turn, revision) started with, even if the PI switches meanwhile.
    let work = {
        let state = state.clone();
        let source = source.clone();
        async move { detect(&state, teacher_id, &source, &text).await }
    };
    let job: Job = match &source {
        Source::PrepTurn { turn_id, .. } => Box::pin(
            state
                .ai
                .in_turn(*turn_id, || state.ai.outside_comparison())
                .scope(work),
        ),
        _ => Box::pin(state.ai.outside_comparison().scope(work)),
    };
    tokio::spawn(async move {
        // A panic or failure stays here: the teacher's request has already been answered.
        let _ = crate::jobs::run("memory_detect", teacher_id, job).await;
    });
}

/// The detection itself (awaited by tests): extract, check and store a candidate per habit.
pub async fn detect(
    state: &AppState,
    teacher_id: i64,
    source: &Source,
    text: &str,
) -> AppResult<()> {
    let db = &state.db;
    if !state.ai.active().enabled() || !crate::settings::teacher_memory_enabled(db).await? {
        return Ok(());
    }
    let wide = crate::settings::wide_memory_detection(db).await?;
    let hit = if wide {
        looks_persistent(text)
    } else {
        super::persistent::legacy(text)
    };
    if !hit {
        return Ok(());
    }
    candidates::sweep_expired(db, teacher_id).await?;
    let digest = digest(text);
    let (session, worksheet) = source.place();
    // A dismissal covers paraphrases too. An edit also sets cancelled_at,
    // so distinguish them by the decision recorded in the same transaction.
    let repeated: bool = sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM memory_candidates c WHERE c.teacher_id=$1 AND
          ((c.source_digest=$2 AND c.created_at > clock_timestamp() - interval '{REPEAT_WINDOW}')
            OR ($5 AND c.prep_session_id IS NOT DISTINCT FROM $3
              AND c.worksheet_id IS NOT DISTINCT FROM $4
              AND ((c.source_digest=$2 AND c.created_at > clock_timestamp() - interval '24 hours')
                OR (c.cancelled_at IS NOT NULL AND EXISTS (
                  SELECT 1 FROM teacher_decisions d WHERE d.ai_interaction_id=c.interaction_id
                    AND d.decision='reject' AND d.reason_note='dismissed'))))))"
    ))
    .bind(teacher_id)
    .bind(&digest)
    .bind(session)
    .bind(worksheet)
    .bind(wide)
    .fetch_one(db)
    .await?;
    let pending: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM memory_candidates WHERE teacher_id=$1 AND source <> 'manual'
          AND confirmed_at IS NULL AND cancelled_at IS NULL
          AND created_at > clock_timestamp() - interval '{}'
          AND (NOT $4 OR (prep_session_id IS NOT DISTINCT FROM $2 AND worksheet_id IS NOT DISTINCT FROM $3))",
        candidates::LIFETIME
    ))
    .bind(teacher_id)
    .bind(session)
    .bind(worksheet)
    .bind(wide)
    .fetch_one(db)
    .await?;
    if repeated || pending >= MAX_PENDING {
        return Ok(());
    }
    let outcome = extraction::run(state, teacher_id, text, source).await?;
    let mut verdict = if outcome.reasons == ["not_persistent"] {
        "not_persistent"
    } else if outcome.status == "shown" || outcome.status == "blocked" {
        "refused"
    } else {
        "failed"
    };
    let active = list(db, teacher_id, false).await?;
    let mut offered = 0;
    for p in &outcome.habits {
        let already = active.iter().any(|m| {
            m.kind == p.kind
                && if p.kind == CUSTOM {
                    m.statement == p.statement && m.scope == p.scope
                } else {
                    m.value == p.value
                }
        });
        let full = p.replaces_id.is_none() && active.len() as i64 >= MAX_ACTIVE;
        if already || full {
            if offered == 0 {
                verdict = if already {
                    "already_active"
                } else {
                    "limit_reached"
                };
            }
            continue;
        }
        if pending + offered >= MAX_PENDING {
            break;
        }
        candidates::create(
            db,
            teacher_id,
            p,
            outcome.interaction_id,
            source,
            Some(&digest),
        )
        .await?;
        offered += 1;
        verdict = "candidate";
    }
    log_usage(
        db,
        teacher_id,
        "memory_detection_run",
        serde_json::json!({"source": source.code(), "verdict": verdict,
            "offered": offered, "reasons": outcome.reasons, "interaction_id": outcome.interaction_id}),
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_ignores_spacing() {
        assert_eq!(digest("之後  選擇題\n三個"), digest("之後 選擇題 三個"));
        assert_ne!(digest("之後選擇題三個"), digest("之後選擇題四個"));
    }
}
