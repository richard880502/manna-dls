//! 「需要協助」 on one cell of a unit's CoRe (spec §4.1): the output of the three-level AI assist,
//! its schema, the checks every output passes before it is shown, the use case that asks the model,
//! and the fake provider's reply.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::questions::{self as core_questions, CORE_QUESTIONS};
use super::store::{self, CoreResponseOut};
use crate::ai::fake::excerpt;
use crate::ai::pipeline::{self, AiResult, ContextList, InteractionMeta};
use crate::ai::LlmRequest;
use crate::audit::scaffold_id;
use crate::checks::{
    level_mapping_violation, looks_like_pasteable_answer, question_mark_count, CheckResult,
};
use crate::error::{AppError, AppResult};
use crate::preferences::{self, preference_summary, snapshot as pref_snapshot, Hardest};
use crate::prompts;
use crate::teaching_context::{owned_unit, resolved_profile, track_label};
use crate::text::{contains_cjk, or_blank};
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CoreAssistOutput {
    pub level: u8,
    pub text: String,
}

pub const CORE_ASSIST_SCHEMA_NAME: &str = "core_assist";

pub fn core_assist_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "level": { "type": "integer", "enum": [1, 2, 3] },
            "text": { "type": "string" }
        },
        "required": ["level", "text"],
        "additionalProperties": false
    })
}

/// Checks for a CoRe assist output at `requested_level`:
/// * level 1 restates the question, level 2 offers thinking dimensions — neither may be an answer;
/// * level 3 asks exactly one concrete follow-up question (ends with ？ / ?, one question mark
///   outside quotes).
pub fn check_core_assist(out: &CoreAssistOutput, requested_level: u8) -> Vec<CheckResult> {
    let text = out.text.trim();
    let mut r = vec![
        CheckResult::new(
            "level_matches",
            out.level == requested_level,
            (out.level != requested_level)
                .then(|| format!("requested {requested_level}, got {}", out.level)),
        ),
        CheckResult::new("non_empty", !text.is_empty(), None),
        CheckResult::new(
            "language_zh",
            contains_cjk(text),
            (!contains_cjk(text)).then(|| "說明需以繁體中文撰寫".to_string()),
        ),
        CheckResult::new(
            "not_pasteable_answer",
            !looks_like_pasteable_answer(text),
            looks_like_pasteable_answer(text).then(|| "輸出看起來像可直接貼上的答案".to_string()),
        ),
    ];
    let mapping = level_mapping_violation(text);
    r.push(CheckResult::new(
        "level_mapping",
        mapping.is_none(),
        mapping,
    ));
    if requested_level == 3 {
        let ends = text.ends_with('？') || text.ends_with('?');
        let n = question_mark_count(text);
        r.push(CheckResult::new(
            "single_question",
            ends && n == 1,
            (!(ends && n == 1)).then(|| format!("ends_with_question={ends}, question_marks={n}")),
        ));
    }
    r
}

/// Level-2 emphasis when the teacher's P3 includes 學習目標 (docs/API.md Phase 1.1).
pub const GOAL_EMPHASIS: &str = "這位老師表示「學習目標」是備課時最花時間或最困難的部分。這次提出的面向請優先涵蓋三個角度：選這篇課文或教材的理由、語言以外的內容目標（例如主題知識、思考能力、文化內容）、與課綱學習表現及考點的連結。每個角度仍然只說明可以從哪裡想，不替老師寫出目標或答案。";
pub const NO_EMPHASIS: &str = "（這位老師沒有指定要特別強調的面向，依這一題本身提出即可。）";

#[derive(Debug, Deserialize)]
pub struct AssistRequest {
    pub unit_id: i64,
    pub focus_id: i64,
    pub question_id: String,
    pub level: u8,
    /// The class the teacher is working in (Phase 1.4), optional.
    pub class_id: Option<i64>,
}

#[derive(Debug, sqlx::FromRow)]
struct AssistFocus {
    id: i64,
    big_idea: String,
    core_version_id: i64,
}

