//! OpenAI-compatible chat completions: the NCHC / 國網中心 model, and OpenAI's own API
//! (`AI_PROVIDER=openai`, GPT-5 and later).

use serde_json::{json, Map, Value};

use super::{LlmImage, LlmRequest, LlmResponse, ProviderError, Usage};
use crate::text::clip_chars;

/// OpenAI's own API. The text model's address is fixed: only the model and key are settings.
pub const OPENAI_BASE_URL: &str = "https://api.openai.com/v1";

/// Room added to an OpenAI reasoning model's token limit: `max_completion_tokens` counts the
/// reasoning as well as the answer, and a limit sized for the answer alone ends with nothing.
pub const REASONING_ROOM: u32 = 16_000;

/// How a reasoning model is asked: `Some(effort)` for OpenAI's own API (`AI_EFFORT`, mapped to
/// what it takes), `None` for an OpenAI-compatible server (NCHC), which takes `max_tokens` and a
/// temperature.
pub fn reasoning_effort(effort: &str) -> &'static str {
    match effort {
        "low" => "low",
        "medium" => "medium",
        _ => "high",
    }
}

/// What an OpenAI-compatible server is told about thinking (#626).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Thinking {
    /// A reasoning model (「推理型模型」): its thinking counts in `max_tokens`.
    pub room: bool,
    /// `reasoning_effort` to send; `None` = the model's default (nothing is sent).
    pub effort: Option<&'static str>,
}

impl Thinking {
    /// Extra `max_tokens` for the thinking: [`REASONING_ROOM`] when the model is a reasoning model
    /// or an effort is sent, otherwise 0.
    pub fn room_tokens(self) -> u32 {
        if self.room || self.effort.is_some() {
            REASONING_ROOM
        } else {
            0
        }
    }
}

/// The `reasoning_effort` an OpenAI-compatible server is sent for a stored effort: `low`, `medium`
/// and `high` as they are; anything else (`default`) sends nothing (#626).
pub fn compat_effort(effort: &str) -> Option<&'static str> {
    match effort {
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        _ => None,
    }
}

/// The user message: a plain string, or (with pictures) the text then one `image_url` part per
/// picture as a data URL.
pub(super) fn user_content(text: &str, images: &[LlmImage]) -> Value {
    if images.is_empty() {
        return json!(text);
    }
    let mut parts = vec![json!({ "type": "text", "text": text })];
    parts.extend(
        images
            .iter()
            .map(|i| json!({ "type": "image_url", "image_url": { "url": i.data_url() } })),
    );
    Value::Array(parts)
}

#[cfg(test)]
pub fn build_body(model: &str, req: &LlmRequest) -> Value {
    build_body_for(model, req, None, Thinking::default())
}

pub fn build_body_for(
    model: &str,
    req: &LlmRequest,
    reasoning: Option<&str>,
    thinking: Thinking,
) -> Value {
    let mut body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": req.system },
            { "role": "user", "content": user_content(&req.user, &req.images) }
        ],
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": req.schema_name, "schema": req.schema, "strict": true }
        }
    });
    if let Some(fields) = body.as_object_mut() {
        apply_limits(fields, req.max_tokens, req.temperature, reasoning, thinking);
    }
    body
}

/// The token limit and sampling of a chat completions body. OpenAI's own API (`reasoning`:
/// `Some(effort)`, GPT-5 and later) takes its own token field, which counts the reasoning too
/// ([`REASONING_ROOM`] is added), and the reasoning effort, and no temperature; an
/// OpenAI-compatible server (NCHC) takes `max_tokens` and the temperature, and `thinking` says
/// whether it is a reasoning model (「推理型模型」) and which `reasoning_effort` to send: either
/// gets [`REASONING_ROOM`] on top of `max_tokens`, since its thinking counts in the limit, so a
/// limit sized for the answer alone ends with nothing. Shared by [`build_body_for`] and the
/// Graphiti forwarder, which writes the rest of its body itself.
pub fn apply_limits(
    body: &mut Map<String, Value>,
    max_tokens: Option<u32>,
    temperature: Option<f32>,
    reasoning: Option<&str>,
    thinking: Thinking,
) {
    match reasoning {
        Some(effort) => {
            body.remove("temperature");
            body.insert("reasoning_effort".into(), json!(reasoning_effort(effort)));
            if let Some(max_tokens) = max_tokens {
                body.insert(
                    "max_completion_tokens".into(),
                    json!(max_tokens.saturating_add(REASONING_ROOM)),
                );
            }
        }
        None => {
            if let Some(max_tokens) = max_tokens {
                body.insert(
                    "max_tokens".into(),
                    json!(max_tokens.saturating_add(thinking.room_tokens())),
                );
            }
            if let Some(effort) = thinking.effort {
                body.insert("reasoning_effort".into(), json!(effort));
            }
            if let Some(temperature) = temperature {
                body.insert("temperature".into(), json!(temperature));
            }
        }
    }
}

