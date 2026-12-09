//! Deterministic offline provider for tests and CI. No network.
//!
//! Valid outputs pass the automatic checks (plan suggestions cite the first retrieved items).
//! Markers anywhere in the request text simulate failures:
//!
//! | marker            | effect                                                          |
//! |-------------------|-----------------------------------------------------------------|
//! | `FAKE_TIMEOUT`    | provider timeout                                                |
//! | `FAKE_ERROR`      | HTTP 500                                                        |
//! | `FAKE_REFUSAL`    | model refusal                                                   |
//! | `FAKE_RUNAWAY`    | first attempt runs to `max_tokens` in whitespace (with the partial output); the regeneration is normal |
//! | `FAKE_BLOCK`      | output that fails the checks (both attempts → `blocked`)        |
//! | `FAKE_BLOCK_ONCE` | first attempt fails the checks, the regeneration passes         |
//! | `FAKE_KB_EMPTY`   | plan suggestions: the model answers `kb_empty` (items irrelevant) |
//! | `FAKE_NO_DIFF`    | plan suggestions: differentiation fields left null (fails the check when the teacher's P3 includes differentiation) |
//!
//! The lesson SOP stages (`sop_passage_analysis`, `sop_objectives`, `sop_paragraph_goals`,
//! `sop_objective_english`; steps 5–7 use the worksheet's fakes) add their own markers:
//! see `crate::sop::fake`; the worksheet steps (`worksheet_*`) see `crate::worksheet::fake`;
//! the 備課對話 calls (`prep_*`) see `crate::prep::fake`; drafting objectives
//! (`objective_draft`, `objective_check`) see `crate::objectives::fake`.
//!
//! Task-specific behaviour read from `fake_context`:
//! * core assist level 2 with `goal_emphasis: true` names the goal-related dimensions
//!   (選文理由, 語言以外的內容目標, 課綱及考點);
//! * plan suggestions with `differentiation: true` fill `duration_min`, `support_note` and
//!   `extension_note`;
//! * material focuses quote up to three sentences of `material_text` verbatim (fewer when the
//!   material is short; none for an empty material); `FAKE_BLOCK` yields an English big idea
//!   with an excerpt that is not in the material.

pub(crate) mod support;

use serde_json::{json, Value};

use super::chat::{build_body, parse_response, ChatMessage, ChatRequest, ChatResponse};
use super::{LlmRequest, LlmResponse, ProviderError};

fn excerpt(s: &str, n: usize) -> String {
    s.chars()
        .filter(|c| !matches!(c, '「' | '」' | '『' | '』' | '?' | '？'))
        .take(n)
        .collect::<String>()
        .trim()
        .to_string()
}

/// 「問 Manna」 about one part of a 課堂活動 (#351): the part is left alone, or one text in it is
/// changed, so the teacher has a proposal to adopt.
fn part_ask(ctx: &Value, no_change: bool) -> Value {
    if no_change {
        return json!({
            "reply": "（測試）這一部分不用改。",
            "changed": false,
            "part": ctx["value"],
        });
    }
    let mut part = ctx["value"].clone();
    match ctx["part"].as_str() {
        // 學習目標: the first goal's 中文.
        Some("goals") => {
            if let Some(goal) = part.get_mut(0) {
                let zh = goal
                    .get("zh")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                goal["zh"] = json!(format!("{zh}（Manna 改過）"));
            }
        }
        Some("prepare") => change_text(&mut part, "background", "（Manna 改過）"),
        Some("step") => change_text(&mut part, "title", "（改）"),
        _ => change_text(&mut part, "review", "（Manna 改過）"),
    }
    json!({
        "reply": "（測試）照你的要求改好了。",
        "changed": true,
        "part": part,
    })
}

/// `part[key]` with `suffix` added to its text.
fn change_text(part: &mut Value, key: &str, suffix: &str) {
    let text = part
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    part[key] = json!(format!("{text}{suffix}"));
}

