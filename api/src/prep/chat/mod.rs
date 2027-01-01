//! The prep chat (docs/PREP_CHAT.md): a turn of kind `chat` answers questions and, when the
//! teacher asks for a change, edits the session's worksheet with tools.
//!
//! One turn: the messages are built in a fixed order (system prompt, the fixed prefix with the
//! material, the compact worksheet, the class and the teacher's habits, the recent turns, then
//! this turn's request) so OpenAI's automatic prompt cache covers everything but the end; the
//! model is called with `tools` on the Responses API ([`crate::ai::chat`]) or, on an
//! OpenAI-compatible server (國網中心), on chat completions
//! ([`crate::ai::chat_completions`]); every tool call is run on a working copy of the worksheet
//! ([`tools::Work`]) and answered with a `function_call_output`; later calls only append. When
//! the model stops calling tools its last message is the answer. On an OpenAI-compatible server
//! the tools and the strict answer schema cannot go in one request (#613: the models skip the
//! tools and answer with JSON that claims a change they never made), so the tool phase goes
//! without the schema and one last call without tools asks for the answer in it. The whole turn
//! then writes ONE new worksheet version (or none), every changed block first going to the block
//! history. The changes shown to the teacher come from the difference between the worksheet as it
//! was and as it was left, not from what the model said.
//!
//! The answer is the model's last message under a strict JSON schema (`paragraphs`,
//! `follow_ups`; the same `text.format` on every call of the turn, so the request prefix stays
//! the same). It is read like an `ask` answer; a message that is not that JSON is used as
//! plain text, so a turn never fails for the shape of its last message.

pub mod origin;
pub mod site_help;
pub mod tools;
pub mod view;

use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use self::tools::Work;
use self::view::{Change, NotApplied};
use super::run::{self, Outcome, TurnInput};
use super::store;
use super::KEY_CHAT;
use super::{ask_schema, clean_paragraphs, RawAnswer};
use super::{context, revision};
use crate::ai::chat::{ChatMessage, ChatRequest, ToolCall, ToolChoice, ToolSpec};
use crate::ai::interactions::{self, elapsed_ms, Finish, InteractionMeta, Links};
use crate::ai::ProviderError;
use crate::audit::{log_usage, scaffold_id};
use crate::config::AiProviderKind;
use crate::error::{AppError, AppResult};
use crate::generation::{MSG_DISABLED, MSG_ERROR, MSG_TIMEOUT, MSG_UNREADABLE};
use crate::progress::{self, Step, Tracker};
use crate::prompts;
use crate::vocabulary::Lexicon;
use crate::worksheet::ai as ws_ai;
use crate::worksheet::images;
use crate::worksheet::store::{self as ws_store, Worksheet};
use crate::worksheet::{Block, Content, ANSWER_FORMATS};
use crate::AppState;

pub const SCAFFOLD: &str = "SC-PREP-CHAT";
pub const SCHEMA_NAME: &str = "prep_chat";
/// Most tool calls and model calls of one turn. A teacher who asks for something in every
/// block of a sheet (an instruction for each of six blocks, #536) needs a call per block and a
/// few more; 8 ran out after two blocks. One model call runs one tool (`parallel_tool_calls`
/// is off), so the model calls are the tool calls plus the answer and a spare.
pub const MAX_TOOL_CALLS: u32 = 16;
pub const MAX_MODEL_CALLS: u32 = MAX_TOOL_CALLS + 2;
/// Output budget of one call (the reasoning gets room on top of it).
const MAX_TOKENS: u32 = 6000;
/// Turns of the conversation the model reads.
const RECENT_TURNS: usize = 6;

pub const MSG_NEEDS_TOOLS: &str =
    "這個功能需要 OpenAI 或國網中心的模型。請 PI 在後台切換文字模型。";
const MSG_CHANGED_MEANWHILE: &str =
    "這份學習單在 Manna 處理的時候被改過了，所以這一輪的修改沒有套用。請再說一次。";
const MSG_LIMIT: &str =
    "（這一輪的工具次數已經用完，所以先用目前完成的部分收尾；還沒做完的請再說一次。）";
const MSG_NOT_CHANGED: &str = "這一輪沒有改到學習單。如果要修改，請再說一次要改哪裡。";
const MSG_NO_UNDO: &str = "這一輪沒有可以復原的修改。";
/// What the prep chat asks a model that answered in words instead of the schema (#613).
///
/// Measured on NCHC (2026-12-18): asked only to 「say what this turn changed」, Muse took this
/// request for a new turn, called its own edit 「上一輪」 and wrote that nothing was changed, and
/// opened a plain answer with 「這一輪沒有修改」. So the request says the work above belongs to
/// the teacher's request, and that a question gets an answer with no word about changes.
const ANSWER_REQUEST: &str = "以上是你處理老師這次要求的過程，上面的工具呼叫都屬於這一次。現在把要給老師的回答寫成指定的 JSON（paragraphs、follow_ups）：用工具改了學習單，就說改了什麼；老師要修改卻沒改成，就說沒改成與原因；老師只是發問，就直接回答，不必提修改。沒有改的地方不要說改好了。";

/// `result` of a `chat` turn (docs/PREP_CHAT.md section 4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatResult {
    pub answer: String,
    pub follow_ups: Vec<String>,
    pub changes: Vec<Change>,
    pub not_applied: Vec<NotApplied>,
    pub version_no: Option<i32>,
    pub undoable: bool,
    pub tool_calls: u32,
}

/// What it takes to put a turn's changes back (`prep_turns.chat_undo`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct UndoRecord {
    worksheet_id: i64,
    version_no: i32,
    order_before: Vec<String>,
    order_after: Vec<String>,
    moved: bool,
    blocks: Vec<UndoBlock>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct UndoBlock {
    id: String,
    /// `None`: the turn added the block.
    before: Option<Block>,
    after: Block,
    history_id: Option<i64>,
}

// ---------------------------------------------------------------- one turn

