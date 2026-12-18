//! The PI's switch of the text model (後台管理 → 平台設定 → 文字模型). Contract: docs/API.md
//! 「文字模型設定」.
//!
//! The environment (`AI_PROVIDER`, `AI_MODEL`, `AI_EFFORT`, `AI_TIMEOUT_SECS`) is the default;
//! `app_settings.ai_text_model` overrides it. A change is accepted only after one small test
//! call with the NEW settings succeeds (for OpenAI two: the plain call every feature makes, and
//! the prep chat's call with tools on the Responses API; the tool test also runs for the
//! OpenAI-compatible provider, where the tools go without a `response_format`), then it is saved
//! and becomes active in memory at once ([`AiClient::set_active`]); calls in flight finish with
//! the settings they started with.
//! A model that thinks before answering (`thinking`) is marked by the PI: its thinking counts in
//! `max_tokens`, so every call gets extra room on top of the limit.
//! Keys and addresses are never settable here, and neither are `anthropic` (overseas policy),
//! `fake` and `none`.

use std::time::Instant;

use serde_json::{json, Value};
use sqlx::PgPool;

use super::chat::{self, ChatMessage, ChatRequest, ToolChoice};
use super::interactions::{self, elapsed_ms, Finish, InteractionMeta};
use super::{ActiveAi, AiClient, AiSettings, AiSource, LlmRequest, ProviderError};
use crate::config::{AiProviderKind, COMPAT_EFFORTS, VALID_EFFORTS};
use crate::error::AppResult;
use crate::settings;
use crate::text::clip_chars;
use crate::AppState;

pub const TIMEOUT_MIN_SECS: u64 = 30;
pub const TIMEOUT_MAX_SECS: u64 = 900;
/// The test call never waits longer than this, whatever timeout is being set.
pub const TEST_TIMEOUT_CAP_SECS: u64 = 120;
const MODEL_MAX_CHARS: usize = 100;

/// `ai_interactions.module` of the test call.
pub const TEST_MODULE: &str = "admin_model_test";

/// What the PI may pick, with the label shown on the page.
pub const SELECTABLE: [(AiProviderKind, &str); 2] = [
    (AiProviderKind::OpenAi, "OpenAI（海外）"),
    (AiProviderKind::OpenAiCompatible, "國網中心（NCHC）"),
];

/// Suggested models per provider (the environment's own model is added to the list).
pub fn presets(kind: AiProviderKind) -> &'static [&'static str] {
    match kind {
        AiProviderKind::OpenAi => &[
            "gpt-6.2-sol",
            "gpt-6.3-astra",
            "gpt-5.6-sol",
            "gpt-5.6-terra",
        ],
        AiProviderKind::OpenAiCompatible => &[
            "gemma-4-31B-it",
            "gemma-4-26B-A4B-it",
            "Muse-Spark-Open-816B-A42B",
            "Mistral-Large-3-675B-Instruct-2512",
            "Inkling-2-Small",
            "Kimi-K3",
        ],
        _ => &[],
    }
}

/// Models that think before answering: their thinking counts in `max_tokens`, so every call gets
/// extra room on top ([`super::openai::REASONING_ROOM`]).
pub const THINKING_MODELS: [&str; 3] = ["Muse-Spark-Open-816B-A42B", "Inkling-2-Small", "Kimi-K3"];

/// The eight models of the blind comparison (#612), suggested on the 模型盲測 card.
pub const BLIND_SUGGESTED: [(AiProviderKind, &str); 8] = [
    (AiProviderKind::OpenAi, "gpt-6.2-sol"),
    (AiProviderKind::OpenAi, "gpt-6.3-astra"),
    (AiProviderKind::OpenAiCompatible, "gemma-4-31B-it"),
    (AiProviderKind::OpenAiCompatible, "gemma-4-26B-A4B-it"),
    (
        AiProviderKind::OpenAiCompatible,
        "Muse-Spark-Open-816B-A42B",
    ),
    (
        AiProviderKind::OpenAiCompatible,
        "Mistral-Large-3-675B-Instruct-2512",
    ),
    (AiProviderKind::OpenAiCompatible, "Inkling-2-Small"),
    (AiProviderKind::OpenAiCompatible, "Kimi-K3"),
];