pub fn complete(req: &LlmRequest, model: &str) -> Result<LlmResponse, ProviderError> {
    let context_text = req.fake_context.to_string();
    let has = |marker: &str| req.user.contains(marker) || context_text.contains(marker);
    if has("FAKE_TIMEOUT") {
        return Err(ProviderError::Timeout);
    }
    if has("FAKE_ERROR") {
        return Err(ProviderError::Http {
            status: 500,
            body: "fake provider error".into(),
        });
    }
    if has("FAKE_REFUSAL") {
        return Err(ProviderError::Refusal("fake refusal".into()));
    }
    // The SIOP self-check of a turn times out the first time it runs (see `prep::fake`).
    if req.fake_context["task"] == "siop_selfcheck"
        && req.fake_context["run_no"] == 1
        && has("FAKE_SIOP_FAIL_FIRST")
    {
        return Err(ProviderError::Timeout);
    }
    if has("FAKE_RUNAWAY") && req.attempt == 1 {
        // What gemma does when constrained decoding leaves it nothing it wants to write: an
        // unfinished object, then whitespace until max_tokens.
        return Err(ProviderError::MaxTokens {
            partial: format!(
                "{{\n  \"{}\": [\n    {{\n      \"title_en\": \"Before you read\"\n    {}",
                req.schema_name,
                "    \n".repeat(1500)
            ),
        });
    }
    // FAKE_BLOCK_ONCE contains FAKE_BLOCK, so test it first.
    let invalid = if has("FAKE_BLOCK_ONCE") {
        req.attempt == 1
    } else {
        has("FAKE_BLOCK")
    };
    let ctx = &req.fake_context;
    let json = match ctx["task"].as_str() {
        Some("teacher_memory_extract") => crate::memory::fake_extract(ctx),
        Some("worksheet_text_polish") => json!({
            "text": ctx["original"].as_str().unwrap_or_default().replace("Kindly ", "Please "),
        }),
        Some("prep_activity_part") => part_ask(ctx, has("FAKE_NO_CHANGE")),
        Some("core_assist") => core_assist(ctx, invalid),
        Some("plan_suggest") => {
            plan_suggest(ctx, invalid, has("FAKE_KB_EMPTY"), has("FAKE_NO_DIFF"))
        }
        Some("material_focuses") => material_focuses(ctx, invalid),
        // The lesson SOP stages have their own markers (see `sop::fake`).
        Some("sop_passage_analysis") => crate::sop::fake::analysis(ctx, req.attempt, &has),
        Some("sop_objectives") => crate::sop::fake::objectives(ctx, req.attempt, &has),
        Some("sop_paragraph_goals") => crate::sop::fake::goals(ctx, req.attempt, &has),
        Some("sop_objective_english") => crate::sop::fake::english(ctx, req.attempt, &has),
        // The worksheet steps (see `worksheet::fake`).
        Some("worksheet_tasks") => crate::worksheet::fake::tasks(ctx, req.attempt, &has),
        Some("worksheet_warmup") => crate::worksheet::fake::warmup(ctx, req.attempt, &has),
        Some("worksheet_scaffolds") => crate::worksheet::fake::scaffolds(ctx, req.attempt, &has),
        Some("worksheet_exit_ticket") => {
            crate::worksheet::fake::exit_ticket(ctx, req.attempt, &has)
        }
        // Worksheet templates (see `worksheet::fake`).
        Some("worksheet_template_outline") => {
            crate::worksheet::fake::template_outline(ctx, req.attempt, &has)
        }
        Some("worksheet_template_details") => {
            crate::worksheet::fake::template_details(ctx, req.attempt, &has)
        }
        Some("worksheet_template_section") => {
            crate::worksheet::fake::template_section(ctx, req.attempt, &has)
        }
        // 閱讀理解題／分層練習 (see `worksheet::fake`).
        Some("worksheet_bloom_level") => {
            crate::worksheet::fake::bloom_level(ctx, req.attempt, &has)
        }
        // 差異化學習單 (see `worksheet::fake::tiered_level`).
        Some("worksheet_tiered_level") => {
            crate::worksheet::fake::tiered_level(ctx, req.attempt, &has)
        }
        Some("worksheet_bloom_check") => {
            crate::worksheet::fake::bloom_check(ctx, req.attempt, &has)
        }
        // 詞彙級別檢查：字義與換字 (see `worksheet::fake::vocab`).
        Some("worksheet_vocab_gloss") => {
            crate::worksheet::fake::vocab::gloss(ctx, req.attempt, &has)
        }
        Some("worksheet_vocab_replace") => {
            crate::worksheet::fake::vocab::replace(ctx, req.attempt, &has)
        }
        // 逐區修改 (see `worksheet::fake`).
        Some("worksheet_block_revise") => {
            crate::worksheet::fake::block_revise(ctx, req.attempt, &has)
        }
        // 備課對話 (see `prep::fake`).
        Some("prep_activity") => crate::prep::fake::activity(ctx, req.attempt, &has),
        Some("prep_ask") => crate::prep::fake::ask(ctx, req.attempt, &has),
        // 內容目標與語言目標的草擬與審查 (see `objectives::fake`).
        Some("objective_draft") => crate::objectives::fake::draft(ctx, req.attempt, &has),
        Some("objective_check") => crate::objectives::fake::check(ctx, req.attempt, &has),
        // SIOP 自我檢核 (see `prep::fake`).
        Some("siop_selfcheck") => crate::prep::fake::selfcheck(ctx, req.attempt, &has),
        Some("siop_draft_check") => crate::prep::draft_check::fake(
            ctx,
            has("[[draft-rewrite-always]]") || (req.attempt == 1 && has("[[draft-rewrite-once]]")),
        ),
        other => {
            return Err(ProviderError::InvalidOutput(format!(
                "fake provider: unknown task {other:?}"
            )))
        }
    };
    // Pictures that came with the request are recorded in the reply of the revisions (the only
    // calls that take any), so a test can tell that they arrived: 「（收到 2 張圖片）」.
    let mut json = json;
    if !req.images.is_empty() {
        if let Some(reply) = json["reply"].as_str() {
            json["reply"] = json!(format!("{reply}（收到 {} 張圖片）", req.images.len()));
        }
    }
    Ok(LlmResponse {
        json,
        model_version: format!("{model}-fake-1"),
        usage: None,
    })
}

