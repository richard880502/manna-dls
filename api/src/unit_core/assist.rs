//! 「需要協助」 on one cell of a unit's CoRe (spec §4.1): the output of the three-level AI assist,
//! its schema, the checks every output passes before it is shown, and the fake provider's reply.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::ai::fake::excerpt;
use crate::checks::{
    level_mapping_violation, looks_like_pasteable_answer, question_mark_count, CheckResult,
};
use crate::text::contains_cjk;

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