/// Whether a model thinks by default: only the OpenAI-compatible provider has reasoning models,
/// and only the ones the PI may mark as thinking.
pub fn thinks_by_default(kind: AiProviderKind, model: &str) -> bool {
    kind == AiProviderKind::OpenAiCompatible && THINKING_MODELS.contains(&model.trim())
}

fn provider_label(kind: AiProviderKind) -> &'static str {
    SELECTABLE
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("", |(_, l)| l)
}

/// Checks a requested setting against what the PI may choose and what the environment offers.
/// The message is shown to the PI as is.
pub fn validate(
    ai: &AiClient,
    provider: &str,
    model: &str,
    effort: Option<&str>,
    thinking: Option<bool>,
    timeout_secs: u64,
) -> Result<AiSettings, String> {
    let kind = AiProviderKind::parse(provider)
        .filter(|k| SELECTABLE.iter().any(|(s, _)| s == k))
        .ok_or_else(|| "模型來源只能選「OpenAI」或「國網中心」。".to_string())?;
    if !ai.provider_configured(kind) {
        return Err(format!(
            "這個環境還沒有設定「{}」的金鑰或位址，不能選它。",
            provider_label(kind)
        ));
    }
    let model = model.trim();
    if model.is_empty() || model.chars().count() > MODEL_MAX_CHARS {
        return Err(format!("模型名稱要 1–{MODEL_MAX_CHARS} 個字元。"));
    }
    if !model
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '/'))
    {
        return Err("模型名稱只能用英文字母、數字和 . - _ : /，不能有空白。".to_string());
    }
    let effort = match kind {
        AiProviderKind::OpenAiCompatible => match effort.unwrap_or("default") {
            e if COMPAT_EFFORTS.contains(&e) => e.to_string(),
            _ => {
                return Err(
                    "國網中心模型的思考程度只能是 default（模型預設）、low、medium、high。"
                        .to_string(),
                )
            }
        },
        _ => match effort {
            Some(e) if !VALID_EFFORTS.contains(&e) => {
                return Err(format!("推理強度只能是 {}。", VALID_EFFORTS.join("、")));
            }
            Some(e) => e.to_string(),
            None => {
                let env = ai.env_default().effort.clone();
                if VALID_EFFORTS.contains(&env.as_str()) {
                    env
                } else {
                    "medium".to_string()
                }
            }
        },
    };
    if !(TIMEOUT_MIN_SECS..=TIMEOUT_MAX_SECS).contains(&timeout_secs) {
        return Err(format!(
            "等待時間要在 {TIMEOUT_MIN_SECS}–{TIMEOUT_MAX_SECS} 秒之間。"
        ));
    }
    // Only the OpenAI-compatible provider has reasoning models; OpenAI's own API gets its room
    // from the effort, so it never thinks.
    let thinking = match kind {
        AiProviderKind::OpenAiCompatible => {
            thinking.unwrap_or_else(|| thinks_by_default(kind, model))
        }
        _ => false,
    };
    Ok(AiSettings {
        kind,
        model: model.to_string(),
        effort,
        timeout_secs,
        thinking,
        compared: false,
    })
}

/// A stored override read back; `None` when it is malformed or no longer allowed (a key was
/// removed from the environment). A stored value from before the thinking switch has none: the
/// default by model applies.
fn parse_stored(ai: &AiClient, v: &Value) -> Option<AiSettings> {
    validate(
        ai,
        v["provider"].as_str()?,
        v["model"].as_str()?,
        Some(v["effort"].as_str()?),
        v["thinking"].as_bool(),
        v["timeout_secs"].as_u64()?,
    )
    .ok()
}