/// Everything the calls of a turn log the same way.
struct Calls<'a> {
    state: &'a AppState,
    meta: InteractionMeta,
    ai: crate::ai::ActiveAi,
    base: Value,
    tool_names: Vec<&'static str>,
    paced: bool,
}

struct Answered {
    /// `None` when the model asked for tools.
    response: crate::ai::chat::ChatResponse,
    interaction_id: i64,
}

fn describe(m: &ChatMessage) -> Value {
    let (chars, extra) = match m {
        ChatMessage::Assistant { tool_calls, .. } if !tool_calls.is_empty() => (
            m.chars(),
            Some(json!(tool_calls
                .iter()
                .map(|c| json!({ "id": c.id, "name": c.name,
                    "arguments_chars": c.arguments.chars().count() }))
                .collect::<Vec<_>>())),
        ),
        _ => (m.chars(), None),
    };
    let text = match m {
        ChatMessage::System(t) => t.clone(),
        ChatMessage::User { text, .. } => text.clone(),
        ChatMessage::Assistant {
            content,
            tool_calls,
            ..
        } => format!(
            "{}{}",
            content.clone().unwrap_or_default(),
            tool_calls
                .iter()
                .map(|c| c.arguments.clone())
                .collect::<String>()
        ),
        ChatMessage::Tool { content, .. } => content.clone(),
    };
    let mut v = json!({
        "role": m.role(), "chars": chars,
        "sha256": &crate::auth::sha256_hex(&text)[..16],
    });
    if let Some(calls) = extra {
        v["tool_calls"] = calls;
    }
    v
}

fn research_calls(calls: &[crate::ai::chat::ToolCall]) -> Vec<Value> {
    calls
        .iter()
        .map(|call| {
            json!({
                "id": call.id, "name": call.name, "arguments": call.arguments,
            })
        })
        .collect()
}

fn research_message(message: &ChatMessage) -> Value {
    let mut row = match message {
        ChatMessage::System(text) => json!({ "text": text }),
        ChatMessage::User { text, images } => json!({ "text": text, "image_count": images.len() }),
        ChatMessage::Assistant {
            content,
            tool_calls,
            ..
        } => json!({ "text": content, "tool_calls": research_calls(tool_calls) }),
        ChatMessage::Tool { call_id, content } => json!({ "call_id": call_id, "text": content }),
    };
    row["role"] = json!(message.role());
    row
}

impl Calls<'_> {
    /// One call. The operational log keeps lengths and hashes. The associated research copy
    /// holds text and is cleared when its source material is deleted.
    async fn call(
        &self,
        no: u32,
        req: &ChatRequest,
        logged: &[Value],
    ) -> AppResult<Result<Answered, String>> {
        let db = &self.state.db;
        let mut snapshot = self.base.clone();
        // The API the call goes to and what was sent to it (the switches and limits of that
        // API's request), never any text.
        let mut request = self.ai.chat_request_record(req);
        request["model_call"] = json!(no);
        snapshot["request"] = request;
        snapshot["tools"] = json!(self.tool_names);
        snapshot["messages"] = json!(logged);
        let id = interactions::insert_interaction(
            db,
            &self.meta,
            self.ai.provider_name(),
            &self.ai.model,
            &snapshot,
            i32::try_from(no).unwrap_or(i32::MAX),
            None,
        )
        .await?;
        // Over the day's limit: nothing is sent (`ai::daily_limit`).
        if self.ai.enabled()
            && crate::ai::daily_limit::reached(db, self.meta.teacher_id, id).await?
        {
            crate::ai::execution::finish_failure(db, id, 0, &ProviderError::DailyLimit).await?;
            return Ok(Err(crate::ai::pipeline::MSG_DAILY_LIMIT.to_string()));
        }
        if self.meta.links.worksheet_id.is_some() {
            let messages = req
                .messages
                .iter()
                .map(research_message)
                .collect::<Vec<_>>();
            crate::ai::payload::capture(db, id, json!({ "messages": messages })).await?;
        }
        if self.paced {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
        let start = Instant::now();
        let (response, retries) = self.ai.complete_chat_counted(req).await;
        let latency_ms = elapsed_ms(start);
        // The guard's repeats are kept for a failed call too, like every other feature's calls.
        interactions::record_usage_counted(
            db,
            id,
            response.as_ref().ok().and_then(|r| r.usage),
            retries,
        )
        .await?;
        match response {
            Ok(r) => {
                if self.meta.links.worksheet_id.is_some() {
                    crate::ai::payload::reply(
                        db,
                        id,
                        json!({
                            "content": r.content, "tool_calls": research_calls(&r.tool_calls),
                        }),
                    )
                    .await?;
                }
                let output = if r.tool_calls.is_empty() {
                    r.content
                        .as_deref()
                        .and_then(|c| serde_json::from_str::<Value>(c).ok())
                        .unwrap_or_else(|| json!({ "text_chars": r.content.as_deref().map_or(0, |c| c.chars().count()) }))
                } else {
                    json!({
                        "tool_calls": r.tool_calls.iter().map(|c| json!({
                            "id": c.id, "name": c.name,
                            "arguments_sha256": &crate::auth::sha256_hex(&c.arguments)[..16],
                        })).collect::<Vec<_>>()
                    })
                };
                interactions::finish_interaction(
                    db,
                    id,
                    Finish {
                        status: "shown",
                        output: Some(output),
                        citations: Vec::new(),
                        check_results: None,
                        model_version: Some(r.model_version.clone()),
                        error_detail: None,
                        latency_ms,
                    },
                )
                .await?;
                Ok(Ok(Answered {
                    response: r,
                    interaction_id: id,
                }))
            }
            Err(e) => {
                let kind = crate::ai::execution::finish_failure(db, id, latency_ms, &e).await?;
                use crate::ai::execution::Failure;
                Ok(Err(match (kind, &e) {
                    (Failure::Timeout, _) => MSG_TIMEOUT.to_string(),
                    (_, ProviderError::Disabled) => MSG_DISABLED.to_string(),
                    (Failure::Retryable, _) => MSG_UNREADABLE.to_string(),
                    (Failure::Error(kind), _) => kind.message(MSG_ERROR).to_string(),
                }))
            }
        }
    }
}

