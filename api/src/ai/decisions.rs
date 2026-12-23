//! Typed research records for teacher responses to AI suggestions.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Adopt,
    Revise,
    Reject,
    Answer,
    Skip,
    NoResponse,
}

impl Decision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Adopt => "adopt",
            Self::Revise => "revise",
            Self::Reject => "reject",
            Self::Answer => "answer",
            Self::Skip => "skip",
            Self::NoResponse => "no_response",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::Adopt,
            Self::Revise,
            Self::Reject,
            Self::Answer,
            Self::Skip,
            Self::NoResponse,
        ]
        .into_iter()
        .find(|v| v.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    SourceProblem,
    CurriculumMismatch,
    NotFeasible,
    Unclear,
    BetterIdea,
    Other,
}

impl Reason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SourceProblem => "source_problem",
            Self::CurriculumMismatch => "curriculum_mismatch",
            Self::NotFeasible => "not_feasible",
            Self::Unclear => "unclear",
            Self::BetterIdea => "better_idea",
            Self::Other => "other",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::SourceProblem,
            Self::CurriculumMismatch,
            Self::NotFeasible,
            Self::Unclear,
            Self::BetterIdea,
            Self::Other,
        ]
        .into_iter()
        .find(|v| v.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Thumbs {
    Up,
    Down,
}

impl Thumbs {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Up, Self::Down]
            .into_iter()
            .find(|v| v.as_str() == value)
    }
}

pub struct NewDecision {
    pub interaction_id: i64,
    pub teacher_id: i64,
    pub item_index: i32,
    pub decision: Decision,
    pub revised_content: Option<String>,
    pub reason: Option<Reason>,
    pub reason_note: Option<String>,
    pub thumbs: Option<Thumbs>,
}

pub async fn record<'e, E: sqlx::PgExecutor<'e>>(executor: E, d: NewDecision) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO teacher_decisions
           (ai_interaction_id, teacher_id, item_index, decision, revised_content, reason, reason_note, thumbs)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(d.interaction_id)
    .bind(d.teacher_id)
    .bind(d.item_index)
    .bind(d.decision.as_str())
    .bind(d.revised_content)
    .bind(d.reason.map(Reason::as_str))
    .bind(d.reason_note)
    .bind(d.thumbs.map(Thumbs::as_str))
    .execute(executor)
    .await?;
    Ok(())
}

/// Records a decision that carries only a note; nothing without an interaction.
pub async fn record_note(
    db: impl sqlx::PgExecutor<'_>,
    interaction_id: Option<i64>,
    teacher_id: i64,
    decision: Decision,
    note: &str,
) -> sqlx::Result<()> {
    let Some(interaction_id) = interaction_id else {
        return Ok(());
    };
    record(
        db,
        NewDecision {
            interaction_id,
            teacher_id,
            item_index: 0,
            decision,
            revised_content: None,
            reason: None,
            reason_note: Some(note.into()),
            thumbs: None,
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_values_match_the_check_constraints() {
        for (value, expected) in [
            (Decision::Adopt, "adopt"),
            (Decision::Revise, "revise"),
            (Decision::Reject, "reject"),
            (Decision::Answer, "answer"),
            (Decision::Skip, "skip"),
            (Decision::NoResponse, "no_response"),
        ] {
            assert_eq!(value.as_str(), expected);
            assert_eq!(Decision::parse(expected), Some(value));
            assert_eq!(serde_json::to_value(value).unwrap(), expected);
        }
        for (value, expected) in [
            (Reason::SourceProblem, "source_problem"),
            (Reason::CurriculumMismatch, "curriculum_mismatch"),
            (Reason::NotFeasible, "not_feasible"),
            (Reason::Unclear, "unclear"),
            (Reason::BetterIdea, "better_idea"),
            (Reason::Other, "other"),
        ] {
            assert_eq!(value.as_str(), expected);
            assert_eq!(Reason::parse(expected), Some(value));
            assert_eq!(serde_json::to_value(value).unwrap(), expected);
        }
        for (value, expected) in [(Thumbs::Up, "up"), (Thumbs::Down, "down")] {
            assert_eq!(value.as_str(), expected);
            assert_eq!(Thumbs::parse(expected), Some(value));
            assert_eq!(serde_json::to_value(value).unwrap(), expected);
        }
    }
}