/// Startup: applies the PI's override when there is a valid one, and says which source is
/// active. A stored override that is no longer valid is ignored (the environment applies).
pub async fn load_override(ai: &AiClient, db: &PgPool) -> sqlx::Result<()> {
    let stored = settings::get_stored(db, settings::AI_TEXT_MODEL).await?;
    match stored {
        None => {}
        Some(s) => match parse_stored(ai, &s.value) {
            Some(active) => ai.set_active(active, AiSource::Admin),
            None => tracing::warn!(
                "the stored text model setting is not valid any more (provider not configured?); \
                 using the environment's"
            ),
        },
    }
    let (active, source) = ai.active_settings();
    tracing::info!(
        source = source.as_str(),
        provider = active.kind.as_str(),
        model = %active.model,
        effort = %active.effort,
        timeout_secs = active.timeout_secs,
        "text model in use"
    );
    Ok(())
}

/// Said when an OpenAI-compatible model refuses the thinking level it was sent (#626).
const MSG_EFFORT_REFUSED: &str = "這個模型不接受思考程度設定，請改選「模型預設」。";

/// Whether an OpenAI-compatible model refused its thinking level: HTTP 400 whose body names
/// `reasoning_effort` or LiteLLM's `UnsupportedParams` (Mistral-Large-3 on the NCHC gateway).
fn effort_refused(e: &ProviderError, candidate: &AiSettings) -> bool {
    candidate.kind == AiProviderKind::OpenAiCompatible
        && candidate.effort != "default"
        && matches!(e, ProviderError::Http { status: 400, body }
            if body.contains("reasoning_effort") || body.contains("UnsupportedParams"))
}

/// Why a test call failed, in words for the PI.
fn explain(e: &ProviderError, candidate: &AiSettings) -> String {
    if effort_refused(e, candidate) {
        return MSG_EFFORT_REFUSED.to_string();
    }
    match e {
        ProviderError::RateLimited { .. } => "用量太高，稍後再試。".into(),
        ProviderError::QuotaExceeded { .. } => {
            if candidate.kind == AiProviderKind::OpenAiCompatible {
                "國網中心回報這把金鑰的額度用完了，請向國網中心確認額度，或在 Coolify 換一把金鑰（OPENAI_COMPAT_API_KEY）。".to_string()
            } else {
                "額度用完，請到 OpenAI 帳戶提高上限或加值。".to_string()
            }
        }
        ProviderError::Overloaded { .. } => "模型服務忙碌，稍後再試。".into(),
        ProviderError::Timeout => {
            "模型沒有在時間內回應（可能模型名稱不對，或服務太忙）。".to_string()
        }
        ProviderError::Http { status, .. } => match status {
            401 | 403 => "金鑰被拒絕，或這個帳號沒有權限使用這個模型。".to_string(),
            400 | 404 => format!(
                "服務回報找不到這個模型或不接受這些設定（HTTP {status}）。請檢查模型名稱有沒有打錯。"
            ),
            429 => "服務回報用量太高或額度用完（HTTP 429）。".to_string(),
            s => format!("服務回報錯誤（HTTP {s}）。"),
        },
        ProviderError::Network(_) => "連不上模型服務。".to_string(),
        ProviderError::Refusal(_) => "模型拒絕回答測試題目。".to_string(),
        ProviderError::MaxTokens { .. } => {
            if candidate.kind == AiProviderKind::OpenAiCompatible && !candidate.thinking {
                "模型的輸出被截斷，測試沒有通過。如果這是會先思考的推理型模型，請勾選「推理型模型」再試一次。"
                    .to_string()
            } else {
                "模型的輸出被截斷，測試沒有通過。".to_string()
            }
        }
        ProviderError::InvalidOutput(_) => {
            "模型的回答不是要求的 JSON 格式，這個模型可能不適合。".to_string()
        }
        ProviderError::Disabled => "AI 沒有開啟。".to_string(),
        // Never for a test call (the PI is not limited); kept for completeness.
        ProviderError::DailyLimit => "已達每日 AI 用量上限。".to_string(),
    }
}