fn fail<T>(message: &str) -> AppResult<Result<T, String>> {
    Ok(Err(message.to_string()))
}

/// The worksheet a turn works on and what rides with it.
struct Loaded {
    ws: Worksheet,
    latest: ws_store::Version,
    images: images::WorksheetImages,
    lexicon: Option<Arc<Lexicon>>,
    /// Manna is still generating the worksheet: the turn may only answer.
    generating: bool,
}

/// Everything the loop needs once the fixed prefix is built.
struct Prefix<'a> {
    work: Option<Work<'a>>,
    calls: Calls<'a>,
    messages: Vec<ChatMessage>,
    logged: Vec<Value>,
    specs: Vec<ToolSpec>,
    fake_blocks: Value,
    can_edit: bool,
}

/// What the model calls ended with.
struct Looped {
    final_answer: Option<String>,
    last_interaction: Option<i64>,
    tool_calls: u32,
    model_calls: u32,
    limit_hit: bool,
    /// The answer was asked for apart from the tools (an OpenAI-compatible server, #613).
    apart: bool,
}

/// What was written to the worksheet.
struct Applied {
    changes: Vec<Change>,
    not_applied: Vec<NotApplied>,
    version_no: Option<i32>,
}

/// `Ok(Err(message))`: the turn failed and nothing was applied.
pub async fn run(
    state: &AppState,
    input: &TurnInput,
    progress: &Arc<Tracker>,
) -> AppResult<Outcome> {
    let ai = state.ai.active();
    if !ai.enabled() {
        return Ok(Err(MSG_DISABLED.to_string()));
    }
    if !matches!(
        ai.kind,
        AiProviderKind::OpenAi | AiProviderKind::OpenAiCompatible | AiProviderKind::Fake
    ) {
        return Ok(Err(MSG_NEEDS_TOOLS.to_string()));
    }
    let request = input.turn.request.trim().to_string();
    let loaded = match load(state, input, progress).await? {
        Ok(loaded) => loaded,
        Err(message) => return Ok(Err(message)),
    };
    let worksheet_id = loaded.as_ref().map(|l| l.ws.id);
    let mut prefix = build_prefix(state, input, &ai, &request, loaded.as_ref()).await?;
    let looped =
        match tool_loop(state, input, progress, &request, worksheet_id, &mut prefix).await? {
            Ok(looped) => looped,
            Err(message) => return Ok(Err(message)),
        };
    let applied = match apply(state, input, loaded.as_ref(), &mut prefix, &looped).await? {
        Ok(applied) => applied,
        Err(message) => return Ok(Err(message)),
    };
    let result = finish(state, input, worksheet_id, &looped, applied).await;
    progress.done("answer").await;
    Ok(Ok((Some(json!(result)), looped.last_interaction)))
}

/// The worksheet the turn works on (none: the chat only answers), its latest version, pictures
/// and word list.
async fn load(
    state: &AppState,
    input: &TurnInput,
    progress: &Arc<Tracker>,
) -> AppResult<Result<Option<Loaded>, String>> {
    let db = &state.db;
    let ws: Option<Worksheet> = match input.worksheet_id {
        Some(id) => match ws_store::owned(db, id, input.session.teacher_id).await {
            Ok(ws) => Some(ws),
            Err(AppError::NotFound(_)) => return Ok(Err(run::MSG_WORKSHEET_GONE.to_string())),
            Err(e) => return Err(e),
        },
        None => None,
    };
    sqlx::query("UPDATE prep_turns SET chat_worksheet_id = $2 WHERE id = $1")
        .bind(input.turn.id)
        .bind(ws.as_ref().map(|w| w.id))
        .execute(db)
        .await?;
    let loaded = match ws {
        Some(ws) => {
            let generating = ws_ai::is_running(state, ws.id).await?;
            Some(Loaded {
                latest: ws_store::latest(db, ws.id).await?,
                images: images::states(state, ws.id).await?,
                lexicon: crate::vocabulary::active(state).await?,
                generating,
                ws,
            })
        }
        None => None,
    };
    progress.done(progress::READ).await;
    Ok(Ok(loaded))
}

