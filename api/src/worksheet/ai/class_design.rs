//! The class's arrangement and the reason for it (#635): one call at the start of a whole
//! generation for a class with a profile. Its arrangement goes to every later call of the run;
//! its reason is for the teacher. Without it the run goes on as for any class.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{json, Value};

use super::{mark_running, Run};
use crate::ai::pipeline::Links;
use crate::ai::schema::{obj, s_max};
use crate::class_start;
use crate::error::AppResult;
use crate::generation::{self, Checked};
use crate::text::{clean_text, contains_cjk};
use crate::worksheet::ClassDesign;

const KEY: &str = "worksheet_class_design";
const MAX_TOKENS: u32 = 800;
const STEPS_CHARS: usize = 160;
const GROUPING_CHARS: usize = 120;
const SHARE_CHARS: usize = 120;
const REASON_CHARS: usize = 80;

/// A way of sharing has one of these in it.
const SPEAKING: [&str; 7] = ["說", "念", "唸", "讀", "分享", "報告", "討論"];

#[derive(Deserialize)]
struct Raw {
    steps_zh: String,
    grouping_zh: String,
    share_zh: String,
    reason_zh: String,
}

fn schema() -> Value {
    obj(vec![
        ("steps_zh", s_max(STEPS_CHARS)),
        ("grouping_zh", s_max(GROUPING_CHARS)),
        ("share_zh", s_max(SHARE_CHARS)),
        ("reason_zh", s_max(REASON_CHARS)),
    ])
}

fn check(raw: &Raw) -> Checked<ClassDesign> {
    let d = ClassDesign {
        steps_zh: clean_text(&raw.steps_zh, STEPS_CHARS),
        grouping_zh: clean_text(&raw.grouping_zh, GROUPING_CHARS),
        share_zh: clean_text(&raw.share_zh, SHARE_CHARS),
        reason_zh: clean_text(&raw.reason_zh, REASON_CHARS),
    };
    let fields = [&d.steps_zh, &d.grouping_zh, &d.share_zh, &d.reason_zh];
    let mut problems = Vec::new();
    if fields.iter().any(|f| !contains_cjk(f)) {
        problems.push("四個欄位都要用繁體中文寫，不可以是空的。".to_string());
    }
    let sentence = d.reason_zh.trim_end_matches(['。', '！', '？', '」']);
    if sentence.contains(['。', '！', '？']) {
        problems.push("reason_zh 只能寫一句。".to_string());
    }
    if let Some(word) = fields.iter().find_map(|f| class_start::silencing(f)) {
        problems.push(format!(
            "「{word}」拿掉了口說練習：每個學生都要開口，可以調整的是開口的步驟。"
        ));
    }
    if !SPEAKING.iter().any(|w| d.share_zh.contains(w)) {
        problems.push("share_zh 要寫出學生怎麼口頭分享。".to_string());
    }
    Checked {
        output: problems.is_empty().then_some(d),
        problems,
    }
}

/// Sets the run's arrangement: a new one for a class with a profile, none otherwise. Part of
/// the run's first job `job_id`.
pub(super) async fn design(run: &mut Run, job_id: i64) -> AppResult<()> {
    run.class_design = None;
    let profile = run.input.class_profile.trim().to_string();
    if profile.is_empty() {
        return Ok(());
    }
    mark_running(run.db(), job_id, "正在依班級特性安排作答步驟").await?;
    let w = &run.input.worksheet;
    let kind = w.settings.output.label();
    let c = generation::Call {
        key: KEY,
        scaffold: "SC-WS-CLASS",
        schema_name: KEY,
        schema: schema(),
        vars: HashMap::from([
            ("class_profile", class_start::for_prompt(&profile)),
            ("objectives", run.objectives_summary()),
            ("output_kind", kind.to_string()),
        ]),
        required: vec![("class_profile", "班級特性")],
        redact: Vec::new(),
        fake_context: json!({ "task": KEY, "profile": profile }),
        max_tokens: MAX_TOKENS,
        temperature: run.temperature,
        snapshot: serde_json::Map::from_iter([
            ("class_context".to_string(), json!(run.input.class_snapshot)),
            (
                "worksheet".to_string(),
                json!({ "id": w.id, "run_no": run.run_no }),
            ),
        ]),
        check_name: None,
        progress: None,
        images: Vec::new(),
        links: Links {
            worksheet_id: Some(w.id),
            worksheet_job_id: Some(job_id),
            ..Links::default()
        },
    };
    let result = generation::call_in(
        &run.state,
        w.teacher_id,
        (run.input.unit_id, w.lesson_id),
        c,
        |_| Vec::new(),
        check,
        generation::nothing,
    )
    .await?;
    run.class_design = result.ok().map(|(design, _)| design);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(steps: &str, share: &str, reason: &str) -> Vec<String> {
        check(&Raw {
            steps_zh: steps.into(),
            grouping_zh: "兩人一組。".into(),
            share_zh: share.into(),
            reason_zh: reason.into(),
        })
        .problems
    }

    #[test]
    fn an_arrangement_keeps_speaking_and_one_chinese_reason() {
        let steps = "自己想，再寫下來。";
        let share = "兩人向另一組分享。";
        let reason = "這個班不愛開口，所以先寫再說。";
        assert!(problems(steps, share, reason).is_empty());
        for (steps, share, reason) in [
            (steps, share, "先寫。再說。"),
            (steps, share, "Write first."),
            ("", share, reason),
            (steps, "交上寫好的紙。", reason),
            (steps, "無聲投票後分享。", reason),
            (steps, share, "這個班很安靜，所以不要求公開發表。"),
        ] {
            assert!(
                !problems(steps, share, reason).is_empty(),
                "{steps}{share}{reason}"
            );
        }
    }
}