fn describe_cell(r: Option<&CoreResponseOut>) -> String {
    match r {
        Some(r) if r.status == "filled" => r.answer.clone(),
        Some(r) if r.status == "no_idea" => "（老師選了「目前沒有想法」）".into(),
        _ => "（尚未填寫）".into(),
    }
}

/// 「需要協助」 at `req.level` for one cell of the teacher's unit: checks the request, logs it
/// in `core_assist_logs`, and runs the model through `ai::pipeline::run` unless AI is off.
pub async fn assist(
    state: &AppState,
    teacher_id: i64,
    track: &str,
    req: AssistRequest,
) -> AppResult<AiResult<CoreAssistOutput>> {
    let unit = owned_unit(&state.db, req.unit_id, teacher_id).await?;
    let profile =
        resolved_profile(&state.db, teacher_id, req.class_id, &unit.class_profile).await?;
    if !(1..=3).contains(&req.level) {
        return Err(AppError::bad_request("協助層級必須是 1、2 或 3。"));
    }
    let question = core_questions::find(&req.question_id)
        .ok_or_else(|| AppError::bad_request("題號不正確。"))?;
    let focus: AssistFocus = sqlx::query_as(
        "SELECT f.id, f.big_idea, f.core_version_id
           FROM core_focuses f JOIN core_versions v ON v.id = f.core_version_id
          WHERE f.id = $1 AND v.unit_id = $2 AND f.deleted_at IS NULL",
    )
    .bind(req.focus_id)
    .bind(unit.id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::not_found("找不到這個重要概念。"))?;

    // Asking for level 2 means the teacher continued after level 1. Layer 3 is not a continue of
    // layer 2: it is the follow-up question 「Manna 有個問題想問你」 asked after the teacher wrote
    // the cell (#286), so it never marks a level-2 log row as continued.
    if req.level == 2 {
        sqlx::query(
            "UPDATE core_assist_logs SET continued = true
              WHERE id = (SELECT id FROM core_assist_logs
                           WHERE core_version_id = $1 AND core_focus_id = $2
                             AND question_id = $3 AND level = $4
                           ORDER BY created_at DESC, id DESC LIMIT 1)",
        )
        .bind(focus.core_version_id)
        .bind(focus.id)
        .bind(question.id)
        .bind(i32::from(req.level - 1))
        .execute(&state.db)
        .await?;
    }

    let log = |interaction_id: Option<i64>| {
        sqlx::query(
            "INSERT INTO core_assist_logs (core_version_id, core_focus_id, question_id, level, ai_interaction_id)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(focus.core_version_id)
        .bind(focus.id)
        .bind(question.id)
        .bind(i32::from(req.level))
        .bind(interaction_id)
        .execute(&state.db)
    };

    let ai = state.ai.active();
    if !ai.enabled() {
        log(None).await?;
        return Ok(AiResult::disabled());
    }

    let key = prompts::KEY_CORE_ASSIST[usize::from(req.level - 1)];
    let prompt = prompts::latest_required(&state.db, key).await?;

    let mut responses =
        store::responses_by_focus(store::response_rows(&state.db, &[focus.id]).await?)
            .remove(&focus.id)
            .unwrap_or_default();
    let current = responses.remove(question.id);
    let teacher_answer = describe_cell(current.as_ref());
    let others: Vec<String> = CORE_QUESTIONS
        .iter()
        .filter(|q| q.id != question.id)
        .filter_map(|q| {
            let r = responses.get(q.id)?;
            (r.status != "blank")
                .then(|| format!("{} {}：{}", q.id, q.prompt, describe_cell(Some(r))))
        })
        .collect();
    let other_answers = if others.is_empty() {
        "（尚未填寫）".to_string()
    } else {
        others.join("\n")
    };
    let big_idea = if focus.big_idea.trim().is_empty() {
        "（尚未填寫）".to_string()
    } else {
        focus.big_idea.clone()
    };
    let prefs = preferences::latest_answers(&state.db, teacher_id).await?;
    let goal_emphasis = req.level == 2 && prefs.has_hardest(Hardest::Goal);
    let class_profile = profile.text.clone();

    // Layers 1 and 2 only explain the question and open up ways of thinking, so they get
    // nothing of this unit (#286).
    let helps = req.level <= 2;
    let mut vars: HashMap<&str, String> = HashMap::from([
        ("school_track", track_label(track).to_string()),
        ("core_preamble", core_questions::CORE_PREAMBLE.to_string()),
        ("question_id", question.id.to_string()),
        ("question_prompt", question.prompt.to_string()),
        ("question_help", question.help.to_string()),
        ("level", req.level.to_string()),
        ("class_profile", or_blank(&class_profile)),
        ("detail_instruction", prefs.detail_instruction().to_string()),
        (
            "focus_emphasis",
            if goal_emphasis {
                GOAL_EMPHASIS
            } else {
                NO_EMPHASIS
            }
            .to_string(),
        ),
    ]);
    if !helps {
        vars.insert("unit_title", unit.title.clone());
        vars.insert("big_idea", big_idea.clone());
        vars.insert("teacher_answer", teacher_answer.clone());
        vars.insert("other_answers", other_answers.clone());
    }
    let mut required = vec![
        ("class_profile", "班級特性"),
        ("detail_instruction", "回覆長度"),
    ];
    if goal_emphasis {
        required.push(("focus_emphasis", "這次請特別強調"));
    }
    let system = prompts::render(&prompt.system_text, &vars);
    let user = prompts::render_user_with(&prompt, &vars, &required);
    let snapshot = json!({
        "inputs": vars,
        "preferences": pref_snapshot(&prefs),
        "class_context": profile.snapshot(),
        "prompt": { "key": key, "version_no": prompt.version_no, "system": system, "user": user },
        "schema": CORE_ASSIST_SCHEMA_NAME,
    });
    let meta = InteractionMeta {
        teacher_id,
        module: "core_assist",
        unit_id: Some(unit.id),
        lesson_id: None,
        scaffold_id: scaffold_id(&state.db, "SC-CORE-HELP").await?,
        prompt_version_id: Some(prompt.id),
        links: Default::default(),
    };
    let first_id = pipeline::insert_interaction(
        &state.db,
        &meta,
        ai.provider_name(),
        &ai.model,
        &snapshot,
        1,
        None,
    )
    .await?;
    let llm_req = LlmRequest {
        system,
        user,
        schema_name: CORE_ASSIST_SCHEMA_NAME,
        schema: core_assist_schema(),
        fake_context: json!({
            "task": "core_assist",
            "level": req.level,
            "question_help": question.help,
            "big_idea": focus.big_idea,
            "teacher_answer": current.map(|c| c.answer).unwrap_or_default(),
            "goal_emphasis": goal_emphasis,
        }),
        attempt: 1,
        max_tokens: None,
        temperature: None,
        images: Vec::new(),
    };
    let level = req.level;
    let outcome = pipeline::run(
        state,
        &ai,
        &meta,
        first_id,
        &snapshot,
        llm_req,
        |raw: &Value| {
            pipeline::parse_and_check::<CoreAssistOutput>(raw, |o| {
                (check_core_assist(o, level), Vec::new())
            })
        },
    )
    .await?;

    log(Some(outcome.interaction_id())).await?;
    if matches!(outcome, pipeline::Outcome::Shown { .. }) {
        sqlx::query("UPDATE core_versions SET saw_ai_assist = true WHERE id = $1")
            .bind(focus.core_version_id)
            .execute(&state.db)
            .await?;
    }
    let mut context = ContextList::default();
    let emphasis: &[&str] = if goal_emphasis {
        &["這次強調：選文理由、內容目標、課綱與考點"]
    } else {
        &[]
    };
    context.add(&profile.context_label(), &class_profile);
    if !helps {
        context
            .add("可以遷移到新情境的重要概念", &focus.big_idea)
            .add(
                &format!("{} 目前寫的內容", question.id),
                &teacher_answer_text(&teacher_answer),
            )
            .add("同一個概念的其他題", &others.join("；"));
    }
    context.add("你的備課偏好", &preference_summary(&prefs, emphasis));
    Ok(outcome
        .into_result(|_| Vec::new())
        .with_context(context.into_vec()))
}

/// The cell text for the context list (placeholders for blank cells are not "injected info").
fn teacher_answer_text(described: &str) -> String {
    if described == "（尚未填寫）" {
        String::new()
    } else {
        described.to_string()
    }
}

pub(crate) fn core_assist(ctx: &Value, invalid: bool) -> Value {
    let level = ctx["level"].as_u64().unwrap_or(1);
    if invalid {
        // A pasteable answer: must be rejected by the checks.
        return json!({ "level": level, "text": "答案：學生要能正確使用這個句型。" });
    }
    let help = ctx["question_help"].as_str().unwrap_or_default();
    let big_idea = excerpt(ctx["big_idea"].as_str().unwrap_or_default(), 20);
    let answer = excerpt(ctx["teacher_answer"].as_str().unwrap_or_default(), 20);
    let text = match level {
        1 => format!(
            "這一題想了解的是：{help}。換句話說，請從你自己的教學經驗出發，想想這個重要概念對你的學生代表什麼。"
        ),
        2 if ctx["goal_emphasis"] == true => "可以從幾個面向想想：\n・選這篇課文或教材的理由是什麼\n・除了語言之外，這個重要概念有哪些內容目標\n・它和課綱學習表現及考點的連結在哪裡".to_string(),
        2 => "可以從幾個面向想想：\n・學生在這個重要概念上已經有哪些經驗\n・這個重要概念會出現在哪些真實溝通情境\n・它和前後單元的關聯".to_string(),
        _ => {
            let anchor = if !answer.is_empty() {
                answer
            } else if !big_idea.is_empty() {
                big_idea
            } else {
                "這個重要概念".to_string()
            };
            format!("你提到「{anchor}」，在這個單元裡，你會用哪一個具體的課堂情境讓學生用到它？")
        }
    };
    json!({ "level": level, "text": text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::{all_passed, report};

    fn core(level: u8, text: &str) -> CoreAssistOutput {
        CoreAssistOutput {
            level,
            text: text.into(),
        }
    }

    fn failed(r: &[CheckResult]) -> Vec<&'static str> {
        r.iter().filter(|c| !c.passed).map(|c| c.name).collect()
    }

    #[test]
    fn core_level1_and_2_pass_with_chinese_explanation() {
        assert!(all_passed(&check_core_assist(
            &core(1, "這一題想了解的是學生最後要真正學會什麼。"),
            1
        )));
        assert!(all_passed(&check_core_assist(
            &core(2, "・學生的先備經驗？\n・真實溝通情境"),
            2
        )));
    }

    #[test]
    fn core_rejects_wrong_level_english_empty_and_answers() {
        assert_eq!(
            failed(&check_core_assist(&core(2, "這題在問什麼。"), 1)),
            vec!["level_matches"]
        );
        assert_eq!(
            failed(&check_core_assist(
                &core(1, "This question asks what students learn."),
                1
            )),
            vec!["language_zh"]
        );
        assert!(failed(&check_core_assist(&core(1, "   "), 1)).contains(&"non_empty"));
        assert_eq!(
            failed(&check_core_assist(&core(1, "答案：學生要會倒裝句。"), 1)),
            vec!["not_pasteable_answer"]
        );
    }

    #[test]
    fn core_level3_requires_exactly_one_question() {
        let ok = core(
            3,
            "你提到「學生會搞混？」，你會用哪個課堂情境讓學生用到它？",
        );
        assert!(
            all_passed(&check_core_assist(&ok, 3)),
            "{:?}",
            check_core_assist(&ok, 3)
        );
        let two = core(3, "你為什麼這樣安排？學生會怎麼回應？");
        assert_eq!(failed(&check_core_assist(&two, 3)), vec!["single_question"]);
        let statement = core(3, "你可以再想想學生的反應。");
        assert_eq!(
            failed(&check_core_assist(&statement, 3)),
            vec!["single_question"]
        );
    }

    #[test]
    fn report_shape() {
        let r = check_core_assist(&core(1, "說明題意。"), 1);
        let v = report(&r);
        assert_eq!(v["passed"], json!(true));
        assert!(v["checks"].as_array().unwrap().len() >= 4);
    }
}
