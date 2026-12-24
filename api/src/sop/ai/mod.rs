//! The two validated AI stages of the lesson SOP, run as background jobs:
//! (a) passage analysis and (b) SIOP objectives linked to curriculum items.
//!
//! Why a job and not a request: one model call takes 15–50 s and now and then 200 s; with the
//! repair call that is more than a proxy keeps a request open. `POST` creates a
//! `lesson_sop_jobs` row and returns; the work happens in a spawned task and the browser polls.
//!
//! Designed around docs/LLM_VALIDATION.md:
//! * one stage per call, always with `max_tokens`;
//! * the gateway caches identical requests, so the repair call changes the request (higher
//!   temperature, the failed checks appended), and so does a teacher's later retry;
//! * paragraphs are split in code and the output is checked against them: paragraphs the model
//!   left out are asked for again, once;
//! * evidence must be a continuous piece of its paragraph: repaired once, then dropped;
//! * a curriculum code that was not offered is dropped, and curriculum text is only ever taken
//!   from the database.
//!
//! Every model call is its own `ai_interactions` row (attempt 2 has `retry_of`). What the
//! teacher sees is the checked and merged result; what was changed on the way is recorded in the
//! final row's `check_results.repairs`.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgPool;

use super::checks::{
    evaluate_analysis, evaluate_objectives, merge_analysis, AnalysisEval, ObjectivesEval,
};
use super::schemas::{self, AnalysisSuggestion, ObjectivesSuggestion, RawAnalysis, RawObjectives};
use super::stages;
use super::store::{self, Version};
use crate::ai::pipeline::{
    self, AiContextItem, AiResult, ContextList, InteractionMeta, Outcome, Source,
};
use crate::ai::LlmRequest;
use crate::audit::scaffold_id;
use crate::checks::{self, CheckResult};
use crate::curriculum::{self, CurriculumItem};
use crate::error::{AppError, AppResult};
use crate::generation::attempt::{
    attempt, finish_failure, finish_output, finish_output_cited, read_output, report_with,
    set_final, Attempt, Failure,
};
use crate::lesson_text::{numbered_passage, ObjectiveType, Paragraph};
use crate::materials::store::MaterialText;
use crate::prompts::{self, latest_required as prompt};
use crate::queue::handlers::REF_SOP_JOB;
use crate::teaching_context::{
    owned_lesson, resolved_profile, track_label, LessonRef, ResolvedProfile,
};
use crate::text::{clip_chars, labels_or, or_blank, NONE};
use crate::AppState;

pub const KEY_ANALYSIS: &str = "sop_passage_analysis";
pub const KEY_OBJECTIVES: &str = "sop_objectives";
pub const MODULE_ANALYSIS: &str = "sop_analysis";
pub const MODULE_OBJECTIVES: &str = "sop_objectives";
pub const SCAFFOLD_ANALYSIS: &str = "SC-SOP-ANALYSIS";
pub const SCAFFOLD_OBJECTIVES: &str = "SC-SOP-OBJECTIVES";

/// The analysis budget of a material of up to 30 paragraphs; a longer one gets more
/// ([`analysis_max_tokens`]).
pub const ANALYSIS_MAX_TOKENS: u32 = 6000;
/// The most one analysis call may write.
pub const ANALYSIS_MAX_TOKENS_CAP: u32 = 12000;

/// Output budget of the analysis of `paragraphs` paragraphs (one entry each).
pub fn analysis_max_tokens(paragraphs: usize) -> u32 {
    (1000 + 200 * paragraphs.min(200) as u32).clamp(ANALYSIS_MAX_TOKENS, ANALYSIS_MAX_TOKENS_CAP)
}
pub const OBJECTIVES_MAX_TOKENS: u32 = 4000;
/// Most suggestions of one kind a run for that kind keeps.
pub const KIND_MAX: usize = 3;
/// Most curriculum items put in front of the model.
pub const CURRICULUM_LIMIT: usize = 150;
const BASE_TEMPERATURE: f32 = 0.2;
/// Added for the repair call, so it is never the request the gateway has cached.
const REPAIR_TEMPERATURE_STEP: f32 = 0.4;

pub const MSG_STALE: &str = "這次請求中斷了（可能是系統剛更新）。請再按一次。";

/// What a job that waits in the AI queue is doing.
const PHASE_QUEUED: &str = "排隊中";
const PHASE_ANALYSIS: &str = "正在讀教材，逐段分析寫作特色";
const PHASE_ANALYSIS_REPAIR: &str = "有幾段沒有分析好，正在補上";
const PHASE_OBJECTIVES: &str = "正在依教材與班級特性想目標，並對照課綱";
const PHASE_OBJECTIVES_REPAIR: &str = "正在重新確認目標與課綱連結";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Analysis,
    Objectives,
    Goals,
    Tasks,
    Warmup,
    ExitTicket,
}