/// The messages in their fixed order (the prefix, the recent turns, this request), the working
/// copy and the logging context of the calls.
async fn build_prefix<'a>(
    state: &'a AppState,
    input: &TurnInput,
    ai: &crate::ai::ActiveAi,
    request: &str,
    loaded: Option<&'a Loaded>,
) -> AppResult<Prefix<'a>> {
    let db = &state.db;
    let session = &input.session;
    let turn = &input.turn;
    let ws = loaded.map(|l| &l.ws);
    let worksheet_id = ws.map(|w| w.id);
    let generating = loaded.is_some_and(|l| l.generating);
    let can_edit = loaded.is_some() && !generating;

    let material = match ws {
        Some(w) => Some(w.material.clone()),
        None => context::material(db, session).await?,
    };
    let (profile, class_snapshot) = context::class_profile(state, session).await?;
    let passage_text = material.as_ref().map(|m| m.marked());
    let work = loaded.map(|l| {
        Work::new(
            &l.ws,
            turn.id,
            l.latest.content.clone(),
            material.as_ref().map(|m| m.text()).unwrap_or_default(),
            l.lexicon.clone(),
            l.images.clone(),
            state.storage.is_some(),
        )
    });
    let compact = match &work {
        Some(w) => view::compact(&w.content, &w.labels, w.printed(), &w.states),
        None => "（這個備課對話還沒有學習單，所以這一輪只能回答問題，不能修改。）".to_string(),
    };
    let compact = if generating {
        format!("{compact}\n\n（Manna 正在產生這份學習單，這一輪不能修改，只能回答問題。）")
    } else {
        compact
    };
    let picture_rules = match loaded.map(|l| &l.images) {
        Some(i) if i.enabled && state.storage.is_some() => format!(
            "圖片：可以用 redraw_picture 重畫一張圖（這份學習單還可以重畫 {} 次）。",
            i.regenerations_left
        ),
        _ => {
            "圖片：這個環境不能重畫圖，不要呼叫 redraw_picture；老師要求時請說明目前沒有開啟產圖。"
                .to_string()
        }
    };
    let prompt = prompts::latest_required(db, KEY_CHAT).await?;
    let vars: std::collections::HashMap<&'static str, String> = std::collections::HashMap::from([
        (
            "class_profile",
            crate::class_start::for_prompt(&profile)
                + &crate::memory::class_prep::lookup(
                    state,
                    session.teacher_id,
                    session.class_id,
                    material
                        .as_ref()
                        .and_then(|v| v.source.material_id)
                        .or(session.material_id),
                    request,
                    format!("prep-{}", session.id),
                    crate::memory::class_relevance::Step::Chat,
                )
                .await
                .text,
        ),
        (
            "material_title",
            material
                .as_ref()
                .map_or("（沒有教材）".to_string(), |m| m.display_title()),
        ),
        (
            "paragraph_count",
            material
                .as_ref()
                .map_or(0, |m| m.paragraphs.len())
                .to_string(),
        ),
        (
            "passage_numbered",
            passage_text
                .clone()
                .unwrap_or_else(|| "（教師沒有提供教材）".to_string()),
        ),
        (
            "worksheet_title",
            ws.map_or("（還沒有學習單）".to_string(), |w| w.title.clone()),
        ),
        ("worksheet_compact", compact.clone()),
        ("picture_rules", picture_rules),
        ("answer_format_labels", ANSWER_FORMATS.join("、")),
        ("site_help", site_help::fixed_text(site_help::sections())),
    ]);
    let required = [
        ("passage_numbered", "教材"),
        ("worksheet_compact", "學習單目前的內容"),
        ("picture_rules", "圖片"),
    ];
    let prompts::Rendered {
        mut system,
        user: mut prefix,
        mut logged_system,
        logged_user: mut logged_prefix,
        ..
    } = prompts::render_logged(
        &prompt,
        &vars,
        &required,
        &[
            ("passage_numbered", "備課對話教材"),
            ("worksheet_compact", "由教材衍生的學習單內容"),
        ],
    );
    // A conversation opened for a worksheet made elsewhere: where it came from (逐步設計's unit
    // and lesson, or 初稿檢核's latest completed check), part of the fixed prefix.
    let origin = match (ws, &work) {
        (Some(w), Some(work)) => origin::read(db, session.source_worksheet_id, w, work).await?,
        _ => None,
    };
    if let Some(o) = &origin {
        prefix.push_str(&format!("\n\n{}", o.text));
        logged_prefix.push_str(&format!(
            "\n\n{}",
            prompts::redacted("學習單來源與初稿檢核", &o.text)
        ));
    }
    // The teacher's habits, as every step that writes for the teacher gets them.
    let mut memory_snapshot = Value::Null;
    if let Some(ctx) = crate::memory::habit_context(
        state,
        session.teacher_id,
        KEY_CHAT,
        &format!("{prefix}\n{request}"),
    )
    .await?
    {
        if let Some(a) = &ctx.applied {
            system.push_str(&a.system);
            prefix.push_str(&a.user);
            logged_system.push_str(&a.system);
            logged_prefix.push_str(&a.user);
        }
        memory_snapshot = crate::memory::snapshot_for(state, session.teacher_id, &ctx).await;
    }

    // The recent turns and this turn's request.
    let (_, recent_text) = context::recent_turns_n(db, session.id, turn.seq, RECENT_TURNS).await?;
    let recent_message = format!("先前的對話（最近 {RECENT_TURNS} 輪以內）：\n{recent_text}");
    let attached = crate::request_images::load(state, Some(turn.id), None).await?;
    let request_text = if request.is_empty() {
        "（老師沒有寫字）".to_string()
    } else {
        format!("{request}{}", attached.note())
    };
    // Other sections of the site manual that this turn's request matches (the page the chat is on is in the
    // fixed prefix already): a message of their own, before the request.
    let help_found = site_help::find(site_help::sections(), request, site_help::FOUND);
    let mut messages = vec![
        ChatMessage::System(system),
        ChatMessage::User {
            text: prefix,
            images: Vec::new(),
        },
        ChatMessage::User {
            text: recent_message.clone(),
            images: Vec::new(),
        },
    ];
    if let Some(text) = site_help::found_text(&help_found) {
        messages.push(ChatMessage::User {
            text,
            images: Vec::new(),
        });
    }
    messages.push(ChatMessage::User {
        text: request_text.clone(),
        images: attached.images.clone(),
    });
    let logged: Vec<Value> = messages.iter().map(describe).collect();

    let specs = if can_edit { tools::specs() } else { Vec::new() };
    let tool_names: Vec<&'static str> = specs.iter().map(|t| t.name).collect();
    let fake_blocks = work
        .as_ref()
        .map_or(json!([]), |w| view::fake_blocks(&w.content, &w.labels));
    let calls = Calls {
        state,
        meta: InteractionMeta {
            teacher_id: session.teacher_id,
            module: KEY_CHAT,
            unit_id: None,
            lesson_id: None,
            scaffold_id: scaffold_id(db, SCAFFOLD).await?,
            prompt_version_id: Some(prompt.id),
            links: Links {
                worksheet_id,
                prep_turn_id: Some(turn.id),
                ..Links::default()
            },
        },
        ai: ai.clone(),
        base: json!({
            "inputs": {
                "request": request,
                "recent_turns": prompts::redacted("先前的對話", &recent_text),
                "passage_numbered": prompts::redacted("備課對話教材", &passage_text.clone().unwrap_or_default()),
                "worksheet_compact": prompts::redacted("由教材衍生的學習單內容", &compact),
                "worksheet_origin": origin.as_ref().map(|o| prompts::redacted("學習單來源與初稿檢核", &o.text)),
                "site_help_found": help_found.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(),
            },
            "prep": {
                "session_id": session.id, "turn_id": turn.id, "kind": turn.kind,
                "material_id": session.material_id, "worksheet_id": worksheet_id,
                "class_context": class_snapshot, "attached_images": attached.record,
                "can_edit": can_edit,
                "source_worksheet_id": session.source_worksheet_id,
                "worksheet_origin": origin.as_ref().map(|o| o.record.clone()),
            },
            "prompt": { "key": KEY_CHAT, "version_no": prompt.version_no,
                        "system": logged_system, "user": logged_prefix },
            "schema": SCHEMA_NAME,
            "teacher_memory": memory_snapshot,
        }),
        tool_names,
        paced: ai.kind == AiProviderKind::Fake && request.contains("FAKE_CHAT_PACED"),
    };
    Ok(Prefix {
        work,
        calls,
        messages,
        logged,
        specs,
        fake_blocks,
        can_edit,
    })
}

