//! Tool calling on an OpenAI-compatible chat completions server (the NCHC gateway, #613): the
//! tool phase goes out without a `response_format`, the answer is asked for in one last call
//! without tools, a reasoning model gets room to think, and an answer that claims a change the
//! turn did not make is not shown to the teacher. No network.

use crate::common;

use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::{Json, Router};
use manna_api::ai::{AiSettings, AiSource};
use manna_api::config::{AiProviderKind, Config};
use serde_json::{json, Value};

use common::fixtures::UMBRELLA as P;

const ANSWER: &str =
    "{\"paragraphs\":[\"第一題問的是林太太為什麼把傘架放在外面。\"],\"follow_ups\":[]}";
const CLAIMS: &str = "我已將第 2 題改成比較簡單的句子。";
const CLAIMS_ANSWER: &str =
    "{\"paragraphs\":[\"我已將第 2 題改成比較簡單的句子。\"],\"follow_ups\":[]}";

/// A stand-in for the NCHC gateway. What it answers depends on the model name:
/// - `nchc-tools` / `Kimi-K3`: a `read_block` call first, the model's words once the call's
///   output came back, the answer on the call without tools;
/// - `nchc-json`: the answer written in the tool phase itself;
/// - `nchc-claims`: an answer that says the worksheet was changed;
/// - `nchc-loop`: a tool call forever (the tool limit is what ends the turn);
/// - `nchc-cutoff`: words in the tool phase, an answer call cut off at its token limit;
/// - `nchc-badargs`: a tool call whose arguments are not JSON, then words;
/// - `nchc-no-tools`: 400 on a body with tools, the plain answer otherwise;
/// - anything else: `{"ok":true}`.
#[derive(Clone, Default)]
struct Stub {
    /// `(body, authorization)` of every request, in order.
    seen: Arc<Mutex<Vec<(Value, String)>>>,
    /// The block the scripted calls read.
    block_id: Arc<Mutex<String>>,
    /// How many requests this stub has answered (the ids of `nchc-loop`'s calls).
    calls: Arc<std::sync::atomic::AtomicUsize>,
    /// Set when a body ever carried tools AND a `response_format` (#613 says that never happens).
    mixed: Arc<std::sync::atomic::AtomicBool>,
}

impl Stub {
    fn bodies(&self) -> Vec<Value> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .map(|(b, _)| b.clone())
            .collect()
    }

    fn mixed(&self) -> bool {
        self.mixed.load(std::sync::atomic::Ordering::SeqCst)
    }
}

fn tool_call(id: &str, block: &str) -> Value {
    json!({"id": id, "type": "function",
           "function": {"name": "read_block", "arguments": json!({"block_id": block}).to_string()}})
}

fn ok(model: &str, content: &Value, tool_calls: Vec<Value>, finish: &str) -> Value {
    let message = if tool_calls.is_empty() {
        json!({"role": "assistant", "content": content})
    } else {
        json!({"role": "assistant", "content": null, "tool_calls": tool_calls})
    };
    json!({"model": format!("{model}-nchc"),
           "choices": [{"message": message, "finish_reason": finish}],
           "usage": {"prompt_tokens": 1000, "completion_tokens": 50}})
}