/// Why the tool test failed: a model that takes the plain call may still refuse tools. The
/// prefix names the API only for OpenAI (the Responses API); the OpenAI-compatible provider sends
/// the tools without a `response_format` (#613).
fn explain_tools(e: &ProviderError, candidate: &AiSettings) -> String {
    let why = if effort_refused(e, candidate) {
        MSG_EFFORT_REFUSED.to_string()
    } else {
        match e {
            ProviderError::Http {
                status: status @ (400 | 404),
                ..
            } => match candidate.kind {
                AiProviderKind::OpenAiCompatible => {
                    format!("這個模型不接受備課對話需要的工具呼叫（HTTP {status}）。")
                }
                _ => {
                    format!("這個模型不接受備課對話需要的「工具＋推理強度」呼叫（HTTP {status}）。")
                }
            },
            ProviderError::InvalidOutput(_) => {
                "模型對工具呼叫的回答讀不懂，這個模型可能不適合。".to_string()
            }
            other => explain(other, candidate),
        }
    };
    let prefix = if candidate.kind == AiProviderKind::OpenAi {
        "備課對話的工具呼叫測試（Responses API）沒有通過："
    } else {
        "備課對話的工具呼叫測試沒有通過："
    };
    format!("{prefix}{why}")
}

pub struct ChatProbe {
    pub tools: Vec<chat::ToolSpec>,
    pub schema_name: &'static str,
    pub schema: Value,
}

/// The test calls with `candidate`: the plain one, and the prep chat's ([`tools_test_call`]) for
/// OpenAI and the OpenAI-compatible provider. Returns the plain call's latency in milliseconds,
/// or the message for the PI.
pub(crate) async fn test_call(
    state: &AppState,
    teacher_id: i64,
    candidate: &AiSettings,
    probe: &ChatProbe,
) -> AppResult<Result<i32, String>> {
    let mut ai = state.ai.with_settings(candidate);
    ai.timeout = ai
        .timeout
        .min(std::time::Duration::from_secs(TEST_TIMEOUT_CAP_SECS));
    let latency_ms = match plain_test_call(state, teacher_id, candidate, &ai).await? {
        Ok(ms) => ms,
        Err(why) => return Ok(Err(why)),
    };
    if matches!(
        candidate.kind,
        AiProviderKind::OpenAi | AiProviderKind::OpenAiCompatible
    ) {
        if let Err(why) = tools_test_call(state, teacher_id, candidate, &ai, probe).await? {
            return Ok(Err(why));
        }
    }
    Ok(Ok(latency_ms))
}

fn test_meta(teacher_id: i64) -> InteractionMeta {
    InteractionMeta {
        teacher_id,
        module: TEST_MODULE,
        unit_id: None,
        lesson_id: None,
        scaffold_id: None,
        prompt_version_id: None,
        links: Default::default(),
    }
}

/// What a test call returned: its output, the model the provider reported, the tokens.
type Tested = (Value, String, Option<super::Usage>);

/// Runs one test call recorded as an `ai_interactions` row of module [`TEST_MODULE`] (provider
/// and model are the candidate's, so the log stays truthful): the latency, or the error.
async fn recorded(
    state: &AppState,
    teacher_id: i64,
    ai: &ActiveAi,
    snapshot: &Value,
    attempt: i32,
    call: impl std::future::Future<Output = Result<Tested, ProviderError>>,
) -> AppResult<Result<i32, ProviderError>> {
    let id = interactions::insert_interaction(
        &state.db,
        &test_meta(teacher_id),
        ai.provider_name(),
        &ai.model,
        snapshot,
        attempt,
        None,
    )
    .await?;
    let start = Instant::now();
    let result = call.await;
    if let Ok((_, _, usage)) = &result {
        interactions::record_usage_counted(&state.db, id, *usage, 0).await?;
    }
    let latency_ms = elapsed_ms(start);
    let (outcome, finish) = match result {
        Ok((output, model_version, _)) => (
            Ok(latency_ms),
            Finish {
                status: "shown",
                output: Some(output),
                citations: Vec::new(),
                check_results: None,
                model_version: Some(model_version),
                error_detail: None,
                latency_ms,
            },
        ),
        Err(e) => {
            let status = if e == ProviderError::Timeout {
                "timeout"
            } else {
                "error"
            };
            let detail = match &e {
                ProviderError::Http { status, body } => {
                    format!("HTTP {status}: {}", clip_chars(body, 500))
                }
                other => clip_chars(&other.to_string(), 500),
            };
            (
                Err(e),
                Finish {
                    status,
                    output: None,
                    citations: Vec::new(),
                    check_results: None,
                    model_version: None,
                    error_detail: Some(detail),
                    latency_ms,
                },
            )
        }
    };
    interactions::finish_interaction(&state.db, id, finish).await?;
    Ok(outcome)
}