/// Calls the model until it answers (or the limits are hit), running its tool calls on the
/// working copy. On an OpenAI-compatible server the tools and the answer schema cannot go in one
/// request (#613), so the tool phase goes without the schema and a model that stops calling
/// tools without an answer in the schema gets one more call that asks for it.
async fn tool_loop(
    state: &AppState,
    input: &TurnInput,
    progress: &Arc<Tracker>,
    request: &str,
    worksheet_id: Option<i64>,
    prefix: &mut Prefix<'_>,
) -> AppResult<Result<Looped, String>> {
    let session = &input.session;
    let turn = &input.turn;
    let Prefix {
        work,
        calls,
        messages,
        logged,
        specs,
        fake_blocks,
        can_edit,
    } = prefix;
    let mut tool_calls: u32 = 0;
    let mut model_calls: u32 = 0;
    let mut limit_hit = false;
    let mut final_answer: Option<(String, i64)> = None;
    let mut last_interaction: Option<i64> = None;
    // On an OpenAI-compatible server the tools and the strict answer schema cannot go in one
    // request (#613): the tool phase goes without the schema, and the answer comes from a call
    // of its own once the model stops calling tools.
    let apart = calls.ai.answers_apart();
    let mut answer_phase = false;
    // What the model wrote in words before it was asked for the answer in the schema.
    let mut words: Option<String> = None;
    while model_calls < MAX_MODEL_CALLS {
        model_calls += 1;
        let answer_call = apart && (limit_hit || answer_phase || specs.is_empty());
        let req = ChatRequest {
            messages: messages.clone(),
            tools: if answer_call {
                Vec::new()
            } else {
                specs.clone()
            },
            tool_choice: if limit_hit {
                ToolChoice::None
            } else {
                ToolChoice::Auto
            },
            answer_schema_name: SCHEMA_NAME,
            answer_schema: ask_schema(),
            max_tokens: MAX_TOKENS,
            cache_key: Some(format!("prep-chat-{}", session.id)),
            fake_context: json!({
                "task": KEY_CHAT, "request": request, "blocks": fake_blocks,
                "can_edit": can_edit,
            }),
        };
        let answered = match calls.call(model_calls, &req, logged).await? {
            Ok(a) => a,
            // The answer asked for apart failed (measured on NCHC: gemma-4-26B-A4B-it ran out
            // of tokens inside the strict schema): the words the model wrote just before answer
            // the teacher too, so the turn keeps its work instead of failing. The failed call
            // stays in the research log.
            Err(_) if answer_call && words.is_some() => {
                final_answer = words
                    .take()
                    .map(|w| (w, last_interaction.unwrap_or_default()));
                break;
            }
            Err(message) => return Ok(Err(message)),
        };
        last_interaction = Some(answered.interaction_id);
        let response = answered.response;
        if response.tool_calls.is_empty() && apart && !answer_call {
            // The model stopped using tools and answered in words instead of the schema.
            let text = response.content.clone().unwrap_or_default();
            let is_answer = match serde_json::from_str::<RawAnswer>(text.trim()) {
                Ok(r) => r.paragraphs.iter().any(|p| !p.trim().is_empty()),
                Err(_) => false,
            };
            if is_answer {
                final_answer = Some((text, answered.interaction_id));
                break;
            }
            if model_calls < MAX_MODEL_CALLS {
                if !text.trim().is_empty() {
                    let said = ChatMessage::Assistant {
                        content: Some(text.clone()),
                        tool_calls: Vec::new(),
                        replay: Vec::new(),
                    };
                    logged.push(describe(&said));
                    messages.push(said);
                    words = Some(text.clone());
                }
                let ask = ChatMessage::User {
                    text: ANSWER_REQUEST.into(),
                    images: Vec::new(),
                };
                logged.push(describe(&ask));
                messages.push(ask);
                answer_phase = true;
                continue;
            }
            // No call left: the words are the answer.
            final_answer = Some((text, answered.interaction_id));
            break;
        }
        if response.tool_calls.is_empty() || limit_hit {
            if let Some(text) = response.content.clone() {
                final_answer = Some((text, answered.interaction_id));
            }
            if !response.tool_calls.is_empty() {
                // Asked for tools although it was told to answer.
                limit_hit = true;
            }
            break;
        }
        let assistant = ChatMessage::Assistant {
            content: response.content.clone(),
            tool_calls: response.tool_calls.clone(),
            replay: response.replay.clone(),
        };
        logged.push(describe(&assistant));
        messages.push(assistant);
        for call in &response.tool_calls {
            let allowed = tool_calls < MAX_TOOL_CALLS;
            let message = match work.as_mut().filter(|_| allowed) {
                Some(w) => {
                    tool_calls += 1;
                    run_tool(
                        state,
                        progress,
                        w,
                        call,
                        tool_calls,
                        session.teacher_id,
                        turn.id,
                    )
                    .await
                }
                None => {
                    limit_hit = true;
                    log_tool(
                        state,
                        session.teacher_id,
                        (turn.id, worksheet_id),
                        call,
                        false,
                        "limit",
                        None,
                    )
                    .await;
                    "這一輪的工具次數已經用完，這個呼叫沒有執行。請直接用文字回答，說明做了什麼、還有什麼沒做。"
                        .to_string()
                }
            };
            let tool_message = ChatMessage::Tool {
                call_id: call.id.clone(),
                content: message,
            };
            logged.push(describe(&tool_message));
            messages.push(tool_message);
        }
    }
    if final_answer.is_none() {
        limit_hit = true;
    }
    progress
        .add(Step::new("answer", "整理回答").with_status(progress::StepStatus::Pending))
        .await;
    progress.start("answer").await;
    Ok(Ok(Looped {
        final_answer: final_answer.map(|(text, _)| text),
        last_interaction,
        tool_calls,
        model_calls,
        limit_hit,
        apart,
    }))
}

