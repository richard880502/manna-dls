//! The 規劃教學活動 turn.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{json, Value};

use super::store::TurnRow;
use super::{
    activity_schema, clean_plan, is_bare_label, ActivityPlan, CurriculumRef, RawPlan,
    ACTIVITY_SCHEMA_NAME, CURRICULUM_TOP, KEY_ACTIVITY,
};
use crate::curriculum::{self};
use crate::error::{AppError, AppResult};
use crate::generation::{call, prep_snapshot, Attempted, Call, CallFailure, Checked};
use crate::progress::{self, Tracker};
use crate::retrieval::{self};
use crate::text::{clip_chars, or_none};
use crate::worksheet::store as ws_store;
use crate::AppState;

pub const SCAFFOLD_ACTIVITY: &str = "SC-PREP-ACTIVITY";

/// Output budgets. A budget only matters on a runaway; the schema caps keep a normal output
/// well below them.
pub const ACTIVITY_MAX_TOKENS: u32 = 8000;

/// A 課堂活動 planned from a worksheet (#351) whose worksheet was deleted before it ran.
const MSG_SOURCE_GONE: &str = "要搭配的學習單已經刪除了。";
/// The heading of the worksheet in the message when the prompt has no `{{worksheet_outline}}`.
const OUTLINE_HEADING: &str = "這節課要搭配的學習單";
use super::activity_outline;
use super::context::{class_profile, curriculum_ref, logged_material_query, material};
use super::revision;
use super::run::{Outcome, TurnInput, BASE_TEMPERATURE, MSG_MATERIAL_GONE};

