//! Tool calling for the prep chat (docs/PREP_CHAT.md) on an OpenAI-compatible server (NCHC,
//! behind LiteLLM): the same messages, tools and answer schema as the Responses API
//! ([`super::chat`]), sent to `POST {base}/chat/completions`.
//!
//! The answer is asked for apart from the tools. Measured on NCHC (2026-12-17), a strict
//! `response_format` sent in the same request as the tools makes the models skip the tools and
//! answer with JSON that claims the edit was made (0 of 18 turns); the tool phase without it,
//! and one last call without tools that asks for the answer in the schema, succeed (21 of 24).
//! A request with tools therefore carries no `response_format`, and the answer call carries no
//! tools ([`super::ActiveAi::answers_apart`]).
//!
//! A reasoning model's thinking counts in `max_tokens`, so a limit sized for the answer alone
//! ends with nothing: `thinking` adds [`super::openai::REASONING_ROOM`] on top of it, and a
//! thinking level is sent as `reasoning_effort` (#626).

use serde_json::{json, Value};

use super::chat::{ChatMessage, ChatRequest, ChatResponse, ToolCall};
use super::openai::Thinking;
use super::{ProviderError, Usage};
use crate::text::clip_chars;

/// `input_snapshot.request.api` of a tool call: which API it went to.
pub const API: &str = "chat_completions";

/// One message as a chat completions message. An assistant message is rebuilt from its text and
/// its tool calls: `replay` holds the Responses API output items, which this API has no place
/// for (and no use for: the history is the whole state).
fn message(m: &ChatMessage) -> Value {
    match m {
        ChatMessage::System(t) => json!({ "role": "system", "content": t }),
        ChatMessage::User { text, images } => {
            if images.is_empty() {
                json!({ "role": "user", "content": text })
            } else {
                let mut parts = vec![json!({ "type": "text", "text": text })];
                parts.extend(
                    images.iter().map(
                        |i| json!({ "type": "image_url", "image_url": { "url": i.data_url() } }),
                    ),
                );
                json!({ "role": "user", "content": Value::Array(parts) })
            }
        }
        ChatMessage::Assistant {
            content,
            tool_calls,
            ..
        } => {
            let mut v = json!({ "role": "assistant", "content": content });
            if !tool_calls.is_empty() {
                v["tool_calls"] = json!(tool_calls
                    .iter()
                    .map(|c| json!({
                        "id": c.id,
                        "type": "function",
                        "function": { "name": c.name, "arguments": c.arguments }
                    }))
                    .collect::<Vec<_>>());
            }
            v
        }
        ChatMessage::Tool { call_id, content } => {
            json!({ "role": "tool", "tool_call_id": call_id, "content": content })
        }
    }
}

/// The request body for an OpenAI-compatible server: `messages`, a token limit that leaves room
/// for the reasoning of a reasoning model, the thinking level (`reasoning_effort`, #626) when one
/// is set, and either the tools (the tool phase: no `response_format`, which measured on NCHC
/// makes the models skip the tools) or the strict `json_schema` of the answer (the answer call:
/// no tools). Nothing else is sent: no temperature, no `prompt_cache_key`, no `store`, no
/// `include`, no `reasoning`, no `input`/`text` (those are the Responses API's).
pub fn build_body(model: &str, thinking: Thinking, req: &ChatRequest) -> Value {
    let mut body = json!({
        "model": model,
        "messages": req.messages.iter().map(message).collect::<Vec<_>>(),
        "max_tokens": req.max_tokens.saturating_add(thinking.room_tokens()),
    });
    if let Some(effort) = thinking.effort {
        body["reasoning_effort"] = json!(effort);
    }
    if req.tools.is_empty() {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": {
                "name": req.answer_schema_name,
                "schema": req.answer_schema,
                "strict": true
            }
        });
    } else {
        body["tools"] = json!(req
            .tools
            .iter()
            .map(|t| json!({
                "type": "function",
                "function": {
                    "name": t.name, "description": t.description,
                    "parameters": t.parameters, "strict": true
                }
            }))
            .collect::<Vec<_>>());
        body["tool_choice"] = json!(req.tool_choice.as_str());
        body["parallel_tool_calls"] = json!(false);
    }
    body
}