impl JobKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Analysis => "analysis",
            Self::Objectives => "objectives",
            Self::Goals => "goals",
            Self::Tasks => "tasks",
            Self::Warmup => "warmup",
            Self::ExitTicket => "exit_ticket",
        }
    }

    fn first_phase(self, scope: &Scope) -> &'static str {
        match (self, scope) {
            (Self::Objectives, Scope::Swap(_)) => stages::PHASE_SWAP,
            (Self::Goals, Scope::Paragraph { .. }) => stages::PHASE_REDO,
            (Self::Analysis, Scope::Paragraph { .. }) => stages::PHASE_REDO_ANALYSIS,
            (Self::Analysis, Scope::Item(_)) => stages::PHASE_REDO_OVERALL,
            (Self::Tasks, Scope::Item(_)) => stages::PHASE_REDO_BLOCK,
            (Self::Warmup, Scope::Item(r)) if r.index == stages::VOCABULARY_ITEM_INDEX => {
                stages::PHASE_REDO_VOCABULARY
            }
            (Self::Warmup, Scope::Item(_)) => stages::PHASE_REDO_WARMUP,
            (Self::ExitTicket, Scope::Item(_)) => stages::PHASE_REDO_EXIT,
            (Self::Analysis, _) => PHASE_ANALYSIS,
            (Self::Objectives, _) => PHASE_OBJECTIVES,
            (Self::Goals, _) => stages::PHASE_GOALS,
            (Self::Tasks, _) => stages::PHASE_TASKS,
            (Self::Warmup, _) => stages::PHASE_WARMUP,
            (Self::ExitTicket, _) => stages::PHASE_EXIT,
        }
    }
}

/// 換一個: the one suggestion of an objectives job to replace.
#[derive(Debug, Clone)]
pub struct Swap {
    pub parent_job_id: i64,
    /// The suggestion's `item_index` in the parent job's result.
    pub index: i32,
    pub kind: ObjectiveType,
    /// The suggestion being set aside (its text).
    pub declined: String,
    /// Objectives the new one must not repeat.
    pub avoid: Vec<String>,
}

/// 換一個 in steps 2 (the analysis of the whole text), 5, 6 and 7: the one suggestion of an
/// earlier job of the same stage to replace, as that job stored it.
#[derive(Debug, Clone)]
pub struct ItemRedo {
    pub parent_job_id: i64,
    /// The suggestion's `item_index` (as the teacher's decisions count it).
    pub index: i32,
    /// The suggestion being set aside, from the parent job's result (never from the request).
    pub declined: Value,
    /// The other suggestions of the parent job's result (the new one must not repeat them).
    pub others: Vec<Value>,
}

/// What part of a stage a job covers: all of it, or one suggestion (換一個, 這一段再建議一次).
#[derive(Debug, Clone)]
pub enum Scope {
    Whole,
    /// The whole objectives stage for one kind: 內容目標 first, then (once the teacher decided
    /// them) 語言目標 derived from them.
    Kind(ObjectiveType),
    Swap(Swap),
    /// One paragraph again (steps 2 and 4).
    Paragraph {
        parent_job_id: Option<i64>,
        paragraph_id: String,
    },
    Item(ItemRedo),
}

impl Scope {
    /// Part of the uniqueness of a running job: the whole stage is `""`.
    pub fn slot(&self) -> String {
        match self {
            Self::Whole | Self::Kind(_) => String::new(),
            Self::Swap(s) => format!("{}:{}", s.parent_job_id, s.index),
            Self::Paragraph { paragraph_id, .. } => format!("p:{paragraph_id}"),
            Self::Item(r) => format!("{}:{}", r.parent_job_id, r.index),
        }
    }

    pub fn item(&self) -> Option<&ItemRedo> {
        match self {
            Self::Item(r) => Some(r),
            _ => None,
        }
    }

    pub fn paragraph_id(&self) -> Option<&str> {
        match self {
            Self::Paragraph { paragraph_id, .. } => Some(paragraph_id),
            _ => None,
        }
    }

    fn parent(&self) -> Option<i64> {
        match self {
            Self::Whole | Self::Kind(_) => None,
            Self::Swap(s) => Some(s.parent_job_id),
            Self::Paragraph { parent_job_id, .. } => *parent_job_id,
            Self::Item(r) => Some(r.parent_job_id),
        }
    }

    fn params(&self) -> Option<Value> {
        match self {
            Self::Whole => None,
            Self::Kind(k) => Some(json!({ "only_type": k.label() })),
            Self::Swap(s) => Some(json!({
                "index": s.index, "type": s.kind.label(),
                // Counts only: the declined text is in the parent job's result.
                "avoid_count": s.avoid.len(),
            })),
            Self::Paragraph { paragraph_id, .. } => Some(json!({ "paragraph_id": paragraph_id })),
            // The declined suggestion is in the parent job's result.
            Self::Item(r) => Some(json!({ "index": r.index, "others_count": r.others.len() })),
        }
    }
}

mod jobs;
pub use jobs::{
    close_failed, item_of, job, latest_job, redo_jobs, run_queued, start, swap_of, Job, JobInput,
};
use jobs::{nos, not_shown};
pub(super) use jobs::{result_json, set_phase, Done};

mod analysis;
use analysis::run_analysis;

mod objectives;
pub(super) use objectives::analysis_summary;
use objectives::run_objectives;