/// Writes the turn's one new version, then queues the redrawn pictures.
async fn apply(
    state: &AppState,
    input: &TurnInput,
    loaded: Option<&Loaded>,
    prefix: &mut Prefix<'_>,
    looped: &Looped,
) -> AppResult<Result<Applied, String>> {
    let db = &state.db;
    let mut applied = Applied {
        changes: Vec::new(),
        not_applied: Vec::new(),
        version_no: None,
    };
    if let (Some(w), Some(Loaded { ws, latest, .. })) = (prefix.work.as_mut(), loaded) {
        let text_changed = w.content != w.original;
        if text_changed || !w.redraws.is_empty() {
            match commit(
                state,
                ws,
                w,
                latest.version_no,
                input.turn.id,
                looped.last_interaction,
                text_changed,
            )
            .await?
            {
                Ok(no) => applied.version_no = no,
                Err(message) => return Ok(Err(message)),
            }
        }
        applied.changes = view::changes(w);
        for ((_, _), (label, reason)) in &w.failed {
            applied.not_applied.push(NotApplied {
                label: label.clone(),
                reason: reason.clone(),
            });
        }
        // The pictures: queued once the version is written.
        let mut queued = 0;
        for r in std::mem::take(&mut w.redraws) {
            let name = w.name(&r.block_id);
            match images::regenerate(state, ws, &r.slot_id, Some(&r.note)).await {
                Ok(_) => {
                    queued += 1;
                    let k = w
                        .content
                        .block(&r.block_id)
                        .and_then(|b| b.image_slots.iter().position(|s| s.id == r.slot_id))
                        .map_or(1, |p| p + 1);
                    applied.changes.push(Change {
                        target: "picture".into(),
                        block_id: Some(r.block_id.clone()),
                        label: format!("{name}的圖"),
                        summary: format!("重畫第 {k} 張圖（畫好會自動出現）"),
                    });
                }
                Err(e) => applied.not_applied.push(NotApplied {
                    label: format!("{name}的圖"),
                    reason: match e {
                        AppError::Internal(_) => "圖片這一步發生錯誤，沒有處理。".to_string(),
                        other => run::teacher_message(&other),
                    },
                }),
            }
        }
        if let (Some(no), true) = (applied.version_no, queued > 0) {
            ws_store::snapshot_version_pictures(db, ws.id, no).await?;
        }
    }
    Ok(Ok(applied))
}

/// The turn's result: the answer (or a line that says what happened) and the usage record.
async fn finish(
    state: &AppState,
    input: &TurnInput,
    worksheet_id: Option<i64>,
    looped: &Looped,
    applied: Applied,
) -> ChatResult {
    let Applied {
        changes,
        not_applied,
        version_no,
    } = applied;
    let (mut answer, follow_ups) = match &looped.final_answer {
        Some(text) => parse_answer(text),
        None => (String::new(), Vec::new()),
    };
    if answer.trim().is_empty() {
        answer = if !changes.is_empty() {
            "已依你的要求處理，改了哪些地方列在下面。".to_string()
        } else if !not_applied.is_empty() {
            "這次沒有改成，原因列在下面。".to_string()
        } else {
            "這一輪處理完了，沒有修改學習單。".to_string()
        };
    }
    // An answer that says the worksheet was changed when nothing was changed must not reach the
    // teacher as the result (#613). Only where it was measured: on an OpenAI-compatible server
    // the models wrote such answers; on OpenAI an answer about an earlier turn (「上一輪已將…」)
    // would be replaced for nothing.
    let claimed_without_change =
        looped.apart && changes.is_empty() && not_applied.is_empty() && claims_change(&answer);
    if claimed_without_change {
        answer = MSG_NOT_CHANGED.to_string();
    }
    if looped.limit_hit {
        answer = format!("{answer}\n\n{MSG_LIMIT}");
    }
    let result = ChatResult {
        answer,
        follow_ups,
        undoable: version_no.is_some(),
        changes,
        not_applied,
        version_no,
        tool_calls: looped.tool_calls,
    };
    if let Err(e) = log_usage(
        &state.db,
        input.session.teacher_id,
        "prep_chat_turn",
        json!({
            "turn_id": input.turn.id, "worksheet_id": worksheet_id, "version_no": result.version_no,
            "tool_calls": looped.tool_calls, "model_calls": looped.model_calls,
            "changed": !result.changes.is_empty(), "changes": result.changes.len(),
            "not_applied": result.not_applied.len(), "undone": false,
            "claimed_without_change": claimed_without_change,
        }),
    )
    .await
    {
        tracing::warn!(error = %e, "could not log the prep chat turn");
    }
    result
}

async fn log_tool(
    state: &AppState,
    teacher_id: i64,
    (turn_id, worksheet_id): (i64, Option<i64>),
    call: &ToolCall,
    ok: bool,
    code: &str,
    block_id: Option<&str>,
) {
    let r = log_usage(
        &state.db,
        teacher_id,
        "prep_chat_tool",
        json!({ "turn_id": turn_id, "worksheet_id": worksheet_id, "tool": call.name,
                "block_id": block_id, "ok": ok, "reason_code": code }),
    )
    .await;
    if let Err(e) = r {
        tracing::warn!(error = %e, "could not log a prep chat tool call");
    }
}