async fn chat_completions(
    State(stub): State<Stub>,
    headers: HeaderMap,
    Json(v): Json<Value>,
) -> axum::response::Response {
    let auth = headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default()
        .to_string();
    stub.seen.lock().unwrap().push((v.clone(), auth));
    let model = v["model"].as_str().unwrap_or_default().to_string();
    let has_tools = v["tools"].is_array();
    let has_format = v["response_format"].is_object();
    assert!(
        !has_tools || !has_format,
        "tools and a strict response_format never go in one body"
    );
    if has_tools && has_format {
        stub.mixed.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let n = stub.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let messages = v["messages"].as_array().cloned().unwrap_or_default();
    let answered = messages.iter().any(|m| m["role"] == "tool");
    let block = stub.block_id.lock().unwrap().clone();

    if model == "nchc-no-tools" && has_tools {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": {"message": "tools are not supported",
                                  "type": "invalid_request_error"}})),
        )
            .into_response();
    }
    let body = if has_format && model == "nchc-cutoff" {
        ok(&model, &json!("{\"paragraphs\":[\"第一"), vec![], "length")
    } else if model == "nchc-cutoff" {
        ok(
            &model,
            &json!("第一題問的是林太太為什麼把傘架放在外面。"),
            vec![],
            "stop",
        )
    } else if has_format {
        match model.as_str() {
            "nchc-claims" => ok(&model, &json!(CLAIMS_ANSWER), vec![], "stop"),
            _ => ok(&model, &json!(ANSWER), vec![], "stop"),
        }
    } else if model == "nchc-json" {
        ok(&model, &json!(ANSWER), vec![], "stop")
    } else if model == "nchc-claims" {
        ok(&model, &json!(CLAIMS), vec![], "stop")
    } else if model == "nchc-loop" {
        ok(
            &model,
            &Value::Null,
            vec![tool_call(&format!("call_{n}"), &block)],
            "tool_calls",
        )
    } else if model == "nchc-badargs" && !answered {
        let call = json!({"id": "call_1", "type": "function",
                          "function": {"name": "read_block", "arguments": "{not json"}});
        ok(&model, &Value::Null, vec![call], "tool_calls")
    } else if model == "nchc-badargs" {
        ok(&model, &json!("那一區沒有讀到。"), vec![], "stop")
    } else if (model == "nchc-tools" || model == "Kimi-K3") && !answered {
        ok(
            &model,
            &Value::Null,
            vec![tool_call("call_1", &block)],
            "tool_calls",
        )
    } else if model == "nchc-tools" || model == "Kimi-K3" {
        ok(&model, &json!("我看過第一題了。"), vec![], "stop")
    } else {
        ok(&model, &json!({"ok": true}), vec![], "stop")
    };
    Json(body).into_response()
}

async fn start_stub() -> (Stub, String) {
    let stub = Stub::default();
    let router = Router::new()
        .route("/v1/chat/completions", post(chat_completions))
        .with_state(stub.clone());
    let (url, _server) = common::stub::serve(router).await;
    (stub, format!("{url}/v1"))
}

/// The fake provider stays the default (it makes the worksheet); the NCHC gateway is configured
/// with the stand-in's address and switched on per test.
fn nchc(url: &str) -> impl FnOnce(&mut Config) + '_ {
    move |c: &mut Config| {
        c.openai_compat_base_url = Some(url.to_string());
        c.openai_compat_api_key = Some("stub-nchc".into());
        c.ai_rate_limit_retries = 1;
    }
}

fn use_model(app: &common::TestApp, model: &str, thinking: bool) {
    app.state.ai.set_active(
        AiSettings {
            kind: AiProviderKind::OpenAiCompatible,
            model: model.into(),
            // The model's own thinking level: nothing is sent (#626).
            effort: "default".into(),
            timeout_secs: 60,
            thinking,
            compared: false,
        },
        AiSource::Admin,
    );
}