pub(super) async fn activity(
    state: &AppState,
    input: &TurnInput,
    progress: &Arc<Tracker>,
) -> AppResult<Outcome> {
    let db = &state.db;
    let session = &input.session;
    // Planned from a worksheet of the conversation (#351): the lesson follows that worksheet and
    // reads its material, so a conversation opened for a worksheet needs none of its own.
    let source = match input.worksheet_id {
        Some(id) => match ws_store::owned(db, id, session.teacher_id).await {
            Ok(ws) => {
                let latest = ws_store::latest(db, ws.id).await?;
                Some((ws, latest))
            }
            Err(AppError::NotFound(_)) => return Ok(Err(MSG_SOURCE_GONE.to_string())),
            Err(e) => return Err(e),
        },
        None => None,
    };
    let m = match &source {
        Some((ws, _)) => Some(ws.material.clone()),
        None => material(db, session).await?,
    };
    let Some(m) = m else {
        return Ok(Err(MSG_MATERIAL_GONE.to_string()));
    };
    let (profile, class_snapshot) = class_profile(state, session).await?;
    progress.done(progress::READ).await;
    // The same retrieval as the SOP objectives, over the material.
    progress.start(progress::CURRICULUM).await;
    let query = clip_chars(&format!("{}\n{}", m.title, m.text()), 4000);
    let (items, trace) = curriculum::items_for_track_hybrid(
        db,
        &state.embedder,
        &input.track,
        &query,
        CURRICULUM_TOP,
    )
    .await?;
    progress.done(progress::CURRICULUM).await;
    let candidates: Vec<CurriculumRef> = items.iter().map(curriculum_ref).collect();
    let codes: Vec<String> = candidates.iter().map(|c| c.code.clone()).collect();
    let mut teacher = session.options.0.teacher_objectives();
    // A conversation opened for a worksheet has no options of its own: the worksheet's goals.
    if let Some((ws, _)) = &source {
        if teacher.is_empty() {
            teacher = ws.settings.teacher_objectives();
        }
    }
    let request = teacher_request(db, input).await?;
    let mut vars: HashMap<&'static str, String> = HashMap::from([
        (
            "class_profile",
            crate::class_start::for_prompt(&profile)
                + &crate::memory::class_prep::lookup(
                    state,
                    session.teacher_id,
                    session.class_id,
                    m.source.material_id.or(session.material_id),
                    &request,
                    format!("prep-{}", session.id),
                    crate::memory::class_relevance::Step::Activity,
                )
                .await
                .text,
        ),
        (
            "teacher_request",
            or_none(&crate::cefr::for_prompt(&request)),
        ),
        (
            "curriculum_items",
            curriculum::prompt_lines(
                &items,
                400,
                "（知識庫目前沒有適用的課綱條目；curriculum_codes 一律給空陣列）",
            ),
        ),
        ("material_title", m.display_title()),
        ("paragraph_count", m.paragraphs.len().to_string()),
        ("passage_numbered", m.marked_for_class()),
    ]);
    // 內容目標 and 語言目標 (their headings are added by `call` for the version in use).
    vars.extend(teacher.vars());
    let mut required = vec![
        ("class_profile", "班級特性"),
        ("teacher_request", "教師的要求"),
        ("curriculum_items", "可對應的課綱條目（只能從這裡選代碼）"),
    ];
    if let Some((ws, latest)) = &source {
        let labels = revision::labels(ws, &latest.content);
        vars.insert(
            "worksheet_outline",
            activity_outline::outline(&ws.title, &latest.content, &labels),
        );
        // Also when the prompt version in use does not name it.
        required.push(("worksheet_outline", OUTLINE_HEADING));
    }
    let logged_query = logged_material_query(&query);
    let c = Call {
        key: KEY_ACTIVITY,
        scaffold: SCAFFOLD_ACTIVITY,
        schema_name: ACTIVITY_SCHEMA_NAME,
        schema: activity_schema(&codes, &teacher),
        vars,
        required,
        // The worksheet is made from the material: the logged copy keeps neither.
        redact: vec![
            ("passage_numbered", "備課對話教材"),
            ("worksheet_outline", "由教材衍生的學習單內容"),
        ],
        fake_context: json!({
            "task": KEY_ACTIVITY,
            "material_title": m.title,
            "paragraphs": m.paragraphs.iter().map(|p| p.text.clone()).collect::<Vec<_>>(),
            "candidates": codes,
            "teacher_content": teacher.content_text(),
            "teacher_language": teacher.language_text(),
            "worksheet_title": source.as_ref().map(|(ws, _)| ws.title.clone()),
            "class_profile": profile,
        }),
        max_tokens: ACTIVITY_MAX_TOKENS,
        temperature: BASE_TEMPERATURE,
        snapshot: prep_snapshot(trace_of(input, Some(&class_snapshot), Some(&codes))),
        check_name: None,
        progress: Some((progress.clone(), progress::PLAN)),
        images: Vec::new(),
        links: input.links(),
    };
    let track = input.track.clone();
    let known_class = !profile.trim().is_empty();
    progress.start(progress::PLAN).await;
    let result = call(
        state,
        session.teacher_id,
        c,
        crate::objectives::required,
        // A goal group without a usable goal, or a step rule broken, is retried, but the plan
        // stays usable.
        |raw: &RawPlan| match clean_plan(raw, &candidates, &teacher) {
            Ok((mut plan, mut problems)) => {
                // A class without a profile is not guessed about: no reason to give.
                if !known_class {
                    plan.design_reason.clear();
                } else if plan.design_reason.is_empty() {
                    problems.push(
                        "design_reason 是空的：要用一句繁體中文寫這個班的特性、你的安排和語言目標。"
                            .to_string(),
                    );
                }
                if let Some(word) = plan
                    .steps
                    .iter()
                    .find_map(|s| crate::class_start::silencing(&s.idea))
                {
                    problems.push(format!(
                        "「{word}」拿掉了口說練習：學生都要開口，可以調整的是開口的步驟。"
                    ));
                }
                Checked {
                    output: Some(plan),
                    problems,
                }
            }
            Err(problem) => Checked {
                output: None,
                problems: vec![problem],
            },
        },
        {
            let logged_query = &logged_query;
            let track = &track;
            let codes = &codes;
            let trace = &trace;
            move |attempted| async move {
                if let Attempted::First(interaction_id) = attempted {
                    retrieval::log(db, Some(interaction_id), logged_query, track, codes, trace)
                        .await?;
                }
                Ok(())
            }
        },
    )
    .await?
    .map_err(CallFailure::into_message);
    match &result {
        Ok(_) => progress.done(progress::PLAN).await,
        Err(message) => progress.fail(progress::PLAN, message).await,
    }
    Ok(result.map(|(plan, id): (ActivityPlan, i64)| (Some(json!(plan)), Some(id))))
}

/// [`request_of`] for the turn being made.
pub(super) async fn teacher_request(db: &sqlx::PgPool, input: &TurnInput) -> AppResult<String> {
    request_of(db, &input.turn, input.session.id).await
}

/// 「教師的要求」 of a turn that makes something: what the teacher typed for this turn, or else
/// the session's first request. A bare chip or tool label is no request.
pub(super) async fn request_of(
    db: &sqlx::PgPool,
    turn: &TurnRow,
    session_id: i64,
) -> AppResult<String> {
    let own = turn.request.trim();
    if !own.is_empty() && !is_bare_label(own) {
        return Ok(own.to_string());
    }
    let first: Option<String> = sqlx::query_scalar(
        "SELECT request FROM prep_turns WHERE session_id = $1 ORDER BY seq LIMIT 1",
    )
    .bind(session_id)
    .fetch_optional(db)
    .await?;
    Ok(first
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty() && !is_bare_label(r))
        .unwrap_or_default())
}

pub(super) fn trace_of(
    input: &TurnInput,
    class: Option<&Value>,
    codes: Option<&[String]>,
) -> Value {
    json!({
        "session_id": input.session.id,
        "turn_id": input.turn.id,
        "kind": input.turn.kind,
        "material_id": input.session.material_id,
        "worksheet_id": input.worksheet_id,
        "class_context": class,
        "curriculum_codes": codes,
    })
}
