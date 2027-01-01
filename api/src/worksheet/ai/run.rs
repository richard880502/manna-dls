//! What a run works with: the loaded input and the context built from it.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use sqlx::PgPool;

use crate::ai::pipeline::{AiContextItem, ContextList};
use crate::error::AppResult;
use crate::memory::class_relevance::{Part, Step};
use crate::objectives::LABEL_COMBINED;
use crate::progress::{self, Tracker};
use crate::teaching_context::{owned_lesson, resolved_profile, track_label};
use crate::text::{clip_chars, counted};
use crate::unit_core::{self, WorksheetCore};
use crate::vocabulary;
use crate::worksheet::checks::{self, Candidate};
use crate::worksheet::schemas::RawExitItem;
use crate::worksheet::store::{self, Worksheet};
use crate::worksheet::{student_tasks, BlockKind, ClassDesign, Content, Objective, ANSWER_FORMATS};
use crate::AppState;

use super::{key_word_candidates, mark_outcome, Close, MAX_CANDIDATES, REQUEST_HEADING};

pub(super) const BASE_TEMPERATURE: f32 = 0.2;

// ---------------------------------------------------------------- what a run works with

/// Loaded while the request is still there to answer with a 4xx.
pub struct RunInput {
    pub worksheet: Worksheet,
    pub content: Content,
    pub track: String,
    /// The class profile sent to the model, and what to call it in 「Manna 已帶入的資訊」.
    pub class_profile: String,
    pub class_profile_label: String,
    pub class_snapshot: Value,
    /// The unit of the worksheet's lesson, which its AI calls are recorded under.
    pub unit_id: Option<i64>,
    /// The 單元想法 (CoRe) the blocks are designed with; `None` without a unit
    /// ([`unit_core::unit_of_worksheet`]) or without an answer.
    pub core: Option<WorksheetCore>,
    /// The kinds of block this run's worksheet has: its enabled blocks, or what a whole
    /// generation is about to make (`Pipeline::block_kinds`; the stored sheet is still empty).
    pub block_kinds: Vec<BlockKind>,
    /// Whether the run writes a 句型學習單 (`pattern_sheet::begin_sheet`).
    pub pattern_sheet: bool,
}

impl RunInput {
    /// What a generation of the worksheet works with, for the teacher who owns it.
    pub async fn load(
        db: &PgPool,
        teacher_id: i64,
        track: &str,
        worksheet_id: i64,
    ) -> AppResult<RunInput> {
        let ws = store::owned(db, worksheet_id, teacher_id).await?;
        let content = store::latest(db, ws.id).await?.content;
        let lesson = match ws.lesson_id {
            Some(lesson_id) => owned_lesson(db, lesson_id, teacher_id).await.ok(),
            None => None,
        };
        let unit_profile = lesson
            .as_ref()
            .map(|l| l.unit_class_profile.clone())
            .unwrap_or_default();
        let profile = resolved_profile(db, teacher_id, ws.class_id, &unit_profile).await?;
        let core_unit = unit_core::unit_of_worksheet(db, ws.id).await?;
        let core = unit_core::for_worksheet(db, teacher_id, core_unit).await?;
        Ok(RunInput {
            block_kinds: content
                .blocks
                .iter()
                .filter(|b| b.enabled)
                .map(|b| b.kind)
                .collect(),
            pattern_sheet: false,
            content,
            track: track.to_string(),
            class_profile: profile.text.clone(),
            class_profile_label: profile.context_label(),
            class_snapshot: profile.snapshot(),
            unit_id: lesson.map(|l| l.unit_id),
            core,
            worksheet: ws,
        })
    }
}

