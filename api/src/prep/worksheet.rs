//! Creating a worksheet from a prep turn (做學習單／設計評量).

use serde_json::Value;

use super::activity::teacher_request;
use super::run::{TurnInput, MSG_MATERIAL_GONE};
use super::store::{self};
use super::{warmup_ideas, ActivityPlan, TurnKind, KIND_ACTIVITY};
use crate::application::worksheets::{CreateOverrides, CreateWorksheet, WorksheetService};
use crate::error::{AppError, AppResult};
use crate::text::clip_chars;
use crate::worksheet::ai::{self as ws_ai};
use crate::worksheet::assemble::project;
use crate::worksheet::store::{self as ws_store};
use crate::worksheet::{
    check_counts, Audience, BaseBlock, BaseQuestion, BasedOn, Bloom, Content, Level, Settings,
    FMT_BLANK, FMT_CHOICE, FMT_MATCHING, FMT_SHORT, FMT_TRUE_FALSE, GEN_OBJECTIVES,
};
use crate::worksheet::{BASE_MAX_BLOCKS, BASE_MAX_QUESTIONS};
use crate::AppState;
use std::collections::BTreeMap;

/// The settings of an assessment: comprehension, vocabulary and grammar, closed formats plus
/// short answers, objectives shown, no warm-up, the standard version.
pub fn assessment_settings() -> Settings {
    Settings {
        material_types: Vec::new(),
        student_tasks: ["理解內容", "字彙練習", "文法／句型練習"]
            .map(String::from)
            .to_vec(),
        answer_formats: [
            FMT_CHOICE,
            FMT_TRUE_FALSE,
            FMT_BLANK,
            FMT_MATCHING,
            FMT_SHORT,
        ]
        .map(String::from)
        .to_vec(),
        generation: vec![GEN_OBJECTIVES.to_string()],
        levels: vec![Level::Standard],
        minutes: None,
        ..Settings::default()
    }
}

/// The version a 差異化學習單 continues (#538): every block in use, with its questions in the
/// order they print.
fn base_of(worksheet_id: i64, version_no: i32, content: &Content) -> BasedOn {
    let blocks = content
        .blocks
        .iter()
        .filter(|b| b.enabled && !b.items.is_empty())
        .take(BASE_MAX_BLOCKS)
        .map(|b| BaseBlock {
            bloom: b.bloom,
            title: b.title.trim().to_string(),
            instructions: b.instructions.trim().to_string(),
            questions: b
                .items
                .iter()
                .filter(|i| !i.prompt.trim().is_empty())
                .take(BASE_MAX_QUESTIONS)
                .map(|i| BaseQuestion {
                    answer_format: i.format().map(String::from).unwrap_or_default(),
                    prompt: i.prompt.trim().to_string(),
                })
                .collect(),
        })
        .collect();
    BasedOn {
        worksheet_id,
        version_no,
        blocks,
    }
}

/// The questions per Bloom level of the continued version: each level of the 差異化學習單 has
/// as many as the block it is written from ([`BasedOn::block`]) had, and only those levels are
/// made. `None` when that is not a count a worksheet can ask for (more than 12 on a level,
/// fewer than 3 or more than 30 in all), so the session's counts apply.
fn base_counts(base: &BasedOn) -> Option<BTreeMap<Bloom, i32>> {
    let counts: BTreeMap<Bloom, i32> = Bloom::ALL
        .into_iter()
        .filter_map(|b| Some((b, base.block(b)?.questions.len() as i32)))
        .filter(|(_, n)| *n > 0)
        .collect();
    (!counts.is_empty() && check_counts(&counts).is_ok()).then_some(counts)
}

/// The 引起動機 ideas of the session's latest done activity plan.
async fn plan_warmup(db: &sqlx::PgPool, session_id: i64) -> AppResult<Vec<String>> {
    let result: Option<Value> = sqlx::query_scalar(
        "SELECT result FROM prep_turns
          WHERE session_id = $1 AND kind = $2 AND status = 'done' AND result IS NOT NULL
          ORDER BY seq DESC LIMIT 1",
    )
    .bind(session_id)
    .bind(KIND_ACTIVITY)
    .fetch_optional(db)
    .await?;
    Ok(result
        .and_then(|r| serde_json::from_value::<ActivityPlan>(r).ok())
        .map(|p| warmup_ideas(&p))
        .unwrap_or_default())
}

