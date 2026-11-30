//! Anthropic Messages API over raw HTTP (there is no official Rust SDK).
//!
//! Demo environment only — `Config` refuses to start with this provider unless `DEMO_MODE=true`.
//!
//! Request rules for the configured model (claude-opus-5-5 by default):
//! * structured output through `output_config.format` (JSON schema); depth through
//!   `output_config.effort`;
//! * no `thinking` field (adaptive thinking is on by default; `disabled`/`budget_tokens` 400);
//! * no `temperature`/`top_p`/`top_k` (400 on this API version), no assistant prefill;
//! * no server-side `fallbacks`: the spec forbids silently switching models, every output must
//!   be attributable to one model version.

use serde_json::{json, Value};

use super::{LlmRequest, LlmResponse, ProviderError};

pub const API_URL: &str = "https://api.anthropic.com/v1/messages";
pub const API_VERSION: &str = "2026-10-21";
pub const MAX_TOKENS: u32 = 16000;

/// The user message: a plain string, or (with pictures) the pictures as `image` blocks and then
/// the text.
fn user_content(req: &LlmRequest) -> Value {
    if req.images.is_empty() {
        return json!(req.user);
    }
    use base64::Engine;
    let mut parts: Vec<Value> = req
        .images
        .iter()
        .map(|i| {
            json!({
                "type": "image",
                "source": {
                    "type": "base64",
                    "media_type": i.media_type,
                    "data": base64::engine::general_purpose::STANDARD.encode(&i.data),
                }
            })
        })
        .collect();
    parts.push(json!({ "type": "text", "text": req.user }));
    Value::Array(parts)
}

pub fn build_body(model: &str, effort: &str, req: &LlmRequest) -> Value {
    json!({
        "model": model,
        "max_tokens": MAX_TOKENS,
        "system": req.system,
        "messages": [{ "role": "user", "content": user_content(req) }],
        "output_config": {
            "effort": effort,
            "format": { "type": "json_schema", "schema": req.schema }
        }
    })
}

/// Interprets an HTTP response from the Messages API. A failed status is classified like every
/// other provider's ([`super::http_error`]): 429 is a rate limit (or a used-up quota), 5xx and
/// 529 an overload, 408/504 a timeout, so the guard repeats and cools down the same way.
pub fn parse_response(status: u16, body: &str) -> Result<LlmResponse, ProviderError> {
    if !(200..300).contains(&status) {
        return Err(super::http_error(status, body, None));
    }
    parse_body(body)
}

/// Reads the body of a successful Messages call.
fn parse_body(body: &str) -> Result<LlmResponse, ProviderError> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::InvalidOutput(format!("response is not JSON: {e}")))?;
    let model_version = v["model"].as_str().unwrap_or_default().to_string();

    // stop_reason first: a refusal or truncated output may not match the schema.
    if v["stop_reason"] == "refusal" {
        let detail = v["stop_details"]["category"]
            .as_str()
            .map(|c| format!("category={c}"))
            .unwrap_or_else(|| "refusal".into());
        return Err(ProviderError::Refusal(detail));
    }

    let text: String = v["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect()
        })
        .unwrap_or_default();
    if v["stop_reason"] == "max_tokens" {
        // Kept for diagnosis only.
        return Err(ProviderError::MaxTokens { partial: text });
    }
    if text.trim().is_empty() {
        return Err(ProviderError::InvalidOutput("no text content".into()));
    }
    let json = super::parse_json_output(&text)?;
    let usage = &v["usage"];
    let usage = usage["input_tokens"]
        .as_u64()
        .zip(usage["output_tokens"].as_u64())
        .map(|(input, completion_tokens)| {
            // Messages reports uncached input, cache reads and cache writes separately.
            let cached_tokens = usage["cache_read_input_tokens"].as_u64().unwrap_or(0);
            let cache_write = usage["cache_creation_input_tokens"].as_u64().unwrap_or(0);
            super::Usage {
                prompt_tokens: input
                    .saturating_add(cached_tokens)
                    .saturating_add(cache_write),
                completion_tokens,
                cached_tokens,
                ..Default::default()
            }
        });
    Ok(LlmResponse {
        json,
        model_version,
        usage,
    })
}