pub(super) struct Run {
    pub(super) class_memory: crate::memory::class_prep::Carried,
    pub(super) state: AppState,
    pub(super) input: RunInput,
    pub(super) run_no: i32,
    pub(super) temperature: f32,
    pub(super) paragraphs: Vec<String>,
    /// The paragraphs as one text, joined once.
    pub(super) passage: String,
    /// (code sent to the model, objective)
    pub(super) objectives: Vec<(String, Objective)>,
    pub(super) candidates: Vec<Candidate>,
    /// The word list, for the levels of the task words (SIOP V2).
    pub(super) lexicon: Option<Arc<vocabulary::Lexicon>>,
    /// Annotations of the material the teacher marked 「提供給 AI」, as prompt text ("" if none).
    pub(super) ai_notes: String,
    pub(super) ai_notes_count: usize,
    /// The worksheet's 內容目標 and 語言目標 (the two fields and a lesson's), for the prompts
    /// that take them as text.
    pub(super) teacher: crate::objectives::TeacherObjectives,
    /// 「教師的要求」, trimmed ("" if none).
    pub(super) request: String,
    /// The last step's job: kept open until the result is saved.
    pub(super) hold: Option<i64>,
    /// The picture-slot rules appended to the steps that write blocks ("" while pictures are
    /// off: those steps then ask for no `image_slots`, as before).
    pub(super) slot_rules: String,
    /// How this run arranges the work for the class ([`super::class_design`]). A regeneration
    /// starts with the stored one.
    pub(super) class_design: Option<ClassDesign>,
    /// The run's steps as the teacher reads them (docs/API.md「產生進度」).
    pub(super) progress: Arc<Tracker>,
}