pub fn endpoint(base_url: &str) -> String {
    format!("{}/chat/completions", base_url.trim_end_matches('/'))
}

pub fn parse_response(status: u16, body: &str) -> Result<ChatResponse, ProviderError> {
    if !(200..300).contains(&status) {
        return Err(super::http_error(status, body, None));
    }
    parse_body(body)
}

/// Reads the body of a successful `POST {base}/chat/completions`. An answer without content and
/// without tool calls is not an error here: the prep chat decides what to do with it (it may be
/// the model that stopped using tools and answered in words).
fn parse_body(body: &str) -> Result<ChatResponse, ProviderError> {
    let v: Value = serde_json::from_str(body)
        .map_err(|e| ProviderError::InvalidOutput(format!("response is not JSON: {e}")))?;
    let model_version = v["model"].as_str().unwrap_or_default().to_string();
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
    let mut tool_calls = Vec::new();
    if let Some(calls) = message["tool_calls"].as_array() {
        for (k, call) in calls.iter().enumerate() {
            // Some servers leave the id out; the tool result still has to name the call.
            let id = call["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("call_{}", k + 1));
            let arguments = &call["function"]["arguments"];
            let arguments = match arguments.as_str() {
                Some(text) => text.to_string(),
                // Some servers send the arguments as an object instead of a JSON text.
                None => arguments.to_string(),
            };
            tool_calls.push(ToolCall {
                id,
                name: call["function"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                arguments,
            });
        }
    }
    let content = message["content"]
        .as_str()
        .map(|c| c.replace('\0', ""))
        .filter(|c| !c.trim().is_empty());
    let usage = v["usage"].is_object().then(|| Usage {
        prompt_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        completion_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        cached_tokens: v["usage"]["prompt_tokens_details"]["cached_tokens"]
            .as_u64()
            .unwrap_or(0),
        reasoning_tokens: v["usage"]["completion_tokens_details"]["reasoning_tokens"]
            .as_u64()
            .unwrap_or(0),
        transport_retries: 0,
    });
    // This API keeps nothing between calls: the history is the state, there is nothing to replay.
    Ok(ChatResponse {
        content,
        tool_calls,
        replay: Vec::new(),
        model_version,
        usage,
    })
}

/// What the research log keeps about a request (`ai_interactions.input_snapshot.request`): which
/// API it went to, whether the room for the reasoning was added, and which phase of the turn it
/// was (tools, or the answer asked for apart from them). No text.
pub fn request_record(thinking: Thinking, req: &ChatRequest) -> Value {
    let tools_sent = !req.tools.is_empty();
    let tool_choice = tools_sent.then(|| req.tool_choice.as_str());
    let parallel = tools_sent.then_some(false);
    json!({
        "api": API,
        "thinking": thinking.room,
        "effort": thinking.effort,
        "max_tokens": req.max_tokens,
        "sent_max_tokens": req.max_tokens.saturating_add(thinking.room_tokens()),
        "tools_sent": tools_sent,
        "tool_choice": tool_choice,
        "parallel_tool_calls": parallel,
        "answer_format": !tools_sent,
    })
}

/// One request to `{base_url}/chat/completions` (the NCHC address, behind LiteLLM). Errors are
/// classified like every other call ([`super::http_error`]: 429 rate limit or quota, 5xx,
/// 408/504 timeouts), so the guard retries and cools down the same way.
pub async fn call(
    http: &reqwest::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: &str,
    thinking: Thinking,
    req: &ChatRequest,
) -> Result<ChatResponse, ProviderError> {
    let body = build_body(model, thinking, req);
    parse_body(&super::post_json(http, &endpoint(base_url), api_key, &[], &body).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::chat::{ToolChoice, ToolSpec};
    use crate::ai::openai::REASONING_ROOM;
    use crate::ai::LlmImage;

    fn request() -> ChatRequest {
        ChatRequest {
            messages: vec![
                ChatMessage::System("s".into()),
                ChatMessage::User {
                    text: "u".into(),
                    images: vec![],
                },
            ],
            tools: vec![ToolSpec {
                name: "read_block",
                description: "d",
                parameters: json!({"type": "object"}),
            }],
            tool_choice: ToolChoice::Auto,
            answer_schema_name: "prep_chat",
            answer_schema: json!({"type": "object"}),
            max_tokens: 6000,
            cache_key: Some("prep-chat-7".into()),
            fake_context: Value::Null,
        }
    }

    /// The last call of a turn: the model stopped using tools, so the answer is asked for in the
    /// schema and no tools are sent.
    fn answer_request() -> ChatRequest {
        let mut r = request();
        r.tools.clear();
        r
    }

    #[test]
    fn the_tool_phase_sends_tools_and_no_response_format() {
        let b = build_body("nchc-model", Thinking::default(), &request());
        assert_eq!(b["model"], "nchc-model");
        assert_eq!(b["max_tokens"], 6000);
        assert_eq!(b["tool_choice"], "auto");
        assert_eq!(b["parallel_tool_calls"], false);
        assert!(b.get("response_format").is_none());
        assert_eq!(
            b["tools"][0],
            json!({"type": "function", "function": {"name": "read_block", "description": "d",
                   "parameters": {"type": "object"}, "strict": true}})
        );
        // Nothing of the Responses API's body and nothing this server is not asked for.
        for key in [
            "temperature",
            "prompt_cache_key",
            "store",
            "include",
            "reasoning",
            "reasoning_effort",
            "input",
            "text",
        ] {
            assert!(b.get(key).is_none(), "{key} was sent");
        }
        // A reasoning model's thinking counts in the limit, so the room is added on top.
        let thinking = build_body(
            "nchc-model",
            Thinking {
                room: true,
                effort: None,
            },
            &request(),
        );
        assert_eq!(thinking["max_tokens"], 6000 + REASONING_ROOM);
        assert_eq!(thinking["max_tokens"], 22000);
        assert_eq!(thinking["tool_choice"], "auto");
    }

    #[test]
    fn the_answer_call_sends_the_schema_and_no_tools() {
        let b = build_body("nchc-model", Thinking::default(), &answer_request());
        assert_eq!(b["response_format"]["type"], "json_schema");
        assert_eq!(b["response_format"]["json_schema"]["name"], "prep_chat");
        assert_eq!(
            b["response_format"]["json_schema"]["schema"],
            json!({"type": "object"})
        );
        assert_eq!(b["response_format"]["json_schema"]["strict"], true);
        assert!(b.get("tools").is_none());
        assert!(b.get("tool_choice").is_none());
        assert!(b.get("parallel_tool_calls").is_none());
        assert_eq!(b["max_tokens"], 6000);
    }

    #[test]
    fn messages_are_chat_completions_messages() {
        let mut r = request();
        r.messages = vec![
            ChatMessage::System("s".into()),
            ChatMessage::User {
                text: "u".into(),
                images: vec![],
            },
            ChatMessage::User {
                text: "look".into(),
                images: vec![LlmImage {
                    media_type: "image/jpeg",
                    data: bytes::Bytes::from(vec![1u8, 2, 3]),
                }],
            },
            ChatMessage::Assistant {
                content: Some("hi".into()),
                tool_calls: vec![ToolCall {
                    id: "c1".into(),
                    name: "read_block".into(),
                    arguments: "{\"block_id\":\"b1\"}".into(),
                }],
                // The Responses API items have no place here: the message is rebuilt.
                replay: vec![json!({"type": "reasoning", "id": "rs_1"})],
            },
            ChatMessage::Assistant {
                content: None,
                tool_calls: vec![],
                replay: vec![],
            },
            ChatMessage::Tool {
                call_id: "c1".into(),
                content: "ok".into(),
            },
        ];
        let b = build_body("m", Thinking::default(), &r);
        let m = b["messages"].as_array().unwrap();
        assert_eq!(m[0], json!({"role": "system", "content": "s"}));
        assert_eq!(m[1], json!({"role": "user", "content": "u"}));
        assert_eq!(m[2]["content"][0], json!({"type": "text", "text": "look"}));
        assert_eq!(m[2]["content"][1]["type"], "image_url");
        assert_eq!(
            m[2]["content"][1]["image_url"]["url"],
            "data:image/jpeg;base64,AQID"
        );
        assert_eq!(
            m[3],
            json!({"role": "assistant", "content": "hi", "tool_calls": [
                {"id": "c1", "type": "function",
                 "function": {"name": "read_block", "arguments": "{\"block_id\":\"b1\"}"}}]})
        );
        assert_eq!(m[4], json!({"role": "assistant", "content": null}));
        assert_eq!(
            m[5],
            json!({"role": "tool", "tool_call_id": "c1", "content": "ok"})
        );
    }

    #[test]
    fn tool_calls_are_parsed_and_a_missing_id_gets_a_position() {
        let body = json!({"model": "nchc-model", "choices": [{"finish_reason": "tool_calls",
            "message": {"role": "assistant", "content": null, "tool_calls": [
                {"id": "c1", "type": "function",
                 "function": {"name": "read_block", "arguments": "{\"block_id\":\"b1\"}"}},
                {"type": "function",
                 "function": {"name": "edit_block", "arguments": {"block_id": "b2"}}}]}}]})
        .to_string();
        let r = parse_response(200, &body).unwrap();
        assert_eq!(r.model_version, "nchc-model");
        assert!(r.replay.is_empty());
        assert_eq!(
            r.tool_calls,
            vec![
                ToolCall {
                    id: "c1".into(),
                    name: "read_block".into(),
                    arguments: "{\"block_id\":\"b1\"}".into()
                },
                // The object arguments become their JSON text; the id is the position in this
                // response, so the tool result can still name the call.
                ToolCall {
                    id: "call_2".into(),
                    name: "edit_block".into(),
                    arguments: "{\"block_id\":\"b2\"}".into()
                },
            ]
        );
    }

    #[test]
    fn content_is_the_text_without_nuls_and_may_be_missing() {
        let body = json!({"model": "m", "choices": [{"finish_reason": "stop",
            "message": {"content": "{\"a\u{0}b\"}"}}]})
        .to_string();
        let r = parse_response(200, &body).unwrap();
        assert_eq!(r.content.as_deref(), Some("{\"ab\"}"));
        assert!(r.tool_calls.is_empty() && r.replay.is_empty() && r.usage.is_none());
        let blank = json!({"model": "m", "choices": [{"finish_reason": "stop",
            "message": {"content": "   "}}]})
        .to_string();
        assert_eq!(parse_response(200, &blank).unwrap().content, None);
        // No content and no calls is not an error here: the prep chat decides what to do.
        let empty = json!({"model": "m", "choices": [{"finish_reason": "stop",
            "message": {"content": null}}]})
        .to_string();
        let r = parse_response(200, &empty).unwrap();
        assert_eq!((r.content, r.tool_calls.len()), (None, 0));
    }

    #[test]
    fn length_refusals_and_content_filters_map_as_on_openai() {
        let cut = json!({"model": "m", "choices": [{"finish_reason": "length",
            "message": {"content": "{\"a"}}]})
        .to_string();
        assert_eq!(
            parse_response(200, &cut),
            Err(ProviderError::MaxTokens {
                partial: "{\"a".into()
            })
        );
        // A reasoning model that spent the whole limit on thinking leaves nothing to hand back.
        let nothing = json!({"model": "m", "choices": [{"finish_reason": "length",
            "message": {"content": null}}]})
        .to_string();
        assert_eq!(
            parse_response(200, &nothing),
            Err(ProviderError::MaxTokens {
                partial: String::new()
            })
        );
        let filtered = json!({"model": "m", "choices": [{"finish_reason": "content_filter",
            "message": {"content": null}}]})
        .to_string();
        assert!(matches!(
            parse_response(200, &filtered),
            Err(ProviderError::Refusal(_))
        ));
        let refused = json!({"model": "m", "choices": [{"finish_reason": "stop",
            "message": {"content": "hi", "refusal": "no"}}]})
        .to_string();
        assert!(matches!(
            parse_response(200, &refused),
            Err(ProviderError::Refusal(_))
        ));
    }

    #[test]
    fn errors_are_classified_like_every_other_call() {
        match parse_response(400, "{\"error\":{\"message\":\"tools are not supported\"}}") {
            Err(ProviderError::Http { status: 400, body }) => {
                assert!(body.contains("tools are not supported"))
            }
            other => panic!("{other:?}"),
        }
        let quota = json!({"error": {"message": "You exceeded your current quota",
            "type": "insufficient_quota", "param": null, "code": "insufficient_quota"}})
        .to_string();
        assert!(matches!(
            parse_response(429, &quota),
            Err(ProviderError::QuotaExceeded { .. })
        ));
        let rate =
            json!({"error": {"message": "Rate limit reached", "code": "rate_limit_exceeded"}})
                .to_string();
        assert!(matches!(
            parse_response(429, &rate),
            Err(ProviderError::RateLimited { .. })
        ));
        assert!(matches!(
            parse_response(503, "busy"),
            Err(ProviderError::Overloaded { status: 503, .. })
        ));
        assert!(matches!(
            parse_response(200, "nope"),
            Err(ProviderError::InvalidOutput(_))
        ));
        assert_eq!(endpoint("http://h/v1/"), "http://h/v1/chat/completions");
    }

    #[test]
    fn usage_is_read_as_on_openai() {
        let body = json!({"model": "m", "choices": [{"finish_reason": "stop",
            "message": {"content": "{}"}}],
            "usage": {"prompt_tokens": 2000, "completion_tokens": 130,
                      "prompt_tokens_details": {"cached_tokens": 1536},
                      "completion_tokens_details": {"reasoning_tokens": 100}}})
        .to_string();
        let r = parse_response(200, &body).unwrap();
        let u = r.usage.unwrap();
        assert_eq!(
            (
                u.prompt_tokens,
                u.completion_tokens,
                u.cached_tokens,
                u.reasoning_tokens
            ),
            (2000, 130, 1536, 100)
        );
        assert_eq!(u.transport_retries, 0);
        assert_eq!(
            u.to_json(),
            json!({"prompt_tokens": 2000, "completion_tokens": 130,
                   "cached_tokens": 1536, "reasoning_tokens": 100})
        );
        // No usage object: nothing is recorded.
        let bare =
            json!({"model": "m", "choices": [{"finish_reason": "stop", "message": {"content": "{}"}}]})
                .to_string();
        assert!(parse_response(200, &bare).unwrap().usage.is_none());
    }

    #[test]
    fn the_research_record_names_the_phase_and_the_limits_sent() {
        let room = Thinking {
            room: true,
            effort: None,
        };
        let rec = request_record(Thinking::default(), &request());
        assert_eq!(
            rec,
            json!({"api": "chat_completions", "thinking": false, "effort": null, "max_tokens": 6000,
                   "sent_max_tokens": 6000, "tools_sent": true, "tool_choice": "auto",
                   "parallel_tool_calls": false, "answer_format": false})
        );
        let thinking = request_record(room, &request());
        assert_eq!(thinking["thinking"], true);
        assert_eq!(thinking["sent_max_tokens"], 6000 + REASONING_ROOM);
        let answer = request_record(Thinking::default(), &answer_request());
        assert_eq!(
            answer,
            json!({"api": "chat_completions", "thinking": false, "effort": null, "max_tokens": 6000,
                   "sent_max_tokens": 6000, "tools_sent": false, "tool_choice": null,
                   "parallel_tool_calls": null, "answer_format": true})
        );
        // It says what the body says.
        assert_eq!(
            rec["sent_max_tokens"],
            build_body("m", Thinking::default(), &request())["max_tokens"]
        );
        assert_eq!(
            thinking["sent_max_tokens"],
            build_body("m", room, &request())["max_tokens"]
        );
        let mut last = request();
        last.tool_choice = ToolChoice::None;
        assert_eq!(
            request_record(Thinking::default(), &last)["tool_choice"],
            "none"
        );
    }

    #[test]
    fn an_nchc_effort_reaches_the_tool_call() {
        let thinking = Thinking {
            room: false,
            effort: Some("high"),
        };
        let b = build_body("m", thinking, &request());
        assert_eq!(b["reasoning_effort"], "high");
        assert_eq!(b["max_tokens"], 6000 + REASONING_ROOM);
        assert_eq!(request_record(thinking, &request())["effort"], "high");
        assert!(request_record(Thinking::default(), &request())["effort"].is_null());
    }
}