pub fn endpoint(base_url: &str) -> String {
    format!("{}/chat/completions", base_url.trim_end_matches('/'))
}

pub fn parse_response(status: u16, body: &str) -> Result<LlmResponse, ProviderError> {
    if !(200..300).contains(&status) {
        return Err(super::http_error(status, body, None));
    }
    parse_body(body)
}

/// Reads the body of a successful chat completions call.
fn parse_body(body: &str) -> Result<LlmResponse, ProviderError> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::InvalidOutput(format!("response is not JSON: {e}")))?;
    let model_version = v["model"].as_str().unwrap_or_default().to_string();
    let message = message_of(&v)?;
    let content = message["content"]
        .as_str()
        .ok_or_else(|| ProviderError::InvalidOutput("no message content".into()))?;
    let json = super::parse_json_output(content)?;
    Ok(LlmResponse {
        json,
        model_version,
        usage: usage_of(&v),
    })
}

/// `choices[0].message` of a response, or the error for an answer that was refused, cut at the
/// token limit or filtered.
pub(super) fn message_of(v: &Value) -> Result<&Value, ProviderError> {
    let choice = &v["choices"][0];
    let message = &choice["message"];
    if let Some(refusal) = message["refusal"].as_str() {
        return Err(ProviderError::Refusal(clip_chars(refusal, 500)));
    }
    match choice["finish_reason"].as_str() {
        Some("length") => {
            let partial = message["content"].as_str().unwrap_or_default();
            return Err(ProviderError::MaxTokens {
                partial: partial.to_string(),
            });
        }
        Some("content_filter") => return Err(ProviderError::Refusal("content_filter".into())),
        _ => {}
    }
    Ok(message)
}

/// The tokens a response says it used, when it says.
pub(super) fn usage_of(v: &Value) -> Option<Usage> {
    v["usage"].is_object().then(|| Usage {
        prompt_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        completion_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        cached_tokens: v["usage"]["prompt_tokens_details"]["cached_tokens"]
            .as_u64()
            .unwrap_or(0),
        reasoning_tokens: v["usage"]["completion_tokens_details"]["reasoning_tokens"]
            .as_u64()
            .unwrap_or(0),
        transport_retries: 0,
    })
}