/// Creates the worksheet of a turn that makes one and starts its generation. The session's
/// options and 「教師的要求」 go into its settings and request; a 閱讀理解題／差異化學習單／教學套件
/// worksheet is made per Bloom level, without the session's template (templates only make the
/// full worksheet) and without warm-up ideas (it has no warm-up).
pub(super) async fn start_worksheet(state: &AppState, input: &TurnInput) -> AppResult<()> {
    let db = &state.db;
    let session = &input.session;
    let teacher_id = session.teacher_id;
    let Some(material_id) = session.material_id else {
        return Err(AppError::bad_request(MSG_MATERIAL_GONE));
    };
    let kind = input.turn.kind;
    let assessment = kind == TurnKind::Assessment;
    // The template the turn recorded when it started (the session's then).
    let template_id = if kind == TurnKind::Worksheet {
        input.turn.template_id
    } else {
        None
    };
    let overrides = if assessment {
        let title: String = sqlx::query_scalar("SELECT title FROM materials WHERE id = $1")
            .bind(material_id)
            .fetch_optional(db)
            .await?
            .unwrap_or_default();
        let title = title.trim();
        CreateOverrides {
            title: Some(if title.is_empty() {
                "評量".to_string()
            } else {
                format!("評量：{title}")
            }),
            settings: Some(assessment_settings()),
            warmup: Vec::new(),
            prep_session_id: Some(session.id),
            based_on: None,
        }
    } else {
        CreateOverrides {
            warmup: if kind == TurnKind::Worksheet && template_id.is_none() {
                plan_warmup(db, session.id).await?
            } else {
                Vec::new()
            },
            prep_session_id: Some(session.id),
            ..CreateOverrides::default()
        }
    };
    let mut request = teacher_request(db, input).await?;
    let mut settings = session.options.0.settings_patch(kind.output(), !assessment);
    let mut based_on = None;
    if let (TurnKind::Tiered, Some(source_id)) = (kind, input.worksheet_id) {
        let source = ws_store::owned(db, source_id, teacher_id).await?;
        let current = ws_store::latest(db, source_id).await?;
        let sheet = project(
            &source.title,
            &current.content,
            Level::Standard,
            Audience::Student,
        );
        let questions: Vec<_> = sheet
            .blocks
            .iter()
            .flat_map(|block| block.items.iter().map(|item| item.prompt.trim()))
            .filter(|prompt| !prompt.is_empty())
            .collect();
        if questions.is_empty() {
            return Err(AppError::Conflict(
                "來源學習單的一般版沒有題目。".to_string(),
            ));
        }
        let base = base_of(source_id, current.version_no, &current.content);
        // A sheet made per Bloom level: every level is written from its block of this version
        // (`worksheet::ai::levels`), so the request only says so. Another sheet: its questions.
        let guidance = if base.blocks.iter().any(|b| b.bloom.is_some()) {
            format!(
                "以這份學習單目前的第 {} 版為基礎做差異化學習單：每個層次照第 {} 版同一層次那一區的題目與作答指示寫，為基礎版與進階版調整支持。",
                current.version_no, current.version_no
            )
        } else {
            format!(
                "以這份已完成的一般版為基礎，延續學習重點與作答任務，為基礎版與進階版調整支持。以下是一般版的題目：\n{}",
                questions.join("\n")
            )
        };
        request = clip_chars(
            &format!("{}\n{}", clip_chars(&request, 500), guidance),
            super::MAX_REQUEST_CHARS - 1,
        );
        let settings = settings.get_or_insert_with(Default::default);
        if let Some(counts) = base_counts(&base) {
            settings.bloom_counts = Some(Some(counts));
        }
        based_on = Some(base);
        if source.settings.content_objective.is_some() {
            settings.content_objective = Some(source.settings.content_objective);
        }
        if source.settings.language_objective.is_some() {
            settings.language_objective = Some(source.settings.language_objective);
        }
    }
    let overrides = CreateOverrides {
        based_on,
        ..overrides
    };
    let req = CreateWorksheet {
        class_id: session.class_id,
        material_id: Some(material_id),
        paragraph_ids: Some(session.options.0.paragraph_ids.clone()),
        template_id,
        // An assessment keeps its own answer formats.
        settings,
        request: Some(request),
        ..CreateWorksheet::default()
    };
    let worksheet_id = WorksheetService::new(db)
        .create(teacher_id, req, overrides)
        .await?;
    store::set_worksheet(db, input.turn.id, worksheet_id).await?;
    let run = WorksheetService::new(&state.db)
        .prepare_generation(teacher_id, &input.track, worksheet_id)
        .await?;
    ws_ai::start_generation(state, run).await
}