pub async fn call(
    http: &reqwest::Client,
    api_key: &str,
    model: &str,
    effort: &str,
    req: &LlmRequest,
) -> Result<LlmResponse, ProviderError> {
    let headers = [("x-api-key", api_key), ("anthropic-version", API_VERSION)];
    let body = build_body(model, effort, req);
    parse_body(&super::post_json(http, API_URL, None, &headers, &body).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> LlmRequest {
        LlmRequest {
            system: "sys".into(),
            user: "hello".into(),
            schema_name: "core_assist",
            schema: json!({"type": "object"}),
            fake_context: json!({}),
            attempt: 1,
            max_tokens: None,
            temperature: None,
            images: Vec::new(),
        }
    }

    #[test]
    fn body_has_structured_output_and_no_forbidden_fields() {
        let b = build_body("claude-opus-5-5", "medium", &req());
        assert_eq!(b["model"], "claude-opus-5-5");
        assert_eq!(b["max_tokens"], 16000);
        assert_eq!(b["system"], "sys");
        assert_eq!(b["messages"], json!([{"role": "user", "content": "hello"}]));
        assert_eq!(b["output_config"]["effort"], "medium");
        assert_eq!(b["output_config"]["format"]["type"], "json_schema");
        assert_eq!(
            b["output_config"]["format"]["schema"],
            json!({"type": "object"})
        );
        for forbidden in ["thinking", "temperature", "top_p", "top_k", "fallbacks"] {
            assert!(b.get(forbidden).is_none(), "{forbidden} must not be sent");
        }
        // single user message, no assistant prefill
        assert_eq!(b["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn pictures_are_image_blocks_before_the_text() {
        let mut r = req();
        r.images = vec![crate::ai::LlmImage {
            media_type: "image/jpeg",
            data: bytes::Bytes::from_static(b"\xFF\xD8\xFF"),
        }];
        let b = build_body("claude-opus-5-5", "medium", &r);
        let content = &b["messages"][0]["content"];
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["media_type"], "image/jpeg");
        assert_eq!(content[0]["source"]["data"], "/9j/");
        assert_eq!(content[1], json!({"type": "text", "text": "hello"}));
    }

    #[test]
    fn parses_text_blocks_and_ignores_thinking() {
        let body = json!({
            "id": "msg_1",
            "type": "message",
            "role": "assistant",
            "model": "claude-opus-5-5",
            "stop_reason": "end_turn",
            "stop_details": null,
            "usage": {
                "input_tokens": 50,
                "cache_read_input_tokens": 120,
                "cache_creation_input_tokens": 30,
                "output_tokens": 60
            },
            "content": [
                {"type": "thinking", "thinking": "", "signature": "sig"},
                {"type": "text", "text": "{\"level\": 1, "},
                {"type": "text", "text": "\"text\": \"這一題想了解的是…\"}"}
            ]
        })
        .to_string();
        let r = parse_response(200, &body).unwrap();
        let usage = r.usage.unwrap();
        assert_eq!(usage.prompt_tokens, 200);
        assert_eq!(usage.cached_tokens, 120);
        assert_eq!(usage.completion_tokens, 60);
        assert_eq!(r.model_version, "claude-opus-5-5");
        assert_eq!(r.json, json!({"level": 1, "text": "這一題想了解的是…"}));
    }

    #[test]
    fn refusal_is_reported_before_content() {
        let body = json!({
            "model": "claude-opus-5-5",
            "stop_reason": "refusal",
            "stop_details": {"type": "refusal", "category": "cyber", "explanation": null},
            "content": [{"type": "text", "text": "not json"}]
        })
        .to_string();
        assert_eq!(
            parse_response(200, &body),
            Err(ProviderError::Refusal("category=cyber".into()))
        );
    }

    #[test]
    fn max_tokens_is_an_error() {
        let body = json!({
            "model": "claude-opus-5-5",
            "stop_reason": "max_tokens",
            "content": [{"type": "text", "text": "{\"level\": 1, \"te"}]
        })
        .to_string();
        assert_eq!(
            parse_response(200, &body),
            Err(ProviderError::MaxTokens {
                partial: "{\"level\": 1, \"te".into()
            })
        );
    }

    #[test]
    fn http_errors_and_timeouts_are_classified_like_every_other_provider() {
        assert_eq!(parse_response(504, ""), Err(ProviderError::Timeout));
        assert_eq!(parse_response(408, ""), Err(ProviderError::Timeout));
        // A rate limit: the guard waits and repeats it (it used to be a plain HTTP error).
        let limited = json!({"type": "error", "error": {"type": "rate_limit_error",
            "message": "Number of request tokens has exceeded your per-minute rate limit"}});
        assert!(matches!(
            parse_response(429, &limited.to_string()),
            Err(ProviderError::RateLimited { .. })
        ));
        let quota = json!({"type": "error", "error": {"type": "insufficient_quota",
            "message": "quota used up"}});
        assert!(matches!(
            parse_response(429, &quota.to_string()),
            Err(ProviderError::QuotaExceeded { .. })
        ));
        // Overloaded (529 is Anthropic's own) and server errors: repeated once.
        for status in [500, 503, 529] {
            assert!(
                matches!(
                    parse_response(status, "overloaded"),
                    Err(ProviderError::Overloaded { status: s, .. }) if s == status
                ),
                "{status}"
            );
        }
        assert!(matches!(
            parse_response(400, "bad"),
            Err(ProviderError::Http { status: 400, .. })
        ));
    }

    #[test]
    fn invalid_json_output() {
        let body = json!({
            "model": "claude-opus-5-5",
            "stop_reason": "end_turn",
            "content": [{"type": "text", "text": "sorry, here is prose"}]
        })
        .to_string();
        assert!(matches!(
            parse_response(200, &body),
            Err(ProviderError::InvalidOutput(_))
        ));
        let empty = json!({"model": "m", "stop_reason": "end_turn", "content": []}).to_string();
        assert!(matches!(
            parse_response(200, &empty),
            Err(ProviderError::InvalidOutput(_))
        ));
        assert!(matches!(
            parse_response(200, "<html>"),
            Err(ProviderError::InvalidOutput(_))
        ));
    }
}