fn core_assist(ctx: &Value, invalid: bool) -> Value {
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

fn plan_suggest(ctx: &Value, invalid: bool, kb_empty: bool, no_diff: bool) -> Value {
    if kb_empty {
        return json!({ "kb_empty": true, "suggestions": [] });
    }
    if invalid {
        return json!({
            "kb_empty": false,
            "suggestions": [{
                "title": "未經檢索的建議",
                "body": "這是一個引用不存在條目的建議。",
                "activity_type": null,
                "icap_level": null,
                "citations": ["NOT-A-REAL-CODE"],
                "duration_min": null,
                "support_note": null,
                "extension_note": null
            }]
        });
    }
    let differentiation = ctx["differentiation"] == true && !no_diff;
    let items = ctx["items"].as_array().cloned().unwrap_or_default();
    let suggestions: Vec<Value> = items
        .iter()
        .take(2)
        .enumerate()
        .map(|(i, it)| {
            let code = it["item_code"].as_str().unwrap_or_default();
            let title = it["title"].as_str().unwrap_or_default();
            let (duration, support, extension) = if differentiation {
                (
                    json!(10 + 5 * i),
                    json!("提供句型框架與兩個完成的例句，讓程度較弱的學生先照著改寫。"),
                    json!("請程度較好的學生改寫成更正式的語氣，並說明差別。"),
                )
            } else {
                (Value::Null, Value::Null, Value::Null)
            };
            json!({
                "title": format!("（測試建議）{title}"),
                "body": format!("參考條目 {code}「{title}」，安排一段兩兩練習：學生先觀察例句，再各自造句並互相檢查。這是測試用的示範建議。"),
                "activity_type": "配對討論",
                "icap_level": "interactive",
                "citations": [code],
                "duration_min": duration,
                "support_note": support,
                "extension_note": extension
            })
        })
        .collect();
    json!({ "kb_empty": suggestions.is_empty(), "suggestions": suggestions })
}

/// Sentences of `text` (split after . ! ? 。 ！ ？ and at line breaks), trimmed; each one is a
/// verbatim substring of `text`.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | '\n') {
            let end = i + c.len_utf8();
            out.push(text[start..end].trim());
            start = end;
        }
    }
    out.push(text[start..].trim());
    out.retain(|s| s.chars().count() >= 6);
    out
}