/// Runs a tool call on the working copy, with its progress step and its log line.
async fn run_tool(
    state: &AppState,
    progress: &Arc<Tracker>,
    work: &mut Work<'_>,
    call: &ToolCall,
    n: u32,
    teacher_id: i64,
    turn_id: i64,
) -> String {
    let key = format!("tool{n}");
    let args: Value = serde_json::from_str(&call.arguments).unwrap_or(Value::Null);
    let label = work.target_of(&call.name, &args);
    progress.add(Step::new(&key, &label)).await;
    progress.start(&key).await;
    let result = work.exec(&call.name, &call.arguments);
    log_tool(
        state,
        teacher_id,
        (turn_id, Some(work.ws.id)),
        call,
        result.ok,
        result.code,
        result.block_id.as_deref(),
    )
    .await;
    if result.ok {
        progress.done(&key).await;
    } else {
        progress.fail(&key, "沒有通過檢查").await;
    }
    result.text
}

/// Words with which an answer says the worksheet was changed. An answer that says so when the
/// turn changed nothing must not reach the teacher as the result (#613).
const CHANGE_CLAIMS: [&str; 22] = [
    "已將",
    "已經將",
    "已把",
    "已經把",
    "已修改",
    "已經修改",
    "已改好",
    "改好了",
    "已改成",
    "已經改成",
    "已調整",
    "已經調整",
    "已更新",
    "已經更新",
    "已新增",
    "已經新增",
    "已刪除",
    "已經刪除",
    "已移除",
    "已重畫",
    "已替換",
    "已經替換",
];

fn claims_change(answer: &str) -> bool {
    CHANGE_CLAIMS.iter().any(|w| answer.contains(w))
}

/// The model's last message: the JSON answer, or else its text as it is.
fn parse_answer(text: &str) -> (String, Vec<String>) {
    let raw: Option<RawAnswer> = serde_json::from_str(text.trim()).ok();
    let (paragraphs, follow_ups): (Vec<String>, Vec<String>) = match raw {
        Some(r) => (r.paragraphs, r.follow_ups),
        None => (text.split("\n\n").map(str::to_string).collect(), Vec::new()),
    };
    clean_paragraphs(&paragraphs, &follow_ups, "\n\n")
}

// ---------------------------------------------------------------- one new version

/// Writes the turn's changes as ONE version of the worksheet (nothing when the text did not
/// change), after checking that the worksheet is still as the turn found it. Each changed block
/// goes to the block history with the block as it was left (so a later undo can tell it was
/// edited since). `Ok(Err(message))`: nothing was applied.
async fn commit(
    state: &AppState,
    ws: &Worksheet,
    work: &Work<'_>,
    base_version_no: i32,
    turn_id: i64,
    interaction_id: Option<i64>,
    text_changed: bool,
) -> AppResult<Result<Option<i32>, String>> {
    let db = &state.db;
    if ws_ai::is_running(state, ws.id).await? {
        return fail(run::MSG_WORKSHEET_BUSY);
    }
    let mut tx = db.begin().await?;
    ws_store::lock(&mut tx, ws.id).await?;
    let alive: Option<i64> =
        sqlx::query_scalar("SELECT id FROM worksheets WHERE id = $1 AND deleted_at IS NULL")
            .bind(ws.id)
            .fetch_optional(&mut *tx)
            .await?;
    let current: Option<i32> = sqlx::query_scalar(
        "SELECT MAX(version_no) FROM worksheet_versions WHERE worksheet_id = $1",
    )
    .bind(ws.id)
    .fetch_one(&mut *tx)
    .await?;
    if alive.is_none() {
        return fail(run::MSG_WORKSHEET_GONE);
    }
    if current != Some(base_version_no) {
        return fail(MSG_CHANGED_MEANWHILE);
    }
    if !text_changed {
        tx.commit().await?;
        return Ok(Ok(None));
    }
    let changed = tools::changed_block_ids(&work.original, &work.content);
    let mut block_ids: Vec<String> = work
        .content
        .blocks
        .iter()
        .filter(|b| changed.contains(&b.id))
        .map(|b| b.id.clone())
        .collect();
    block_ids.sort();
    let source = ws_store::VersionSource::PrepTurn {
        turn_id,
        interaction_id,
        block_ids: block_ids.clone(),
        tool_chat: Some(true),
    };
    let saved = ws_store::insert_version(&mut tx, ws.id, &work.content, &source).await?;
    let mut undo_blocks = Vec::new();
    for b in work
        .content
        .blocks
        .iter()
        .filter(|b| changed.contains(&b.id))
    {
        let before = work.original.block(&b.id).cloned();
        let history_id = match &before {
            Some(prev) => Some(
                sqlx::query_scalar::<_, i64>(
                    "INSERT INTO worksheet_block_history
                       (worksheet_id, block_id, block, interaction_id, version_no, after_block)
                     VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
                )
                .bind(ws.id)
                .bind(&b.id)
                .bind(sqlx::types::Json(prev))
                .bind(interaction_id)
                .bind(saved.version_no)
                .bind(sqlx::types::Json(b))
                .fetch_one(&mut *tx)
                .await?,
            ),
            None => None,
        };
        undo_blocks.push(UndoBlock {
            id: b.id.clone(),
            before,
            after: b.clone(),
            history_id,
        });
    }
    let ids = |c: &Content| c.blocks.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    let common = |a: &Content, b: &Content| {
        ids(a)
            .into_iter()
            .filter(|id| b.block(id).is_some())
            .collect::<Vec<_>>()
    };
    let undo = UndoRecord {
        worksheet_id: ws.id,
        version_no: saved.version_no,
        order_before: ids(&work.original),
        order_after: ids(&work.content),
        moved: common(&work.original, &work.content) != common(&work.content, &work.original),
        blocks: undo_blocks,
    };
    sqlx::query("UPDATE prep_turns SET chat_undo = $2 WHERE id = $1")
        .bind(turn_id)
        .bind(json!(undo))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Ok(Some(saved.version_no)))
}

// ---------------------------------------------------------------- undo