#[cfg(test)]
mod tests {
    // Written by Qwen4-35B-A3B-NVFP4; reviewed by Claude (#538).
    use super::*;
    use crate::worksheet::{Block, Item};

    #[test]
    fn base_of_keeps_the_blocks_in_use_with_their_questions() {
        let content = Content {
            blocks: vec![
                Block {
                    enabled: true,
                    bloom: Some(Bloom::Remember),
                    title: " Find facts ".to_string(),
                    instructions: " In this part, you will find facts. ".to_string(),
                    items: vec![
                        Item {
                            prompt: " Who came? ".to_string(),
                            answer_format: Some(FMT_CHOICE.into()),
                            ..Default::default()
                        },
                        Item {
                            prompt: "   ".to_string(),
                            answer_format: None,
                            ..Default::default()
                        },
                        Item {
                            prompt: "Why?".to_string(),
                            answer_format: None,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                Block {
                    enabled: false,
                    items: vec![Item {
                        prompt: "Hidden".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Block {
                    enabled: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let base = base_of(7, 3, &content);

        assert_eq!(base.worksheet_id, 7, "worksheet_id: {base:?}");
        assert_eq!(base.version_no, 3, "version_no: {base:?}");
        assert_eq!(
            base.blocks,
            vec![BaseBlock {
                bloom: Some(Bloom::Remember),
                title: "Find facts".to_string(),
                instructions: "In this part, you will find facts.".to_string(),
                questions: vec![
                    BaseQuestion {
                        answer_format: FMT_CHOICE.to_string(),
                        prompt: "Who came?".to_string(),
                    },
                    BaseQuestion {
                        answer_format: String::new(),
                        prompt: "Why?".to_string(),
                    },
                ],
            }],
            "blocks: {base:?}"
        );
    }

    fn block(bloom: Option<Bloom>, n: usize) -> BaseBlock {
        BaseBlock {
            bloom,
            questions: (0..n)
                .map(|k| BaseQuestion {
                    prompt: format!("Q{k}"),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn base_counts_follow_the_first_block_of_each_level() {
        let base = BasedOn {
            blocks: vec![
                block(Some(Bloom::Remember), 2),
                block(Some(Bloom::Understand), 1),
                block(Some(Bloom::Remember), 5),
                block(None, 4),
            ],
            ..Default::default()
        };
        let counts = base_counts(&base);
        assert_eq!(
            counts,
            Some(BTreeMap::from([
                (Bloom::Remember, 2),
                (Bloom::Understand, 1),
            ])),
            "counts: {counts:?}"
        );

        let too_few = BasedOn {
            blocks: vec![block(Some(Bloom::Remember), 2)],
            ..Default::default()
        };
        let counts = base_counts(&too_few);
        assert_eq!(counts, None, "total below 3: {counts:?}");

        let too_many = BasedOn {
            blocks: vec![block(Some(Bloom::Apply), 13)],
            ..Default::default()
        };
        let counts = base_counts(&too_many);
        assert_eq!(counts, None, "level above 12: {counts:?}");

        let no_level = BasedOn {
            blocks: vec![block(None, 5)],
            ..Default::default()
        };
        let counts = base_counts(&no_level);
        assert_eq!(counts, None, "no level: {counts:?}");

        let empty_tail = BasedOn {
            blocks: vec![
                block(Some(Bloom::Analyze), 3),
                block(Some(Bloom::Create), 0),
            ],
            ..Default::default()
        };
        let counts = base_counts(&empty_tail);
        assert_eq!(
            counts,
            Some(BTreeMap::from([(Bloom::Analyze, 3)])),
            "empty level left out: {counts:?}"
        );
    }
}