fn material_focuses(ctx: &Value, invalid: bool) -> Value {
    if invalid {
        return json!({ "candidates": [{
            "big_idea": "Inversion",
            "rationale": "This passage is invented.",
            "excerpt": "This sentence does not appear in the material."
        }]});
    }
    let text = ctx["material_text"].as_str().unwrap_or_default();
    let candidates: Vec<Value> = sentences(text)
        .into_iter()
        .take(3)
        .enumerate()
        .map(|(i, s)| {
            json!({
                "big_idea": format!("（測試候選 {}）{}", i + 1, excerpt(s, 16)),
                "rationale": "這段教材可以讓學生觀察語言形式與內容，這是測試用的示範說明。",
                "excerpt": s
            })
        })
        .collect();
    json!({ "candidates": candidates })
}

// ---------------------------------------------------------------- tool calls (the prep chat)

/// The fake provider's tool call, through the same request and response shapes as
/// [`super::chat::call`]: the
/// body is built and checked the way OpenAI reads it ([`check_chat_body`]; a body it would refuse is
/// answered with HTTP 400, classified like a real one), the scripted answer is written as a
/// Responses body (a reasoning item first, as a reasoning model returns it) and read back with
/// [`super::chat::parse_response`]. The tool loop's tests thus send the reasoning and the calls back the way
/// production does, without the network.
pub(crate) fn chat_call(
    model: &str,
    effort: &str,
    req: &ChatRequest,
    script: impl FnOnce(&ChatRequest, &str) -> Result<ChatResponse, ProviderError>,
) -> Result<ChatResponse, ProviderError> {
    if let Err(why) = check_chat_body(&build_body(model, effort, req)) {
        let body = json!({ "error": { "message": why, "type": "invalid_request_error" } });
        return Err(super::http_error(400, &body.to_string(), None));
    }
    let answer = script(req, model)?;
    let step = req
        .messages
        .iter()
        .filter(|m| matches!(m, ChatMessage::Assistant { .. }))
        .count();
    parse_response(200, &chat_wire(&answer, step).to_string())
}

/// What a stateless (`store: false`) request with tools must not contain: an output with no call
/// before it or a call with no output after it (OpenAI answers 400), reasoning sent back without
/// its encrypted content (nothing is stored to look it up), an item that refers to a stored one
/// by `id` (the replay rule of `chat::replay_item`: only reasoning keeps its id), a non-strict
/// tool.
pub(crate) fn check_chat_body(body: &Value) -> Result<(), String> {
    if body["store"] != json!(false) {
        return Err("store must be false".into());
    }
    if !body["include"]
        .as_array()
        .is_some_and(|i| i.contains(&json!("reasoning.encrypted_content")))
    {
        return Err("include must ask for reasoning.encrypted_content".into());
    }
    if body["reasoning"]["effort"].as_str().is_none() {
        return Err("no reasoning effort".into());
    }
    for tool in body["tools"].as_array().into_iter().flatten() {
        if tool["type"] != "function" || tool["strict"] != json!(true) {
            return Err(format!("tool {} is not a strict function", tool["name"]));
        }
    }
    let input = body["input"].as_array().cloned().unwrap_or_default();
    let mut calls: Vec<&str> = Vec::new();
    for (k, item) in input.iter().enumerate() {
        let call_id = item["call_id"].as_str().unwrap_or_default();
        match item["type"].as_str() {
            Some("reasoning") => {
                if item["encrypted_content"].as_str().is_none() {
                    return Err(format!(
                        "reasoning item {k} has no encrypted_content (items are not stored)"
                    ));
                }
                continue;
            }
            Some("function_call") => {
                let answered = input[k + 1..].iter().any(|later| {
                    later["type"] == "function_call_output" && later["call_id"] == call_id
                });
                if !answered {
                    return Err(format!("No tool output found for function call {call_id}."));
                }
                calls.push(call_id);
            }
            Some("function_call_output") if !calls.contains(&call_id) => {
                return Err(format!(
                    "No tool call found for function call output with call_id {call_id}."
                ));
            }
            _ => {}
        }
        if item.get("id").is_some() {
            return Err(format!("input item {k} refers to a stored item by id"));
        }
    }
    Ok(())
}