/// Why the turn cannot be taken back as a whole now, if it cannot: a block it changed was
/// changed again (or is gone), or the order it set was set again.
fn undo_conflict(
    content: &Content,
    undo: &UndoRecord,
    names: &dyn Fn(&str) -> String,
) -> Option<String> {
    for b in &undo.blocks {
        match content.block(&b.id) {
            Some(now) if *now == b.after => {}
            Some(_) => {
                return Some(format!(
                    "{}在這一輪之後又改過了，所以不能整輪復原。可以到那一區單獨復原。",
                    names(&b.id)
                ))
            }
            None => {
                return Some(format!(
                    "{}已經不在學習單上了，所以不能整輪復原。",
                    names(&b.id)
                ))
            }
        }
    }
    if undo.moved {
        let current: Vec<&str> = content
            .blocks
            .iter()
            .map(|b| b.id.as_str())
            .filter(|id| undo.order_after.iter().any(|x| x == id))
            .collect();
        let left: Vec<&str> = undo
            .order_after
            .iter()
            .map(String::as_str)
            .filter(|id| content.block(id).is_some())
            .collect();
        if current != left {
            return Some("區塊的順序在這一輪之後又調整過，所以不能整輪復原。".to_string());
        }
    }
    None
}

/// Whether the turn's changes can still be taken back as a whole (`result.undoable`).
pub fn still_undoable(content: &Content, record: &Value) -> bool {
    match serde_json::from_value::<UndoRecord>(record.clone()) {
        Ok(u) => undo_conflict(content, &u, &|id| id.to_string()).is_none(),
        Err(_) => false,
    }
}

/// `POST /api/prep-sessions/:id/turns/:turn_id/undo`: puts every block the turn changed back as
/// it was, as one new version (`cause = "undo"`). 409 (with a reason) when a block was changed
/// since or nothing is left to undo. Pictures that were drawn stay (they can be switched back
/// in the picture's history).
pub async fn undo(
    state: &AppState,
    teacher_id: i64,
    session_id: i64,
    turn_id: i64,
) -> AppResult<()> {
    let db = &state.db;
    store::owned(db, session_id, teacher_id).await?;
    let turn = store::turn_of(db, session_id, turn_id).await?;
    if turn.kind != super::TurnKind::Chat {
        return Err(AppError::bad_request(
            "這一輪不是對話，沒有可以復原的修改。",
        ));
    }
    let record: Option<UndoRecord> = turn
        .chat_undo
        .clone()
        .and_then(|v| serde_json::from_value(v).ok());
    let undoable = turn
        .result
        .as_ref()
        .and_then(|r| r["undoable"].as_bool())
        .unwrap_or(false);
    let Some(undo) = record.filter(|_| undoable && turn.status == super::STATUS_DONE) else {
        return Err(AppError::Conflict(MSG_NO_UNDO.to_string()));
    };
    let ws = match ws_store::owned(db, undo.worksheet_id, teacher_id).await {
        Ok(w) => w,
        Err(AppError::NotFound(_)) => {
            return Err(AppError::Conflict(
                "這份學習單已經刪除了，沒辦法復原。".into(),
            ))
        }
        Err(e) => return Err(e),
    };
    ws_ai::ensure_not_running(state, ws.id, "復原").await?;
    let mut tx = db.begin().await?;
    let latest = ws_store::lock_latest(&mut tx, ws.id).await?;
    let mut content = latest.content.clone();
    let labels = revision::labels(&ws, &content);
    let names = |id: &str| -> String {
        match content.block(id) {
            Some(b) => revision::block_name(labels.get(id).map_or("", String::as_str), &b.title),
            None => "有一區".to_string(),
        }
    };
    if let Some(why) = undo_conflict(&content, &undo, &names) {
        return Err(AppError::Conflict(why));
    }
    for u in &undo.blocks {
        match &u.before {
            Some(before) => {
                if let Some(slot) = content.blocks.iter_mut().find(|b| b.id == u.id) {
                    *slot = before.clone();
                }
            }
            None => content.blocks.retain(|b| b.id != u.id),
        }
    }
    if undo.moved {
        let rank = |id: &str| {
            undo.order_before
                .iter()
                .position(|x| x == id)
                .unwrap_or(usize::MAX)
        };
        content.blocks.sort_by_key(|b| rank(&b.id));
    }
    content.normalise().map_err(AppError::bad_request)?;
    let source = ws_store::VersionSource::UndoTurn {
        turn_id,
        from_version_no: latest.version_no,
        undone_version_no: undo.version_no,
        block_ids: undo.blocks.iter().map(|b| b.id.clone()).collect(),
    };
    let saved = ws_store::insert_version(&mut tx, ws.id, &content, &source).await?;
    for u in &undo.blocks {
        if let Some(h) = u.history_id {
            ws_store::mark_undone(&mut *tx, h, saved.version_no).await?;
        }
    }
    sqlx::query(
        "UPDATE prep_turns
            SET result = jsonb_set(jsonb_set(result, '{undoable}', 'false'::jsonb),
                                   '{undone}', 'true'::jsonb)
          WHERE id = $1",
    )
    .bind(turn_id)
    .execute(&mut *tx)
    .await?;
    log_usage(
        &mut *tx,
        teacher_id,
        "prep_chat_undo",
        json!({ "turn_id": turn_id, "worksheet_id": ws.id, "version_no": saved.version_no,
                "undone_version_no": undo.version_no, "blocks": undo.blocks.len() }),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_shows_no_markdown_whether_it_is_json_or_plain_text() {
        let (answer, follow_ups) = parse_answer(
            r###"{"paragraphs": ["## 重點", "* 第一點"], "follow_ups": ["再問？", " "]}"###,
        );
        assert_eq!(answer, "重點\n\n・第一點");
        assert_eq!(follow_ups, ["再問？"]);
        let (answer, follow_ups) = parse_answer("# 標題\n\n**粗體**的文字");
        assert_eq!(answer, "標題\n\n粗體的文字");
        assert!(follow_ups.is_empty());
    }
}