pub async fn call(
    http: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    reasoning: Option<&str>,
    thinking: Thinking,
    req: &LlmRequest,
) -> Result<LlmResponse, ProviderError> {
    let body = build_body_for(model, req, reasoning, thinking);
    parse_body(&super::post_json(http, &endpoint(base_url), api_key, &[], &body).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_uses_strict_json_schema() {
        let req = LlmRequest::new(
            "s",
            "u",
            "core_assist",
            json!({"type": "object"}),
            json!({}),
        );
        let b = build_body("nchc-model", &req);
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(b["messages"][1]["content"], "u");
        assert_eq!(b["response_format"]["type"], "json_schema");
        assert_eq!(b["response_format"]["json_schema"]["name"], "core_assist");
        assert_eq!(b["response_format"]["json_schema"]["strict"], true);
        assert_eq!(endpoint("http://h/v1/"), "http://h/v1/chat/completions");
        // Neither is sent unless the caller sets it.
        assert!(b.get("max_tokens").is_none());
        assert!(b.get("temperature").is_none());
        let bounded = req.max_tokens(6000).temperature(0.5);
        let b = build_body("nchc-model", &bounded);
        assert_eq!(b["max_tokens"], 6000);
        assert_eq!(b["temperature"], 0.5);
    }

    #[test]
    fn pictures_go_after_the_text_as_image_url_parts() {
        let req = LlmRequest::new(
            "s",
            "look",
            "prep_revise",
            json!({"type": "object"}),
            json!({}),
        )
        .images(vec![crate::ai::LlmImage {
            media_type: "image/jpeg",
            data: bytes::Bytes::from_static(b"\xFF\xD8\xFF"),
        }]);
        let b = build_body("m", &req);
        let content = &b["messages"][1]["content"];
        assert_eq!(content[0], json!({"type": "text", "text": "look"}));
        assert_eq!(content[1]["type"], "image_url");
        assert_eq!(
            content[1]["image_url"]["url"],
            "data:image/jpeg;base64,/9j/"
        );
        // Without pictures the content stays a plain string.
        let plain = req.images(Vec::new());
        assert_eq!(build_body("m", &plain)["messages"][1]["content"], "look");
    }

    #[test]
    fn parses_message_content() {
        let body = json!({
            "model": "nchc-model-2026",
            "choices": [{"finish_reason": "stop",
                         "message": {"role": "assistant", "content": "{\"level\":2,\"text\":\"面向\"}"}}]
        })
        .to_string();
        let r = parse_response(200, &body).unwrap();
        assert_eq!(r.model_version, "nchc-model-2026");
        assert_eq!(r.json["level"], 2);
    }

    #[test]
    fn length_refusal_and_errors() {
        let length = json!({"model": "m", "choices": [{"finish_reason": "length",
            "message": {"content": "{"}}]})
        .to_string();
        // What was written before the cut is handed back for diagnosis.
        assert_eq!(
            parse_response(200, &length),
            Err(ProviderError::MaxTokens {
                partial: "{".into()
            })
        );
        let refusal = json!({"model": "m", "choices": [{"finish_reason": "stop",
            "message": {"content": null, "refusal": "no"}}]})
        .to_string();
        assert!(matches!(
            parse_response(200, &refusal),
            Err(ProviderError::Refusal(_))
        ));
        assert!(matches!(
            parse_response(503, "busy"),
            Err(ProviderError::Overloaded { status: 503, .. })
        ));
    }
    #[test]
    fn openai_reasoning_models_get_their_own_token_field_and_no_temperature() {
        let req = LlmRequest::new("s", "u", "x", json!({"type": "object"}), json!({}))
            .max_tokens(4000)
            .temperature(0.4);
        let b = build_body_for("gpt-5.6-terra", &req, Some("medium"), Thinking::default());
        assert_eq!(b["reasoning_effort"], "medium");
        assert_eq!(b["max_completion_tokens"], 4000 + REASONING_ROOM);
        assert!(b.get("max_tokens").is_none());
        assert!(b.get("temperature").is_none());
        assert_eq!(b["response_format"]["json_schema"]["strict"], true);
        // NCHC is unchanged.
        let n = build_body("gemma", &req);
        assert_eq!(n["max_tokens"], 4000);
        assert_eq!(n["temperature"], json!(0.4f32));
        assert!(n.get("reasoning_effort").is_none());
        // The settings' efforts map onto what OpenAI takes.
        assert_eq!(reasoning_effort("low"), "low");
        assert_eq!(reasoning_effort("xhigh"), "high");
        assert_eq!(reasoning_effort("max"), "high");
    }

    #[test]
    fn a_thinking_model_gets_room_for_its_thinking() {
        let req =
            LlmRequest::new("s", "u", "x", json!({"type": "object"}), json!({})).max_tokens(6000);
        // A reasoning model's thinking counts in `max_tokens`: the room keeps the answer from
        // being cut off before it starts (#613).
        let thinking = build_body_for(
            "Kimi-K3",
            &req,
            None,
            Thinking {
                room: true,
                effort: None,
            },
        );
        assert_eq!(thinking["max_tokens"], 6000 + REASONING_ROOM);
        let plain = build_body_for("gemma-4-31B-it", &req, None, Thinking::default());
        assert_eq!(plain["max_tokens"], 6000);
    }

    #[test]
    fn an_nchc_effort_is_sent_with_room_and_temperature() {
        let req = LlmRequest::new("s", "u", "x", json!({"type": "object"}), json!({}))
            .max_tokens(6000)
            .temperature(0.4);
        let b = build_body_for(
            "gemma-4-31B-it",
            &req,
            None,
            Thinking {
                room: false,
                effort: Some("low"),
            },
        );
        assert_eq!(b["reasoning_effort"], "low");
        assert_eq!(b["max_tokens"], 6000 + REASONING_ROOM);
        assert!(b.get("temperature").is_some());
        assert!(b.get("max_completion_tokens").is_none());
    }

    #[test]
    fn the_model_default_sends_no_effort() {
        let req = LlmRequest::new("s", "u", "x", json!({"type": "object"}), json!({}))
            .max_tokens(6000)
            .temperature(0.4);
        let b = build_body_for("gemma-4-31B-it", &req, None, Thinking::default());
        assert!(b.get("reasoning_effort").is_none());
        assert_eq!(b["max_tokens"], 6000);
    }

    #[test]
    fn compat_efforts_map_to_what_the_gateway_takes() {
        assert_eq!(compat_effort("low"), Some("low"));
        assert_eq!(compat_effort("medium"), Some("medium"));
        assert_eq!(compat_effort("high"), Some("high"));
        assert_eq!(compat_effort("default"), None);
        assert_eq!(compat_effort("xhigh"), None);
    }

    #[test]
    fn nul_characters_are_dropped_from_the_output() {
        let body = json!({
            "model": "gpt-5.6-sol",
            "choices": [{"finish_reason": "stop", "message": {"content": "{\"items\":[{\"prompt\":\"a\\u0000b\",\"k\\u0000\":[\"\\u0000\"]}]}"}}]
        })
        .to_string();
        let r = parse_response(200, &body).unwrap();
        assert_eq!(r.json, json!({"items": [{"prompt": "ab", "k": [""]}]}));
    }
}