/// A scripted answer as the body `POST /v1/responses` returns.
fn chat_wire(answer: &ChatResponse, step: usize) -> Value {
    let mut output = vec![json!({
        "type": "reasoning", "id": format!("rs_fake_{step}"), "summary": [],
        "encrypted_content": format!("fake-encrypted-reasoning-{step}"),
    })];
    if answer.tool_calls.is_empty() {
        output.push(json!({
            "type": "message", "id": format!("msg_fake_{step}"), "status": "completed",
            "role": "assistant",
            "content": [{ "type": "output_text", "annotations": [],
                          "text": answer.content.clone().unwrap_or_default() }],
        }));
    }
    output.extend(answer.tool_calls.iter().enumerate().map(|(k, c)| {
        json!({
            "type": "function_call", "id": format!("fc_fake_{step}_{k}"), "status": "completed",
            "call_id": c.id, "name": c.name, "arguments": c.arguments,
        })
    }));
    let mut wire = json!({
        "id": format!("resp_fake_{step}"), "object": "response", "status": "completed",
        "model": answer.model_version, "output": output,
    });
    if let Some(u) = answer.usage {
        wire["usage"] = json!({
            "input_tokens": u.prompt_tokens,
            "input_tokens_details": { "cached_tokens": u.cached_tokens },
            "output_tokens": u.completion_tokens,
            "output_tokens_details": { "reasoning_tokens": u.reasoning_tokens },
            "total_tokens": u.prompt_tokens + u.completion_tokens,
        });
    }
    wire
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::schemas::{CoreAssistOutput, MaterialFocusesOutput, PlanSuggestOutput};
    use crate::checks;

    fn req(user: &str, ctx: Value, attempt: i32) -> LlmRequest {
        LlmRequest::new(String::new(), user, "x", json!({}), ctx).attempt(attempt)
    }

    #[test]
    fn core_outputs_pass_checks_at_every_level() {
        for level in 1..=3u8 {
            let ctx = json!({"task": "core_assist", "level": level, "question_help": "說明",
                             "big_idea": "倒裝句", "teacher_answer": "學生會用 Not only？"});
            let r = complete(&req("", ctx, 1), "m").unwrap();
            let out: CoreAssistOutput = serde_json::from_value(r.json).unwrap();
            let results = checks::check_core_assist(&out, level);
            assert!(checks::all_passed(&results), "level {level}: {results:?}");
        }
    }

    #[test]
    fn plan_outputs_cite_first_items() {
        let ctx = json!({"task": "plan_suggest", "items": [
            {"item_code": "A-1", "title": "倒裝句"}, {"item_code": "B-2", "title": "子句"},
            {"item_code": "C-3", "title": "其他"}]});
        let r = complete(&req("", ctx, 1), "m").unwrap();
        let out: PlanSuggestOutput = serde_json::from_value(r.json).unwrap();
        assert_eq!(checks::cited_codes(&out), vec!["A-1", "B-2"]);
    }

    #[test]
    fn markers() {
        let ctx = json!({"task": "plan_suggest", "items": [{"item_code": "A-1", "title": "t"}]});
        assert_eq!(
            complete(&req("note FAKE_TIMEOUT", ctx.clone(), 1), "m"),
            Err(ProviderError::Timeout)
        );
        let blocked = complete(&req("FAKE_BLOCK", ctx.clone(), 2), "m").unwrap();
        assert_eq!(
            blocked.json["suggestions"][0]["citations"][0],
            "NOT-A-REAL-CODE"
        );
        let once1 = complete(&req("FAKE_BLOCK_ONCE", ctx.clone(), 1), "m").unwrap();
        let once2 = complete(&req("FAKE_BLOCK_ONCE", ctx.clone(), 2), "m").unwrap();
        assert_eq!(
            once1.json["suggestions"][0]["citations"][0],
            "NOT-A-REAL-CODE"
        );
        assert_eq!(once2.json["suggestions"][0]["citations"][0], "A-1");
        let empty = complete(&req("FAKE_KB_EMPTY", ctx, 1), "m").unwrap();
        assert_eq!(empty.json, json!({"kb_empty": true, "suggestions": []}));
    }

    #[test]
    fn core_level2_goal_emphasis() {
        let ctx = json!({"task": "core_assist", "level": 2, "goal_emphasis": true});
        let r = complete(&req("", ctx, 1), "m").unwrap();
        let out: CoreAssistOutput = serde_json::from_value(r.json).unwrap();
        assert!(out.text.contains("選這篇課文或教材的理由"));
        assert!(checks::all_passed(&checks::check_core_assist(&out, 2)));
    }

    #[test]
    fn plan_differentiation_fields() {
        let ctx = json!({"task": "plan_suggest", "differentiation": true,
                         "items": [{"item_code": "A-1", "title": "t"}]});
        let r = complete(&req("", ctx.clone(), 1), "m").unwrap();
        let out: PlanSuggestOutput = serde_json::from_value(r.json).unwrap();
        assert!(checks::all_passed(&checks::check_plan_differentiation(
            &out, true
        )));
        let r = complete(&req("FAKE_NO_DIFF", ctx, 1), "m").unwrap();
        let out: PlanSuggestOutput = serde_json::from_value(r.json).unwrap();
        assert_eq!(out.suggestions[0].duration_min, None);
        assert!(!checks::all_passed(&checks::check_plan_differentiation(
            &out, true
        )));
    }

    #[test]
    fn material_candidates_quote_the_material() {
        let text = "Not only does Taiwan have mountains, but it also has beaches.\n夜市是台灣很有名的文化。\n短\nHe never gives up!";
        let ctx = json!({"task": "material_focuses", "material_text": text});
        let r = complete(&req("", ctx, 1), "m").unwrap();
        let out: MaterialFocusesOutput = serde_json::from_value(r.json).unwrap();
        assert_eq!(out.candidates.len(), 3);
        for c in &out.candidates {
            assert!(text.contains(&c.excerpt), "{}", c.excerpt);
        }
        assert!(checks::all_passed(&checks::check_material_focuses(
            &out, text
        )));
        let empty = complete(
            &req(
                "",
                json!({"task": "material_focuses", "material_text": ""}),
                1,
            ),
            "m",
        )
        .unwrap();
        assert_eq!(empty.json, json!({"candidates": []}));
        let blocked = complete(
            &req(
                "FAKE_BLOCK",
                json!({"task": "material_focuses", "material_text": text}),
                1,
            ),
            "m",
        )
        .unwrap();
        let out: MaterialFocusesOutput = serde_json::from_value(blocked.json).unwrap();
        assert!(!checks::all_passed(&checks::check_material_focuses(
            &out, text
        )));
    }

    // ------------------------------------------------------------ tool calls (the prep chat)

    use super::super::chat::tests::{request, second_request};
    use super::super::chat::ToolCall;
    use super::super::Usage;

    /// The fake's scripted tool loop: one `read_block` call, then the answer.
    fn script(req: &ChatRequest, model: &str) -> Result<ChatResponse, ProviderError> {
        let answered = req
            .messages
            .iter()
            .any(|m| matches!(m, ChatMessage::Tool { .. }));
        let usage = Some(Usage {
            prompt_tokens: 900,
            completion_tokens: 40,
            cached_tokens: if answered { 768 } else { 0 },
            reasoning_tokens: 25,
            transport_retries: 0,
        });
        Ok(if answered {
            ChatResponse {
                content: Some("{\"paragraphs\":[\"done\"],\"follow_ups\":[]}".into()),
                tool_calls: vec![],
                replay: vec![],
                model_version: format!("{model}-1"),
                usage,
            }
        } else {
            ChatResponse {
                content: None,
                tool_calls: vec![ToolCall {
                    id: "call_0".into(),
                    name: "read_block".into(),
                    arguments: "{\"block_id\":\"b1\"}".into(),
                }],
                replay: vec![],
                model_version: format!("{model}-1"),
                usage,
            }
        })
    }

    #[test]
    fn the_fake_runs_a_two_step_tool_loop_through_the_responses_shapes() {
        let mut req = request();
        // 1: a function call, with the reasoning item to send back.
        let first = chat_call("fake-model", "medium", &req, script).unwrap();
        assert_eq!(first.content, None);
        assert_eq!(first.tool_calls[0].id, "call_0");
        assert_eq!(first.model_version, "fake-model-1");
        let kinds: Vec<&str> = first
            .replay
            .iter()
            .map(|i| i["type"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["reasoning", "function_call"]);
        let u = first.usage.unwrap();
        assert_eq!((u.cached_tokens, u.reasoning_tokens), (0, 25));
        // 2: the call and its output go back after the reasoning; the answer is the message.
        req.messages.push(ChatMessage::Assistant {
            content: first.content.clone(),
            tool_calls: first.tool_calls.clone(),
            replay: first.replay.clone(),
        });
        req.messages.push(ChatMessage::Tool {
            call_id: "call_0".into(),
            content: "區塊內容".into(),
        });
        let body = build_body("fake-model", "medium", &req);
        let input = body["input"].as_array().unwrap();
        assert_eq!(
            input[3],
            json!({"type": "reasoning", "id": "rs_fake_0", "summary": [],
                   "encrypted_content": "fake-encrypted-reasoning-0"})
        );
        assert_eq!(
            input[4],
            json!({"type": "function_call", "call_id": "call_0", "name": "read_block",
                   "arguments": "{\"block_id\":\"b1\"}"})
        );
        assert_eq!(
            input[5],
            json!({"type": "function_call_output", "call_id": "call_0", "output": "區塊內容"})
        );
        assert_eq!(check_chat_body(&body), Ok(()));
        let last = chat_call("fake-model", "medium", &req, script).unwrap();
        assert!(last.tool_calls.is_empty() && last.replay.is_empty());
        assert_eq!(
            last.content.as_deref(),
            Some("{\"paragraphs\":[\"done\"],\"follow_ups\":[]}")
        );
        let u = last.usage.unwrap();
        assert_eq!(
            (
                u.prompt_tokens,
                u.completion_tokens,
                u.cached_tokens,
                u.reasoning_tokens
            ),
            (900, 40, 768, 25)
        );
    }

    #[test]
    fn the_fake_refuses_what_a_stateless_request_must_not_send() {
        // An output whose call is missing.
        let mut orphan = request();
        orphan.messages.push(ChatMessage::Tool {
            call_id: "c9".into(),
            content: "x".into(),
        });
        match chat_call("m", "low", &orphan, script) {
            Err(ProviderError::Http { status: 400, body }) => {
                assert!(body.contains("No tool call found"), "{body}")
            }
            other => panic!("{other:?}"),
        }
        // A call whose output is missing.
        let mut unanswered = request();
        unanswered.messages.push(ChatMessage::Assistant {
            content: None,
            tool_calls: vec![ToolCall {
                id: "c1".into(),
                name: "read_block".into(),
                arguments: "{}".into(),
            }],
            replay: vec![],
        });
        assert!(matches!(
            chat_call("m", "low", &unanswered, script),
            Err(ProviderError::Http { status: 400, .. })
        ));
        // Reasoning without its encrypted content, and a call that keeps its stored id.
        let mut body = build_body("m", "low", &second_request());
        assert_eq!(check_chat_body(&body), Ok(()));
        body["input"][3]
            .as_object_mut()
            .unwrap()
            .remove("encrypted_content");
        assert!(check_chat_body(&body)
            .unwrap_err()
            .contains("encrypted_content"));
        let mut body = build_body("m", "low", &second_request());
        body["input"][4]["id"] = json!("fc_1");
        assert!(check_chat_body(&body).unwrap_err().contains("by id"));
        let mut body = build_body("m", "low", &request());
        body["store"] = json!(true);
        assert!(check_chat_body(&body).is_err());
        // The scripted errors pass through unchanged.
        let timeout = chat_call("m", "low", &request(), |_, _| Err(ProviderError::Timeout));
        assert_eq!(timeout, Err(ProviderError::Timeout));
    }
}