/// The tiny call every feature's shape takes (strict JSON schema; chat completions on OpenAI and
/// NCHC).
async fn plain_test_call(
    state: &AppState,
    teacher_id: i64,
    candidate: &AiSettings,
    ai: &ActiveAi,
) -> AppResult<Result<i32, String>> {
    let req = LlmRequest {
        system: "This is a connection test. Reply only with the JSON object requested.".into(),
        user: "Return {\"ok\": true}.".into(),
        schema_name: "model_test",
        schema: json!({
            "type": "object",
            "properties": { "ok": { "type": "boolean" } },
            "required": ["ok"],
            "additionalProperties": false
        }),
        fake_context: json!({ "task": "model_test" }),
        attempt: 1,
        max_tokens: Some(64),
        temperature: None,
        images: Vec::new(),
    };
    let snapshot = json!({
        "purpose": "test call before the text model is switched",
        "system": req.system,
        "user": req.user,
        "settings": candidate.to_json(),
    });
    let call = async {
        ai.complete(&req)
            .await
            .map(|r| (r.json, r.model_version, r.usage))
    };
    Ok(recorded(state, teacher_id, ai, &snapshot, 1, call)
        .await?
        .map_err(|e| explain(&e, candidate)))
}

/// The prep chat's call, tiny: the chat's own tools (strict function schemas) and answer schema,
/// `tool_choice: "auto"`, `max_tokens: 64`. A model can take the plain call and still refuse
/// this one, so a model the chat could not use is never switched on. Answering in words or
/// calling a tool both pass (either way the model took the tools); no tool is run.
async fn tools_test_call(
    state: &AppState,
    teacher_id: i64,
    candidate: &AiSettings,
    ai: &ActiveAi,
    probe: &ChatProbe,
) -> AppResult<Result<i32, String>> {
    let system = "This is a connection test. Do not call any tool. Reply only with the JSON \
                  object requested.";
    let user = "Return {\"paragraphs\": [\"ok\"], \"follow_ups\": []}.";
    let req = ChatRequest {
        messages: vec![
            ChatMessage::System(system.into()),
            ChatMessage::User {
                text: user.into(),
                images: Vec::new(),
            },
        ],
        tools: probe.tools.clone(),
        tool_choice: ToolChoice::Auto,
        answer_schema_name: probe.schema_name,
        answer_schema: probe.schema.clone(),
        max_tokens: 64,
        cache_key: None,
        fake_context: json!({ "task": "model_test" }),
    };
    let snapshot = json!({
        "purpose": "test call with the prep chat's tools before the text model is switched",
        "system": system,
        "user": user,
        "settings": candidate.to_json(),
        "tools": req.tools.iter().map(|t| t.name).collect::<Vec<_>>(),
        "request": ai.chat_request_record(&req),
    });
    let call = async {
        let r = ai.complete_chat(&req).await?;
        let output = if r.tool_calls.is_empty() {
            match r.content.as_deref().filter(|c| !c.trim().is_empty()) {
                Some(c) => serde_json::from_str::<Value>(c)
                    .unwrap_or_else(|_| json!({ "text_chars": c.chars().count() })),
                None => return Err(ProviderError::InvalidOutput("no message content".into())),
            }
        } else {
            json!({ "tool_calls": r.tool_calls.iter().map(|c| c.name.clone()).collect::<Vec<_>>() })
        };
        Ok((output, r.model_version, r.usage))
    };
    Ok(recorded(state, teacher_id, ai, &snapshot, 2, call)
        .await?
        .map_err(|e| explain_tools(&e, candidate)))
}
