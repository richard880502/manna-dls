//! Preview only. The editor applies suggestions through its usual versioned save.
use crate::ai::{
    interactions::Links,
    schema::{obj, s_max, strings_max},
};
use crate::error::{AppError, AppResult};
use crate::generation::{call_in, nothing, Call, Checked};
use crate::teaching_context::{owned_lesson, resolved_profile};
use crate::worksheet::{
    ai,
    checks::{choices, pattern_leak, pattern_sheet, sheet_text},
    store, AnswerFormat,
};
use crate::{vocabulary, AppState};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

const KEY: &str = "worksheet_choice_suggestions";
#[derive(Deserialize)]
pub(crate) struct Request {
    block_id: String,
    item_id: String,
    prompt: String,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Suggestion {
    options: Vec<String>,
    answer: String,
}

pub(crate) async fn preview(
    state: &AppState,
    teacher_id: i64,
    id: i64,
    req: Request,
) -> AppResult<Suggestion> {
    let db = &state.db;
    let ws = store::owned(db, id, teacher_id).await?;
    if ai::is_running(state, id).await? {
        return Err(AppError::Conflict("學習單正在產生，請稍後再試。".into()));
    }
    let content = store::latest(db, id).await?.content;
    let changed = || AppError::Conflict("題目已變更，請再試一次。".into());
    let block = content
        .blocks
        .iter()
        .find(|b| b.id == req.block_id)
        .ok_or_else(changed)?;
    let item = block
        .items
        .iter()
        .find(|i| {
            i.id == req.item_id
                && i.answer_format == Some(AnswerFormat::Choice)
                && i.prompt == req.prompt
        })
        .ok_or_else(changed)?;
    let fixed: Vec<_> = item
        .options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            (!o.trim().is_empty() && !item.suggested_option_indices.contains(&i)).then(|| o.clone())
        })
        .collect();
    if item.prompt.trim().is_empty() || fixed.len() > 4 || fixed.iter().flatten().count() == 4 {
        return Err(AppError::bad_request(
            "請填寫題目，並在四個選項中留出可建議的位置。",
        ));
    }
    let lesson = match ws.lesson_id {
        Some(l) => Some(owned_lesson(db, l, teacher_id).await?),
        None => None,
    };
    let profile = resolved_profile(
        db,
        teacher_id,
        ws.class_id,
        lesson
            .as_ref()
            .map_or("", |l| l.unit_class_profile.as_str()),
    )
    .await?;
    let mut passage = ws.material.numbered();
    // Look is editable. Prefer the examples students actually see over the initial memo.
    let examples = content
        .blocks
        .iter()
        .filter(|b| b.pattern_step == Some(crate::worksheet::PatternStep::Look))
        .flat_map(|b| &b.scaffolds)
        .map(|s| s.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    passage.push('\n');
    passage.push_str(&examples);
    let pattern = content
        .chosen
        .as_ref()
        .and_then(|c| c.settings.pattern.as_ref())
        .or(ws.settings.pattern.as_ref());
    let profile_text = format!("{}\n{}", profile.text, ws.request);
    let lex = vocabulary::active(state).await?;
    let cap = pattern_sheet::level_cap(&profile_text);
    let seen = format!("{passage} {}", item.prompt);
    let rule = pattern_leak::LeakRule::of(&content)
        .filter(|_| pattern_leak::before_rule(&content).any(|b| b.id == block.id));
    let unsafe_option = |s: &str| {
        rule.as_ref().is_some_and(|r| r.gives_away(s))
            || content
                .blocks
                .iter()
                .flat_map(|b| &b.items)
                .any(|other| !std::ptr::eq(other, item) && choices::reveals(s, &other.answer))
            || lex.as_ref().is_some_and(|l| {
                sheet_text::tokens(s).iter().any(|(_, _, t)| {
                    vocabulary::lookup(l, t).is_some_and(|h| h.level > cap)
                        && sheet_text::find_form(&seen, t).is_none()
                })
            })
    };
    let question = json!({
        "prompt":item.prompt,
        "instructions":block.instructions,
        "reference":item.answer,
        "evidence":item.evidence,
        "pattern":pattern,
        "fixed":fixed,
        "previous":item.options,
    });
    let fields = vec![
        ("question", "題目"),
        ("passage", "教材"),
        ("class_profile", "班級特性"),
    ];
    let c = Call {
        key: KEY,
        scaffold: "SC-WORKSHEET-CHOICES",
        schema_name: KEY,
        schema: obj(vec![
            ("options", strings_max(4, 150)),
            ("answer", s_max(150)),
        ]),
        vars: HashMap::from([
            ("question", question.to_string()),
            ("passage", passage),
            ("class_profile", profile_text),
        ]),
        required: fields.clone(),
        redact: fields,
        fake_context: json!({"task":KEY,"fixed":fixed}),
        max_tokens: 1800,
        temperature: 0.6,
        links: Links::worksheet(id),
        ..Default::default()
    };
    let (suggestion,_)=call_in(
        state,teacher_id,(lesson.map(|l|l.unit_id),ws.lesson_id),c,|_|vec![],
        |raw:&Suggestion|{
            let output=choices::validated(&raw.options,&raw.answer,&fixed,None,unsafe_option)
                .map(|options|Suggestion{options,answer:raw.answer.clone()});
            let mut problems=Vec::new();
            if output.is_none(){
                problems.push("保留固定選項，給四個不同且長度相近的簡易英文選項，不透露其他題答案，answer 要完全符合其中一項。".into());
            }
            Checked{output,problems}
        },nothing
    ).await?.map_err(|failure|AppError::bad_request(failure.into_message()))?;
    Ok(suggestion)
}