/// A session whose first turn made a worksheet (with the fake provider): (session, first block).
pub(super) async fn session(app: &common::TestApp, t: &str) -> (i64, String) {
    let text = P.join("\n\n");
    let (s, v) = app
        .post(
            "/api/prep-sessions",
            Some(t),
            json!({ "kind": "worksheet",
                    "material": { "title": "The Umbrella Stand", "text": text } }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let id = v["id"].as_i64().unwrap();
    let done = app.wait_session(t, id).await;
    assert_eq!(done["turns"][0]["status"], "done", "{done}");
    let ws = done["turns"][0]["worksheet"]["id"].as_i64().unwrap();
    let (_, w) = app.get(&format!("/api/worksheets/{ws}"), Some(t)).await;
    let block = w["content"]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| !b["items"].as_array().unwrap().is_empty())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    (id, block)
}

pub(super) async fn chat(app: &common::TestApp, t: &str, id: i64, request: &str) -> Value {
    let (s, v) = app
        .post(
            &format!("/api/prep-sessions/{id}/turns"),
            Some(t),
            json!({ "kind": "chat", "request": request }),
        )
        .await;
    assert_eq!(s, StatusCode::ACCEPTED, "{v}");
    let done = app.wait_session(t, id).await;
    done["turns"].as_array().unwrap().last().unwrap().clone()
}

/// `(provider, model, status, model_version, error_detail, input_snapshot, usage)` of the rows
/// of `module`, oldest first.
pub(super) type Row = (
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Value,
    Option<Value>,
);

pub(super) async fn rows(app: &common::TestApp, module: &str) -> Vec<Row> {
    sqlx::query_as(
        "SELECT provider, model, status, model_version, error_detail, input_snapshot, usage
           FROM ai_interactions WHERE module = $1 ORDER BY id",
    )
    .bind(module)
    .fetch_all(&app.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_tool_loop_runs_on_chat_completions_with_the_answer_asked_apart() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let t = app.teacher("T-CC-1", "general").await;
    let (id, block) = session(&app, &t).await;
    *stub.block_id.lock().unwrap() = block.clone();
    use_model(&app, "nchc-tools", false);

    let turn = chat(&app, &t, id, "第一題在問什麼？").await;
    assert_eq!(turn["status"], "done", "{turn}");
    let r = &turn["result"];
    assert!(r["answer"].as_str().unwrap().contains("林太太"), "{r}");
    assert_eq!(r["tool_calls"], 1);
    assert_eq!(r["version_no"], Value::Null, "reading changes nothing");
    assert!(!stub.mixed(), "tools and response_format never go together");

    let bodies = stub.bodies();
    assert_eq!(bodies.len(), 3);
    for (k, b) in bodies.iter().enumerate() {
        assert_eq!(b["model"], "nchc-tools");
        assert_eq!(b["max_tokens"], 6000);
        assert_eq!(b["messages"][0]["role"], "system");
        for key in [
            "input",
            "store",
            "include",
            "reasoning",
            "reasoning_effort",
            "text",
            "prompt_cache_key",
            "temperature",
        ] {
            assert!(b.get(key).is_none(), "call {k} sends {key}");
        }
    }
    // Calls 1 and 2 are the tool phase: the tools in the chat completions shape, no answer schema.
    for (k, b) in bodies[..2].iter().enumerate() {
        assert!(b.get("response_format").is_none(), "call {k}");
        let tools = b["tools"].as_array().unwrap();
        assert!(
            tools.iter().any(|t| t["function"]["name"] == "read_block"),
            "call {k}"
        );
        assert!(
            tools
                .iter()
                .all(|t| t["type"] == "function" && t["function"]["strict"] == true),
            "call {k}"
        );
        assert_eq!(b["tool_choice"], "auto");
        assert_eq!(b["parallel_tool_calls"], false);
    }
    // Call 3 is the answer: the schema, and no tools at all.
    let last = &bodies[2];
    assert!(last.get("tools").is_none());
    assert_eq!(last["response_format"]["type"], "json_schema");
    assert_eq!(last["response_format"]["json_schema"]["name"], "prep_chat");
    assert_eq!(last["response_format"]["json_schema"]["strict"], true);

    // Body 2 ends with the call and its output; body 3 is body 2 plus the words and the request.
    let second = bodies[1]["messages"].as_array().unwrap();
    let n = second.len();
    assert_eq!(second[n - 2]["role"], "assistant");
    assert_eq!(second[n - 2]["tool_calls"][0]["id"], "call_1");
    assert_eq!(second[n - 2]["tool_calls"][0]["type"], "function");
    assert_eq!(
        second[n - 2]["tool_calls"][0]["function"]["name"],
        "read_block"
    );
    assert_eq!(second[n - 1]["role"], "tool");
    assert_eq!(second[n - 1]["tool_call_id"], "call_1");
    assert!(!second[n - 1]["content"].as_str().unwrap().is_empty());
    let third = bodies[2]["messages"].as_array().unwrap();
    assert_eq!(third.len(), n + 2);
    assert_eq!(third[..n], second[..], "the conversation is kept");
    assert_eq!(third[n]["role"], "assistant");
    assert_eq!(third[n]["content"], "我看過第一題了。");
    assert_eq!(third[n + 1]["role"], "user");
    assert!(
        third[n + 1]["content"]
            .as_str()
            .unwrap()
            .contains("指定的 JSON"),
        "{}",
        third[n + 1]
    );

    let seen = stub.seen.lock().unwrap().clone();
    assert!(seen.iter().all(|(_, auth)| auth == "Bearer stub-nchc"));

    // One row per call, each recording the API it went to and how.
    let calls = rows(&app, "prep_chat").await;
    assert_eq!(calls.len(), 3);
    for (k, (provider, model, status, version, detail, snapshot, _)) in calls.iter().enumerate() {
        assert_eq!(
            (provider.as_str(), model.as_str(), status.as_str()),
            ("openai_compatible", "nchc-tools", "shown")
        );
        assert_eq!(version.as_deref(), Some("nchc-tools-nchc"));
        assert!(detail.is_none());
        let req = &snapshot["request"];
        assert_eq!(req["api"], "chat_completions");
        assert_eq!(req["model_call"], k + 1);
        assert_eq!(req["tools_sent"], json!(k < 2));
        assert_eq!(req["answer_format"], json!(k == 2));
        assert_eq!(req["thinking"], false);
    }
}

#[tokio::test]
async fn an_answer_written_in_the_tool_phase_needs_no_extra_call() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let t = app.teacher("T-CC-2", "general").await;
    let (id, _) = session(&app, &t).await;
    use_model(&app, "nchc-json", false);

    let turn = chat(&app, &t, id, "第一題在問什麼？").await;
    assert_eq!(turn["status"], "done", "{turn}");
    assert!(turn["result"]["answer"]
        .as_str()
        .unwrap()
        .contains("林太太"));
    assert_eq!(stub.bodies().len(), 1, "no call was wasted");
    assert!(!stub.mixed());
}

#[tokio::test]
async fn an_answer_that_claims_a_change_that_was_not_made_is_not_shown() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let t = app.teacher("T-CC-3", "general").await;
    let (id, _) = session(&app, &t).await;
    use_model(&app, "nchc-claims", false);

    let turn = chat(&app, &t, id, "把第 2 題改簡單一點").await;
    assert_eq!(turn["status"], "done", "{turn}");
    let r = &turn["result"];
    assert_eq!(
        r["answer"],
        "這一輪沒有改到學習單。如果要修改，請再說一次要改哪裡。"
    );
    assert_eq!(r["changes"], json!([]));
    assert_eq!(r["version_no"], Value::Null);
    let logs: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'prep_chat_turn' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert!(
        logs.last().unwrap()["claimed_without_change"] == true,
        "{logs:?}"
    );
    assert!(!stub.bodies().is_empty());
}