impl Run {
    /// Reads what the run works with (the progress' 「讀教材」, done when this returns).
    pub(super) async fn new(
        state: &AppState,
        input: RunInput,
        run_no: i32,
        hold: Option<i64>,
        progress: Arc<Tracker>,
    ) -> AppResult<Self> {
        let earlier: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT run_no) FROM worksheet_jobs WHERE worksheet_id = $1 AND run_no < $2",
        )
        .bind(input.worksheet.id)
        .bind(run_no)
        .fetch_one(&state.db)
        .await?;
        let paragraphs: Vec<String> = input
            .worksheet
            .material
            .paragraphs
            .iter()
            .map(|p| p.text.clone())
            .collect();
        // The two fields are the worksheet's objectives too (G1): a worksheet stored before they
        // went into `content.objectives` gets them now.
        let current =
            crate::objectives::ensured(&input.content.objectives, &input.worksheet.settings);
        let teacher = crate::objectives::TeacherObjectives::from_worksheet(&current);
        let objectives = current
            .iter()
            .filter(|o| !o.text.trim().is_empty() || !o.student_facing_en.trim().is_empty())
            .enumerate()
            .map(|(i, o)| (format!("O{}", i + 1), o.clone()))
            .collect();
        let lexicon = crate::vocabulary::active(state).await?;
        let (candidates, _) = key_word_candidates(
            &paragraphs,
            lexicon.as_deref(),
            &input.worksheet.brief.vocabulary,
            MAX_CANDIDATES,
        );
        let notes = match input.worksheet.material.source.material_id {
            Some(material_id) => {
                crate::materials::annotations::shared_with_ai(
                    &state.db,
                    input.worksheet.teacher_id,
                    material_id,
                )
                .await?
            }
            None => Vec::new(),
        };
        let slot_rules = if state.images.enabled() {
            crate::prompts::latest(&state.db, crate::worksheet::images::SLOTS_RULES_KEY)
                .await?
                .map(|p| p.system_text.trim().to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        // Notes the teacher left on this worksheet for Manna (逐區修改的註記): a new generation
        // reads the open ones too, under their own heading.
        let ws_notes = crate::worksheet::comments::open_for_ai(
            &state.db,
            input.worksheet.id,
            input.worksheet.teacher_id,
            &input.content,
        )
        .await?;
        let ai_notes = [
            crate::materials::annotations::ai_context_block(&notes),
            crate::worksheet::comments::generation_block(&ws_notes, &input.content),
        ]
        .into_iter()
        .filter(|b| !b.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
        // No picture rules: no block asks for a picture, so none is drawn.
        if slot_rules.is_empty() {
            progress.skip(progress::PICTURES).await;
        }
        progress.done(progress::READ).await;
        let parts: Vec<Part> = input
            .block_kinds
            .iter()
            .map(|kind| match kind {
                BlockKind::Warmup => Part::Warmup,
                BlockKind::Activity => Part::Activity,
                BlockKind::ExitTicket => Part::ExitTicket,
            })
            .collect();
        let memory_step = if input.pattern_sheet {
            Step::PatternSheet(&parts)
        } else {
            Step::Worksheet(&parts)
        };
        Ok(Self {
            class_memory: crate::memory::class_prep::lookup(
                state,
                input.worksheet.teacher_id,
                input.worksheet.class_id,
                input.worksheet.material.source.material_id,
                &input.worksheet.request,
                format!("sheet-{}", input.worksheet.id),
                memory_step,
            )
            .await,
            class_design: input
                .content
                .class_design
                .clone()
                .filter(|_| !input.class_profile.trim().is_empty()),
            progress,
            slot_rules,
            ai_notes,
            ai_notes_count: notes.len() + ws_notes.len(),
            teacher,
            request: input.worksheet.request.trim().to_string(),
            state: state.clone(),
            temperature: BASE_TEMPERATURE + 0.1 * earlier.min(6) as f32,
            input,
            run_no,
            passage: paragraphs.join("\n"),
            paragraphs,
            objectives,
            candidates,
            lexicon,
            hold,
        })
    }

    /// `{{class_profile}}` of the steps that write: the class as their starting point, with
    /// this run's arrangement.
    pub(super) fn class_profile_var(&self) -> String {
        let mut text = crate::class_start::for_prompt(&self.input.class_profile);
        if let Some(d) = &self.class_design {
            text.push_str(&format!(
                "\n\n這次的安排：\n作答步驟：{}\n分組：{}\n分享：{}",
                d.steps_zh, d.grouping_zh, d.share_zh
            ));
        }
        text.push_str(&self.class_memory.text);
        text
    }

    pub(super) fn db(&self) -> &PgPool {
        &self.state.db
    }

    /// Records how a step ended (shown, failed or skipped) on its job. The run's last job
    /// (`hold`) only gets its outcome and stays open ([`Close::Held`]): [`spawn_run`] closes it
    /// once the work has returned, so no page sees the run over before its worksheet is saved.
    pub(super) async fn record_outcome(
        &self,
        job_id: i64,
        outcome: &str,
        message: Option<&str>,
        interaction_id: Option<i64>,
        context: &[AiContextItem],
    ) -> sqlx::Result<()> {
        let close = if self.hold == Some(job_id) {
            Close::Held
        } else {
            Close::Done
        };
        let db = self.db();
        mark_outcome(db, job_id, close, outcome, message, interaction_id, context).await
    }

    /// The block of shared context for prompts that predate `{{teacher_objective}}` and
    /// `{{teacher_request}}`: the shared annotations, then the teacher's objectives (when
    /// `with_objectives`: the four steps list them in `{{objectives_summary}}` instead) and
    /// request, each under its own heading ("" when there is nothing).
    pub(super) fn notes_for_ai(&self, with_objectives: bool) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.ai_notes.is_empty() {
            parts.push(self.ai_notes.clone());
        }
        let objectives = self.teacher.combined();
        if with_objectives && !objectives.is_empty() {
            parts.push(format!("{LABEL_COMBINED}：{objectives}"));
        }
        if !self.request.is_empty() {
            let request = crate::cefr::for_prompt(&self.request);
            parts.push(format!("{REQUEST_HEADING}：{request}"));
        }
        parts.join("\n\n")
    }

    /// The objectives a generated version keeps: what the worksheet has now, with the two
    /// fields added when it does not have them yet.
    pub(super) fn objectives_for(&self, stored: &[Objective]) -> Vec<Objective> {
        crate::objectives::ensured(stored, &self.input.worksheet.settings)
    }

    pub(super) fn objective_codes(&self) -> Vec<String> {
        self.objectives.iter().map(|(c, _)| c.clone()).collect()
    }

    /// The objectives' text and students' lines, for the check that no question copies one.
    pub(super) fn objective_texts(&self) -> Vec<String> {
        checks::objective_lines(
            self.objectives
                .iter()
                .map(|(_, o)| (o.text.as_str(), o.student_facing_en.as_str())),
        )
    }

    /// SIOP E1: what the teacher is told when the exit ticket still leaves objectives unchecked
    /// after the repair call (nothing when it checks them all).
    pub(super) fn uncovered_notice(&self, items: &[RawExitItem]) -> Option<String> {
        let missing = checks::uncovered_objectives(items, &self.objective_codes());
        if missing.is_empty() {
            return None;
        }
        let names: Vec<String> = self
            .objectives
            .iter()
            .filter(|(code, _)| missing.contains(code))
            .map(|(_, o)| {
                let line = if o.student_facing_en.trim().is_empty() {
                    o.text.trim()
                } else {
                    o.student_facing_en.trim()
                };
                format!("{}「{}」", o.kind.label(), clip_chars(line, 40))
            })
            .collect();
        Some(format!(
            "Exit ticket 沒有檢核到{}。可以在 Exit ticket 加一題，或按它的「重新產生」。",
            names.join("、")
        ))
    }

    /// code → objective id in the worksheet
    pub(super) fn objective_ids(&self) -> HashMap<String, String> {
        self.objectives
            .iter()
            .map(|(c, o)| (c.clone(), o.id.clone()))
            .collect()
    }

    pub(super) fn objectives_summary(&self) -> String {
        crate::objectives::coded_lines(self.objectives.iter().map(|(code, o)| {
            (
                code.as_str(),
                o.kind,
                o.text.as_str(),
                o.student_facing_en.as_str(),
            )
        }))
    }

    pub(super) fn common_vars(&self) -> HashMap<&'static str, String> {
        HashMap::from([
            ("school_track", track_label(&self.input.track).to_string()),
            ("class_profile", self.class_profile_var()),
            ("objectives_summary", self.objectives_summary()),
            ("passage_numbered", self.input.worksheet.material.numbered()),
            ("student_task_labels", student_tasks().join("、")),
            ("answer_format_labels", ANSWER_FORMATS.join("、")),
            ("teacher_notes_for_ai", self.notes_for_ai(false)),
            (unit_core::VAR, self.core_text()),
        ])
    }

    /// The value of `{{unit_core}}` for the steps that design blocks ("" without 單元想法).
    pub(super) fn core_text(&self) -> String {
        self.input
            .core
            .as_ref()
            .map(|core| core.text.clone())
            .unwrap_or_default()
    }

    /// 「Manna 已帶入的資訊」 of a step that designs blocks.
    pub(super) fn context(&self, extra: &[(&str, String)]) -> Vec<AiContextItem> {
        self.context_list(self.input.core.as_ref(), extra)
    }

    /// The same for the judge, which does not read 單元想法.
    pub(super) fn check_context(&self, extra: &[(&str, String)]) -> Vec<AiContextItem> {
        self.context_list(None, extra)
    }

    fn context_list(
        &self,
        core: Option<&WorksheetCore>,
        extra: &[(&str, String)],
    ) -> Vec<AiContextItem> {
        let mut list = ContextList::default();
        list.add("教材", &self.input.worksheet.material.label())
            .add(&self.input.class_profile_label, &self.input.class_profile)
            .add("學習目標", &counted(self.objectives.len(), "項"));
        if let Some(core) = core {
            list.add(
                "單元想法",
                &format!(
                    "{}（{} 則回答）",
                    clip_chars(&core.unit_title, 40),
                    core.answered
                ),
            );
        }
        list.add("教師註記（提供給 AI）", &counted(self.ai_notes_count, "則"))
            .add(LABEL_COMBINED, &clip_chars(&self.teacher.combined(), 80))
            .add(REQUEST_HEADING, &clip_chars(&self.request, 80));
        for (label, text) in extra {
            list.add(label, text);
        }
        list.into_vec()
    }
}