#[tokio::test]
async fn a_cut_off_answer_call_falls_back_to_the_words_before_it() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let t = app.teacher("T-CC-6", "general").await;
    let (id, _) = session(&app, &t).await;
    use_model(&app, "nchc-cutoff", false);

    let turn = chat(&app, &t, id, "第一題在問什麼？").await;
    assert_eq!(turn["status"], "done", "{turn}");
    let answer = turn["result"]["answer"].as_str().unwrap();
    assert!(answer.contains("林太太"), "{answer}");
    let bodies = stub.bodies();
    assert!(bodies.len() >= 2);
    assert!(bodies.last().unwrap().get("tools").is_none());
    // The cut-off call is kept in the research log.
    let calls = rows(&app, "prep_chat").await;
    assert_eq!(calls.first().unwrap().2, "shown");
    assert_eq!(calls.last().unwrap().2, "blocked");
}

#[tokio::test]
async fn tool_arguments_that_are_not_json_are_answered_with_the_reason() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let t = app.teacher("T-CC-7", "general").await;
    let (id, _) = session(&app, &t).await;
    use_model(&app, "nchc-badargs", false);

    let turn = chat(&app, &t, id, "第一題在問什麼？").await;
    assert_eq!(turn["status"], "done", "{turn}");
    assert!(turn["result"]["answer"]
        .as_str()
        .unwrap()
        .contains("林太太"));
    assert_eq!(turn["result"]["version_no"], Value::Null);
    // The call's output tells the model why, under the same call id.
    let bodies = stub.bodies();
    let second = bodies[1]["messages"].as_array().unwrap();
    let output = second.last().unwrap();
    assert_eq!(output["role"], "tool");
    assert_eq!(output["tool_call_id"], "call_1");
    assert!(
        output["content"]
            .as_str()
            .unwrap()
            .contains("參數不是正確的 JSON"),
        "{output}"
    );
    let logged: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM usage_logs WHERE event = 'prep_chat_tool' ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert_eq!(logged[0]["reason_code"], "bad_arguments");
}

#[tokio::test]
async fn the_tool_limit_ends_with_an_answer_call() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let t = app.teacher("T-CC-4", "general").await;
    let (id, block) = session(&app, &t).await;
    *stub.block_id.lock().unwrap() = block;
    use_model(&app, "nchc-loop", false);

    let turn = chat(&app, &t, id, "第一題在問什麼？").await;
    assert_eq!(turn["status"], "done", "{turn}");
    let bodies = stub.bodies();
    assert_eq!(bodies.len(), 18);
    assert!(
        bodies[..17].iter().all(|b| b["tools"].is_array()),
        "the tool phase"
    );
    assert!(bodies[17].get("tools").is_none(), "the answer call");
    assert_eq!(bodies[17]["response_format"]["type"], "json_schema");
    let r = &turn["result"];
    assert_eq!(r["tool_calls"], 16);
    let answer = r["answer"].as_str().unwrap();
    assert!(answer.contains("林太太"), "{answer}");
    assert!(answer.contains("工具次數已經用完"), "{answer}");
}

#[tokio::test]
async fn a_reasoning_model_gets_room_to_think() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let t = app.teacher("T-CC-5", "general").await;
    let (id, block) = session(&app, &t).await;
    *stub.block_id.lock().unwrap() = block;
    use_model(&app, "Kimi-K3", true);

    let turn = chat(&app, &t, id, "第一題在問什麼？").await;
    assert_eq!(turn["status"], "done", "{turn}");
    let bodies = stub.bodies();
    assert!(!bodies.is_empty());
    assert!(
        bodies.iter().all(|b| b["max_tokens"] == 22000),
        "{bodies:?}"
    );
    let calls = rows(&app, "prep_chat").await;
    assert!(!calls.is_empty());
    for (_, _, _, _, _, snapshot, _) in &calls {
        let req = &snapshot["request"];
        assert_eq!(req["thinking"], true);
        assert_eq!(req["sent_max_tokens"], 22000);
    }
}

#[tokio::test]
async fn the_pi_test_of_an_nchc_model_also_tries_the_chats_tools() {
    let (stub, url) = start_stub().await;
    let app = test_app!(nchc(&url));
    let pi = app.pi_token().await;

    // A reasoning model with no explicit choice: the default by model applies.
    let (s, v) = app
        .put(
            "/api/admin/ai-model",
            Some(&pi),
            json!({"provider": "openai_compatible", "model": "Kimi-K3", "timeout_secs": 120}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["active"]["provider"], "openai_compatible");
    assert_eq!(v["active"]["model"], "Kimi-K3");
    assert_eq!(v["active"]["timeout_secs"], 120);
    assert_eq!(v["active"]["thinking"], true);
    let bodies = stub.bodies();
    assert_eq!(bodies.len(), 2);
    assert_eq!(
        bodies[0]["response_format"]["json_schema"]["name"],
        "model_test"
    );
    assert_eq!(bodies[0]["max_tokens"], 64 + 16000);
    assert!(bodies[1]["tools"].is_array());
    assert!(bodies[1]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["function"]["name"] == "read_block"));
    assert!(bodies[1].get("response_format").is_none());
    assert_eq!(bodies[1]["max_tokens"], 64 + 16000);
    let tests = rows(&app, "admin_model_test").await;
    assert_eq!(tests.len(), 2);
    assert_eq!(tests[1].5["request"]["api"], "chat_completions");

    // A model that takes the plain call but not the chat's tools is not switched on.
    let (s, v) = app
        .put(
            "/api/admin/ai-model",
            Some(&pi),
            json!({"provider": "openai_compatible", "model": "nchc-no-tools",
                   "thinking": false, "timeout_secs": 60}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let why = v["error"]["message"].as_str().unwrap();
    assert!(why.contains("設定沒有儲存"), "{why}");
    assert!(why.contains("工具呼叫測試沒有通過"), "{why}");
    assert!(
        why.contains("這個模型不接受備課對話需要的工具呼叫"),
        "{why}"
    );
    assert_eq!(app.state.ai.active_settings().0.model, "Kimi-K3");

    // An explicit choice wins over the default list.
    let (s, v) = app
        .put(
            "/api/admin/ai-model",
            Some(&pi),
            json!({"provider": "openai_compatible", "model": "nchc-tools",
                   "thinking": true, "timeout_secs": 60}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["active"]["model"], "nchc-tools");
    assert_eq!(v["active"]["thinking"], true);
}
