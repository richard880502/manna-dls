//! LLM provider abstraction.
//!
//! Every provider takes the same [`LlmRequest`] (rendered system/user text + JSON schema) and
//! returns parsed JSON plus the model version the provider reported. There is no automatic
//! fallback to another model: when the configured provider fails, AI is paused (spec §2, §5.2).

pub mod admin;
pub mod anthropic;
pub mod chat;
pub mod chat_completions;
pub mod daily_limit;
pub mod decisions;
pub(crate) mod execution;
pub mod fake;
pub mod guard;
pub mod interactions;
pub mod openai;
pub(crate) mod payload;
pub mod pipeline;
pub(crate) mod schema;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use crate::config::{AiProviderKind, Config};
use crate::text::clip_chars;

/// A picture sent with the user message (a screenshot or photo the teacher attached). Already
/// downscaled and re-encoded by the server; never logged (only its size is).
#[derive(Clone, PartialEq, Eq)]
pub struct LlmImage {
    /// `image/jpeg`.
    pub media_type: &'static str,
    pub data: bytes::Bytes,
}

impl std::fmt::Debug for LlmImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "LlmImage({}, {} bytes)",
            self.media_type,
            self.data.len()
        )
    }
}

impl LlmImage {
    /// `data:image/jpeg;base64,…` (OpenAI `image_url`).
    pub fn data_url(&self) -> String {
        use base64::Engine;
        format!(
            "data:{};base64,{}",
            self.media_type,
            base64::engine::general_purpose::STANDARD.encode(&self.data)
        )
    }
}

#[derive(Debug, Clone)]
pub struct LlmRequest {
    pub system: String,
    pub user: String,
    pub schema_name: &'static str,
    pub schema: Value,
    /// Structured copy of the task inputs. Only the fake provider reads it.
    pub fake_context: Value,
    /// 1 for the first call, 2 for the single regeneration.
    pub attempt: i32,
    /// Upper bound for the output. The OpenAI-compatible gateway hangs on a runaway output
    /// when none is set (docs/LLM_VALIDATION.md section 2); `None` keeps the provider's default.
    pub max_tokens: Option<u32>,
    /// OpenAI-compatible provider only. A retry must differ from the first request (the
    /// gateway caches identical ones), so the SOP stages raise it on the repair call.
    pub temperature: Option<f32>,
    /// Pictures that go with the user message (after its text). Empty for almost every call.
    /// The OpenAI-compatible provider sends them as `image_url` parts, Anthropic as `image`
    /// blocks; the fake provider records that they arrived.
    pub images: Vec<LlmImage>,
}

impl LlmRequest {
    /// A first attempt with no token limit, no temperature and no pictures; the setters below
    /// add what a call needs.
    pub fn new(
        system: impl Into<String>,
        user: impl Into<String>,
        schema_name: &'static str,
        schema: Value,
        fake_context: Value,
    ) -> Self {
        Self {
            system: system.into(),
            user: user.into(),
            schema_name,
            schema,
            fake_context,
            attempt: 1,
            max_tokens: None,
            temperature: None,
            images: Vec::new(),
        }
    }

    /// 1 for the first call, 2 for the single regeneration.
    pub fn attempt(mut self, attempt: i32) -> Self {
        self.attempt = attempt;
        self
    }

    pub fn max_tokens(mut self, max_tokens: u32) -> Self {
        self.max_tokens = Some(max_tokens);
        self
    }

    pub fn temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }

    pub fn images(mut self, images: Vec<LlmImage>) -> Self {
        self.images = images;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LlmResponse {
    pub json: Value,
    /// Model id echoed by the provider (`response.model`).
    pub model_version: String,
    pub usage: Option<Usage>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    /// `usage.input_tokens_details.cached_tokens`: the prompt tokens served from OpenAI's
    /// automatic prompt cache.
    pub cached_tokens: u64,
    /// `usage.output_tokens_details.reasoning_tokens` (already part of `completion_tokens`).
    pub reasoning_tokens: u64,
    /// How many times the guard repeated the call (429 or 5xx) before it ended.
    pub transport_retries: u64,
}

impl Usage {
    pub fn to_json(self) -> Value {
        let mut v = serde_json::json!({
            "prompt_tokens": self.prompt_tokens,
            "completion_tokens": self.completion_tokens,
            "cached_tokens": self.cached_tokens,
            "reasoning_tokens": self.reasoning_tokens,
        });
        if self.transport_retries > 0 {
            v["transport_retries"] = serde_json::json!(self.transport_retries);
        }
        v
    }
}

#[derive(Debug, Clone, thiserror::Error, PartialEq)]
pub enum ProviderError {
    #[error("AI provider timed out")]
    Timeout,
    /// The model declined (Anthropic `stop_reason: "refusal"`, OpenAI `refusal`/`content_filter`).
    #[error("model refused: {0}")]
    Refusal(String),
    /// The output ran to `max_tokens`. `partial` is what the model wrote until then, kept for
    /// diagnosis only (see [`Runaway`]); it is never parsed.
    #[error("output truncated at max_tokens")]
    MaxTokens { partial: String },
    #[error("rate_limited: {body}")]
    RateLimited {
        retry_after: Option<Duration>,
        body: String,
    },
    #[error("quota: {body}")]
    QuotaExceeded { body: String },
    #[error("overloaded: HTTP {status}: {body}")]
    Overloaded { status: u16, body: String },
    #[error("HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("network error: {0}")]
    Network(String),
    /// The response could not be read as the requested JSON.
    #[error("invalid output: {0}")]
    InvalidOutput(String),
    #[error("AI is disabled")]
    Disabled,
    /// Not sent: the teacher reached the day's limit of model calls ([`daily_limit`]). The
    /// `daily_limit:` prefix of the recorded error keeps these rows out of the count.
    #[error("daily_limit: the account reached today's limit of model calls")]
    DailyLimit,
}

impl ProviderError {
    pub(crate) fn from_reqwest(e: reqwest::Error) -> Self {
        if e.is_timeout() {
            Self::Timeout
        } else {
            Self::Network(e.to_string())
        }
    }
}

/// Extract the server's suggested delay before consuming the response body.
pub(crate) fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    fn parse_reset(s: &str) -> Option<Duration> {
        if s.is_empty() {
            return None;
        }
        let mut total = 0.0;
        let mut number = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_ascii_digit() || c == '.' {
                number.push(c);
                continue;
            }
            let n: f64 = number.parse().ok()?;
            number.clear();
            let factor = match c {
                'm' if chars.peek() == Some(&'s') => {
                    chars.next();
                    0.001
                }
                'm' => 60.0,
                's' => 1.0,
                'h' => 3600.0,
                _ => return None,
            };
            total += n * factor;
        }
        if !number.is_empty() || !total.is_finite() || total < 0.0 || total > 86400.0 {
            return None;
        }
        Some(Duration::from_secs_f64(total))
    }
    let get = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if let Some(d) = get("retry-after-ms")
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_millis)
    {
        return Some(d);
    }
    if let Some(d) = get("retry-after")
        .and_then(|s| s.parse::<u64>().ok())
        .map(Duration::from_secs)
    {
        return Some(d);
    }
    ["x-ratelimit-reset-requests", "x-ratelimit-reset-tokens"]
        .iter()
        .filter_map(|name| get(name).and_then(parse_reset))
        .min()
}

pub(crate) fn http_error(status: u16, body: &str, retry_after: Option<Duration>) -> ProviderError {
    let value: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let body = clip_chars(body, 2000);
    match status {
        408 | 504 => ProviderError::Timeout,
        429 => {
            let quota = [
                value["error"]["code"].as_str(),
                value["error"]["type"].as_str(),
            ]
            .iter()
            .flatten()
            .any(|s| matches!(*s, "insufficient_quota" | "billing_hard_limit_reached"));
            if quota {
                ProviderError::QuotaExceeded { body }
            } else {
                ProviderError::RateLimited { retry_after, body }
            }
        }
        // 529: Anthropic's "overloaded".
        500 | 502 | 503 | 529 => ProviderError::Overloaded { status, body },
        // 402 Payment Required: the NCHC gateway's "budget used up" (#625).
        402 => ProviderError::QuotaExceeded { body },
        _ => ProviderError::Http { status, body },
    }
}

/// Posts `body` as JSON to `url` (with a bearer key and extra headers) and returns the body of a
/// 2xx answer. Any other status is classified with [`http_error`], with the provider's
/// `retry-after` hint, so the guard repeats and cools down the same way for every provider.
pub(crate) async fn post_json(
    http: &reqwest::Client,
    url: &str,
    bearer: Option<&str>,
    headers: &[(&str, &str)],
    body: &Value,
) -> Result<String, ProviderError> {
    let mut rb = http.post(url).json(body);
    if let Some(key) = bearer {
        rb = rb.bearer_auth(key);
    }
    for (name, value) in headers {
        rb = rb.header(*name, *value);
    }
    let resp = rb.send().await.map_err(ProviderError::from_reqwest)?;
    let status = resp.status().as_u16();
    let delay = retry_after(resp.headers());
    let text = resp.text().await.map_err(ProviderError::from_reqwest)?;
    if !(200..300).contains(&status) {
        return Err(http_error(status, &text, delay));
    }
    Ok(text)
}

/// The JSON a model wrote (structured output), without the NUL characters PostgreSQL refuses.
pub(crate) fn parse_json_output(text: &str) -> Result<Value, ProviderError> {
    let mut json: Value = serde_json::from_str(text.trim()).map_err(|e| {
        ProviderError::InvalidOutput(format!(
            "output is not valid JSON: {e}; raw: {}",
            clip_chars(text, 4000)
        ))
    })?;
    // A NUL character (`\u0000`) is valid JSON but PostgreSQL refuses it in JSONB and text, which
    // failed a whole worksheet run (gpt-5.6-sol, 2026-11-19). It never carries meaning: drop it.
    strip_nul(&mut json);
    Ok(json)
}

/// What a failed call means to the teacher (the rest of the errors read as "unavailable").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ErrorKind {
    #[default]
    Other,
    /// The account's quota is used up (cooldown in effect).
    Quota,
    /// Rate limits stayed after the guard's retries.
    Busy,
    /// The teacher reached the day's limit of model calls ([`daily_limit`]); nothing was sent.
    DailyLimit,
}

impl ErrorKind {
    pub fn of(error: &ProviderError) -> Self {
        match error {
            ProviderError::QuotaExceeded { .. } => Self::Quota,
            ProviderError::RateLimited { .. } => Self::Busy,
            ProviderError::DailyLimit => Self::DailyLimit,
            _ => Self::Other,
        }
    }

    /// The status string features keep next to their messages.
    pub fn status(self) -> &'static str {
        match self {
            Self::Quota => "quota",
            Self::Busy => "busy",
            Self::DailyLimit => "daily_limit",
            Self::Other => "error",
        }
    }

    /// The teacher-facing message, or `other` for the generic failure.
    pub fn message(self, other: &'static str) -> &'static str {
        match self {
            Self::Quota => pipeline::MSG_QUOTA,
            Self::Busy => pipeline::MSG_BUSY,
            Self::DailyLimit => pipeline::MSG_DAILY_LIMIT,
            Self::Other => other,
        }
    }
}

/// How an output that ran to `max_tokens` went wrong, for `ai_interactions`
/// (docs/LLM_VALIDATION.md section 2: gemma loops in whitespace or repeats one value).
#[derive(Debug, Clone, PartialEq)]
pub struct Runaway {
    /// `whitespace` (a run of blank characters it never left), `repetition` (the same text
    /// over and over at the end) or `long` (neither: the output was simply too long).
    pub kind: &'static str,
    /// Characters the model wrote.
    pub chars: usize,
    pub longest_whitespace: usize,
    /// The output with long whitespace runs collapsed; head and tail only.
    pub excerpt: String,
}

/// Key of the runaway excerpt in a stored `ai_interactions.output`. It may quote the material,
/// so deleting a material scrubs it like `evidence`.
pub const RUNAWAY_EXCERPT_KEY: &str = "runaway_excerpt";

/// A whitespace run at least this long is a runaway, not formatting.
const RUNAWAY_WHITESPACE: usize = 200;
/// Characters of the collapsed output kept at each end of the excerpt.
const RUNAWAY_EXCERPT: usize = 1500;

impl Runaway {
    pub fn of(partial: &str) -> Self {
        let mut collapsed = String::new();
        let mut longest = 0;
        let mut run = String::new();
        let flush = |run: &mut String, out: &mut String, longest: &mut usize| {
            let n = run.chars().count();
            *longest = (*longest).max(n);
            if n > 8 {
                out.push_str(&format!("⟨{n} whitespace⟩"));
            } else {
                out.push_str(run);
            }
            run.clear();
        };
        for c in partial.chars() {
            if c.is_whitespace() {
                run.push(c);
            } else {
                flush(&mut run, &mut collapsed, &mut longest);
                collapsed.push(c);
            }
        }
        flush(&mut run, &mut collapsed, &mut longest);
        let kind = if longest >= RUNAWAY_WHITESPACE {
            "whitespace"
        } else if repeats_at_end(&collapsed) {
            "repetition"
        } else {
            "long"
        };
        let n = collapsed.chars().count();
        let excerpt = if n <= 2 * RUNAWAY_EXCERPT {
            collapsed
        } else {
            let head: String = collapsed.chars().take(RUNAWAY_EXCERPT).collect();
            let tail: String = collapsed.chars().skip(n - RUNAWAY_EXCERPT).collect();
            format!("{head} …[{} chars]… {tail}", n - 2 * RUNAWAY_EXCERPT)
        };
        Self {
            kind,
            chars: partial.chars().count(),
            longest_whitespace: longest,
            excerpt,
        }
    }

    /// One line for `check_results`.
    pub fn summary(&self) -> String {
        format!(
            "output ran to max_tokens: {} runaway ({} chars, longest whitespace run {})",
            self.kind, self.chars, self.longest_whitespace
        )
    }
}

/// True when the last 40 characters occur at least three times in the last 3000.
fn repeats_at_end(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 120 {
        return false;
    }
    let window: String = chars[chars.len() - 40..].iter().collect();
    let recent: String = chars[chars.len().saturating_sub(3000)..].iter().collect();
    recent.matches(window.as_str()).count() >= 3
}

/// Drops NUL characters from every string (and key) of a model's output: PostgreSQL refuses them
/// in JSONB and text, and they never carry meaning.
pub fn strip_nul(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::String(s) if s.contains('\0') => s.retain(|c| c != '\0'),
        Value::Array(items) => items.iter_mut().for_each(strip_nul),
        Value::Object(map) => {
            if map.keys().any(|k| k.contains('\0')) {
                let entries: Vec<_> = std::mem::take(map).into_iter().collect();
                for (k, v) in entries {
                    map.insert(k.replace('\0', ""), v);
                }
            }
            map.values_mut().for_each(strip_nul);
        }
        _ => {}
    }
}

/// How long a prep turn's pinned settings are kept when nothing forgets them (a turn and its
/// background steps finish long before this).
const TURN_PIN_TTL: Duration = Duration::from_secs(12 * 60 * 60);

tokio::task_local! {
    /// The settings a background job runs with (see [`AiClient::pinned`]).
    static PINNED: ActiveAi;
}

/// The text model's settings: what the PI may switch (`app_settings.ai_text_model`), what the
/// environment (`AI_PROVIDER`, `AI_MODEL`, `AI_EFFORT`, `AI_TIMEOUT_SECS`) provides by default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiSettings {
    pub kind: AiProviderKind,
    pub model: String,
    /// OpenAI: one of VALID_EFFORTS. OpenAI-compatible: one of COMPAT_EFFORTS ("default" sends
    /// nothing, #626).
    pub effort: String,
    pub timeout_secs: u64,
    /// An OpenAI-compatible reasoning model: its thinking counts in `max_tokens`, so every call
    /// gets [`openai::REASONING_ROOM`] on top. Always false for the other providers (OpenAI's own
    /// API gets its room from the effort).
    pub thinking: bool,
    /// A 模型盲測 model (#615): kept on a queued job so that the job's judge and side calls still
    /// go back to the platform's model ([`AiClient::outside_comparison`]). Never set on the PI's
    /// own settings.
    pub compared: bool,
}

impl AiSettings {
    pub fn from_config(cfg: &Config) -> Self {
        Self {
            kind: cfg.ai_provider,
            model: cfg.ai_model.clone(),
            // AI_EFFORT is OpenAI's; an NCHC model starts at its own default (#626).
            effort: if cfg.ai_provider == AiProviderKind::OpenAiCompatible {
                "default".to_string()
            } else {
                cfg.ai_effort.clone()
            },
            timeout_secs: cfg.ai_timeout_secs,
            thinking: admin::thinks_by_default(cfg.ai_provider, &cfg.ai_model),
            compared: false,
        }
    }

    /// `{provider, model, effort, timeout_secs, thinking}`, the shape stored in `app_settings`,
    /// shown on the admin page and written to `usage_logs`; a queued job of a 模型盲測 model also
    /// has `compared: true`.
    pub fn to_json(&self) -> Value {
        let mut v = serde_json::json!({
            "provider": self.kind.as_str(),
            "model": self.model,
            "effort": self.effort,
            "timeout_secs": self.timeout_secs,
            "thinking": self.thinking,
        });
        if self.compared {
            v["compared"] = Value::Bool(true);
        }
        v
    }

    /// Reads [`AiSettings::to_json`] back (a queued job's settings). `thinking` may be absent
    /// (a value written before #613): false. `None` when a field is missing or the provider is
    /// unknown. Not checked against what the PI may pick: a job keeps what it was queued with.
    pub fn from_json(v: &Value) -> Option<AiSettings> {
        Some(AiSettings {
            kind: AiProviderKind::parse(v["provider"].as_str()?)?,
            model: v["model"].as_str()?.to_string(),
            effort: v["effort"].as_str()?.to_string(),
            timeout_secs: v["timeout_secs"].as_u64()?,
            thinking: v["thinking"].as_bool().unwrap_or(false),
            compared: v["compared"].as_bool().unwrap_or(false),
        })
    }
}

/// Where the active settings come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiSource {
    /// The environment variables.
    Env,
    /// The PI's choice in 後台管理.
    Admin,
}

impl AiSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Env => "env",
            Self::Admin => "admin",
        }
    }
}

/// Credentials and addresses of the providers, fixed at startup (they come from the environment
/// only; the PI switches provider and model, never keys).
struct Endpoints {
    anthropic_api_key: Option<String>,
    openai_base_url: Option<String>,
    openai_api_key: Option<String>,
    /// `OPENAI_API_KEY`, for the `openai` provider.
    openai_platform_key: Option<String>,
    /// [`openai::OPENAI_BASE_URL`] (a stand-in in tests).
    openai_platform_url: String,
}

/// The quota a call counts against: OpenAI's own API is one account for every model (its
/// quota error stops them all); every other model has its own (an NCHC model that runs out
/// does not stop the others).
pub fn guard_key(kind: AiProviderKind, model: &str) -> String {
    match kind {
        AiProviderKind::OpenAi => "openai".to_string(),
        other => format!("{}:{}", other.as_str(), model),
    }
}

/// The text model client. The provider, model, effort and timeout can be switched while the
/// server runs ([`AiClient::set_active`], used by the PI's admin page); every AI call takes ONE
/// [`ActiveAi`] snapshot with [`AiClient::active`] and uses it for the request, the timeout and
/// what it records in `ai_interactions`, so a call never mixes settings and a call in flight
/// finishes with what it started with.
///
/// The switch lives in the memory of this process. Only one API instance runs; with several,
/// each would have to reload `app_settings` after a change.
pub struct AiClient {
    fakes: fake::Script,
    active: std::sync::RwLock<(Arc<AiSettings>, AiSource)>,
    env_default: AiSettings,
    /// The longest call timeout in effect since the process started, for the stale-job checks
    /// (a job started under a long timeout must not look stale after the PI shortens it).
    longest_timeout_secs: AtomicU64,
    /// Settings remembered per prep turn (see [`AiClient::remember_turn`]).
    turn_pins: std::sync::Mutex<std::collections::HashMap<i64, (std::time::Instant, ActiveAi)>>,
    /// Serialises the PI's changes (test call, save, activate).
    pub(crate) change_lock: tokio::sync::Mutex<()>,
    http: reqwest::Client,
    endpoints: Arc<Endpoints>,
    /// One guard per quota ([`guard_key`]): a model whose quota ran out cools down alone.
    guards: std::sync::Mutex<std::collections::HashMap<String, Arc<guard::Guard>>>,
    rate_limit_retries: u32,
    quota_cooldown: Duration,
    /// Where the guards write their `ai_quota_exhausted` event (set once at startup).
    events: std::sync::OnceLock<sqlx::PgPool>,
    fake_latency: Duration,
}

/// One consistent view of the active settings, taken at the start of a call.
#[derive(Clone)]
pub struct ActiveAi {
    fakes: fake::Script,
    pub kind: AiProviderKind,
    pub model: String,
    pub effort: String,
    /// Whether the model thinks before answering (an OpenAI-compatible reasoning model); its
    /// thinking counts in `max_tokens`, so calls get [`openai::REASONING_ROOM`] on top.
    pub thinking: bool,
    /// A model of a 模型盲測 round: judge and side calls inside it use the platform's model, see
    /// [`AiClient::outside_comparison`].
    pub compared: bool,
    pub timeout: Duration,
    http: reqwest::Client,
    endpoints: Arc<Endpoints>,
    guard: Arc<guard::Guard>,
    fake_latency: Duration,
}

impl AiClient {
    pub fn with_fakes(mut self, script: fake::Script) -> Self {
        self.fakes = script;
        self
    }

    pub fn from_config(cfg: &Config) -> Self {
        // No overall `timeout` here: it differs per call (the snapshot's) and is enforced in
        // `ActiveAi::complete`.
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("reqwest client");
        let env_default = AiSettings::from_config(cfg);
        Self {
            active: std::sync::RwLock::new((Arc::new(env_default.clone()), AiSource::Env)),
            longest_timeout_secs: AtomicU64::new(env_default.timeout_secs),
            turn_pins: std::sync::Mutex::default(),
            env_default,
            fakes: fake::Script::NONE,
            change_lock: tokio::sync::Mutex::new(()),
            http,
            fake_latency: Duration::from_millis(cfg.fake_latency_ms),
            guards: std::sync::Mutex::default(),
            rate_limit_retries: cfg.ai_rate_limit_retries,
            quota_cooldown: Duration::from_secs(cfg.ai_quota_cooldown_secs),
            events: std::sync::OnceLock::new(),
            endpoints: Arc::new(Endpoints {
                anthropic_api_key: cfg.anthropic_api_key.clone(),
                openai_base_url: cfg.openai_compat_base_url.clone(),
                openai_api_key: cfg.openai_compat_api_key.clone(),
                openai_platform_key: cfg.openai_api_key.clone(),
                openai_platform_url: cfg.openai_base_url.clone(),
            }),
        }
    }

    /// The guard of this quota, created on first use (see [`guard_key`]).
    fn guard_for(&self, kind: AiProviderKind, model: &str) -> Arc<guard::Guard> {
        let key = guard_key(kind, model);
        let mut guards = self.guards.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(g) = guards.get(&key) {
            return g.clone();
        }
        let g = Arc::new(
            guard::Guard::new(self.rate_limit_retries, self.quota_cooldown).named(key.clone()),
        );
        if let Some(db) = self.events.get() {
            g.attach_db(db.clone());
        }
        guards.insert(key, g.clone());
        g
    }

    fn snapshot_of(&self, s: &AiSettings) -> ActiveAi {
        ActiveAi {
            fakes: self.fakes,
            kind: s.kind,
            model: s.model.clone(),
            effort: s.effort.clone(),
            thinking: s.thinking,
            compared: s.compared,
            timeout: Duration::from_secs(s.timeout_secs),
            http: self.http.clone(),
            endpoints: self.endpoints.clone(),
            guard: self.guard_for(s.kind, &s.model),
            fake_latency: self.fake_latency,
        }
    }

    /// A client for these settings, with that model's shared guard: what a queued job runs with
    /// (its own settings, not the ones in force now), unlike [`AiClient::with_settings`].
    pub fn snapshot(&self, s: &AiSettings) -> ActiveAi {
        self.snapshot_of(s)
    }

    /// The client of a 模型盲測 model (#615): [`AiClient::snapshot`] marked as compared, so that judge and side calls
    /// inside it go back to the platform's model ([`AiClient::outside_comparison`]).
    pub fn compared(&self, s: &AiSettings) -> ActiveAi {
        let mut snapshot = self.snapshot_of(s);
        snapshot.compared = true;
        snapshot
    }

    /// The client of a call that never uses a compared model: the SIOP 自我檢核 and the Bloom 層次 judge (so every model
    /// is checked by the same judge) and memory detection. Inside a compared pin: the platform's settings in force now;
    /// otherwise exactly [`AiClient::active`] (nothing changes outside a comparison).
    pub fn outside_comparison(&self) -> ActiveAi {
        let current = self.active();
        if !current.compared {
            return current;
        }
        let guard = self.active.read().unwrap_or_else(|e| e.into_inner());
        self.snapshot_of(&guard.0)
    }

    /// The settings in force right now, or the job's when called inside [`AiClient::pinned`].
    /// Take it ONCE per AI call and use it for everything about that call, including what is
    /// recorded.
    pub fn active(&self) -> ActiveAi {
        if let Ok(pinned) = PINNED.try_with(|a| a.clone()) {
            return pinned;
        }
        let guard = self.active.read().unwrap_or_else(|e| e.into_inner());
        self.snapshot_of(&guard.0)
    }

    /// Pins the settings for a whole background job: every [`AiClient::active`] inside `fut`
    /// returns the settings in force NOW (when this is called, i.e. when the job is started),
    /// whatever the PI switches meanwhile. Inside an already pinned scope the outer pin is
    /// kept, so a job that starts another job passes its model on.
    ///
    /// Task-locals do not cross `tokio::spawn`: wrap the future handed to every `spawn` that
    /// leads to text-model calls.
    pub fn pinned<F: std::future::Future>(
        &self,
        fut: F,
    ) -> impl std::future::Future<Output = F::Output> {
        PINNED.scope(self.active(), fut)
    }

    /// Remembers the settings a prep turn starts with. A turn's work is several jobs, some
    /// started later by a poll of the page (the SIOP self-check after its worksheet): they all
    /// run with this pin, so the turn never mixes models. In memory of this process, like the
    /// switch itself.
    pub fn remember_turn(&self, turn_id: i64) {
        let pin = self.active();
        let mut pins = self.turn_pins.lock().unwrap_or_else(|e| e.into_inner());
        // A turn that ends without a self-check is never forgotten explicitly: drop pins far
        // older than any turn can run, never the ones of turns that may still be running.
        let now = std::time::Instant::now();
        pins.retain(|_, (at, _)| now.duration_since(*at) < TURN_PIN_TTL);
        pins.insert(turn_id, (now, pin));
    }

    pub fn has_turn_pin(&self, turn_id: i64) -> bool {
        self.turn_pins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&turn_id)
    }

    pub fn forget_turn(&self, turn_id: i64) {
        self.turn_pins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&turn_id);
    }

    fn turn_pin(&self, turn_id: i64) -> ActiveAi {
        let found = self
            .turn_pins
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&turn_id)
            .map(|(_, pin)| pin.clone());
        found.unwrap_or_else(|| self.active())
    }

    /// Like [`AiClient::pinned`], with the settings the turn started with.
    pub fn pinned_turn<F: std::future::Future>(
        &self,
        turn_id: i64,
        fut: F,
    ) -> impl std::future::Future<Output = F::Output> {
        PINNED.scope(self.turn_pin(turn_id), fut)
    }

    /// Runs `f` (which starts a job with [`AiClient::pinned`]) with the turn's settings.
    pub fn in_turn<R>(&self, turn_id: i64, f: impl FnOnce() -> R) -> R {
        PINNED.sync_scope(self.turn_pin(turn_id), f)
    }

    /// A client for settings that are not active (the admin test call).
    pub fn with_settings(&self, settings: &AiSettings) -> ActiveAi {
        let mut snapshot = self.snapshot_of(settings);
        // A test of replacement credentials must be allowed during the active cooldown.
        snapshot.guard = Arc::new(guard::Guard::new(0, Duration::from_secs(600)));
        snapshot
    }

    /// Lets every guard write its quota event; called once at startup.
    pub fn attach_db(&self, db: sqlx::PgPool) {
        let _ = self.events.set(db.clone());
        let guards = self.guards.lock().unwrap_or_else(|e| e.into_inner());
        for g in guards.values() {
            g.attach_db(db.clone());
        }
    }

    pub fn clear_quota_cooldown(&self) {
        let guards = self.guards.lock().unwrap_or_else(|e| e.into_inner());
        for g in guards.values() {
            g.clear();
        }
    }

    /// Clears only the cooldown of this quota (the PI's test call just succeeded with it).
    pub fn clear_quota_cooldown_of(&self, kind: AiProviderKind, model: &str) {
        let key = guard_key(kind, model);
        let guards = self.guards.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(g) = guards.get(&key) {
            g.clear();
        }
    }

    /// Seconds (rounded up) until calls are sent again after a quota error; `None` when not
    /// blocked. The longest remaining cooldown of any guard.
    pub fn quota_blocked_secs(&self) -> Option<u64> {
        let guards = self.guards.lock().unwrap_or_else(|e| e.into_inner());
        guards
            .values()
            .filter_map(|g| g.blocked_until())
            .max()
            .map(Self::secs_left)
    }

    /// Every quota that is cooling down now: `(guard_key, seconds left rounded up)`, longest first.
    pub fn quota_blocked(&self) -> Vec<(String, u64)> {
        let guards = self.guards.lock().unwrap_or_else(|e| e.into_inner());
        let mut blocked: Vec<(String, u64)> = guards
            .iter()
            .filter_map(|(key, g)| g.blocked_until().map(|t| (key.clone(), Self::secs_left(t))))
            .collect();
        blocked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        blocked
    }

    /// Seconds left until `t`, rounded up.
    fn secs_left(t: tokio::time::Instant) -> u64 {
        let left = t.saturating_duration_since(tokio::time::Instant::now());
        left.as_secs() + u64::from(left.subsec_nanos() > 0)
    }

    pub fn active_settings(&self) -> (AiSettings, AiSource) {
        let guard = self.active.read().unwrap_or_else(|e| e.into_inner());
        ((*guard.0).clone(), guard.1)
    }

    pub fn env_default(&self) -> &AiSettings {
        &self.env_default
    }

    /// Makes `settings` the ones every new call uses (calls in flight keep theirs).
    pub fn set_active(&self, settings: AiSettings, source: AiSource) {
        self.longest_timeout_secs
            .fetch_max(settings.timeout_secs, Ordering::Relaxed);
        *self.active.write().unwrap_or_else(|e| e.into_inner()) = (Arc::new(settings), source);
    }

    /// The longest timeout used since startup: the basis of the stale-job thresholds.
    pub fn longest_timeout_secs(&self) -> u64 {
        self.longest_timeout_secs.load(Ordering::Relaxed)
    }

    pub fn enabled(&self) -> bool {
        self.active().enabled()
    }

    /// Whether the environment holds what `kind` needs (a key or an address), i.e. whether the
    /// PI may pick it.
    pub fn provider_configured(&self, kind: AiProviderKind) -> bool {
        match kind {
            AiProviderKind::OpenAi => self.endpoints.openai_platform_key.is_some(),
            AiProviderKind::OpenAiCompatible => self.endpoints.openai_base_url.is_some(),
            _ => false,
        }
    }
}

impl ActiveAi {
    /// Runs `fut` with these settings pinned (see [`AiClient::pinned`]); for a snapshot taken
    /// earlier and carried into a spawned task.
    pub fn scope<F: std::future::Future>(
        self,
        fut: F,
    ) -> impl std::future::Future<Output = F::Output> {
        PINNED.scope(self, fut)
    }

    pub fn enabled(&self) -> bool {
        self.kind != AiProviderKind::None
    }

    pub fn provider_name(&self) -> &'static str {
        self.kind.as_str()
    }

    /// Where a chat completions body for this snapshot goes, for a caller that writes its own
    /// body (the Graphiti forwarder): OpenAI's own API, whose reasoning models take the effort,
    /// or the OpenAI-compatible server. `None` for the other providers, or when the server is not
    /// set.
    pub fn chat_completions_target(&self) -> Option<ChatCompletionsTarget<'_>> {
        let e = &self.endpoints;
        match self.kind {
            AiProviderKind::OpenAi => Some(ChatCompletionsTarget {
                base_url: &e.openai_platform_url,
                api_key: e.openai_platform_key.as_deref(),
                reasoning: Some(&self.effort),
                thinking: openai::Thinking::default(),
            }),
            AiProviderKind::OpenAiCompatible => {
                e.openai_base_url
                    .as_deref()
                    .map(|base_url| ChatCompletionsTarget {
                        base_url,
                        api_key: e.openai_api_key.as_deref(),
                        reasoning: None,
                        thinking: self.compat_thinking(),
                    })
            }
            _ => None,
        }
    }

    /// What an OpenAI-compatible model is told about thinking: the 「推理型模型」 room and the
    /// thinking level (#626).
    pub fn compat_thinking(&self) -> openai::Thinking {
        openai::Thinking {
            room: self.thinking,
            effort: openai::compat_effort(&self.effort),
        }
    }

    /// The fake provider's configured latency (`FAKE_LATENCY_MS`): a call stays in flight that
    /// long. The markers that slow a single call (`FAKE_SLOW`, `FAKE_PACED`) are read by
    /// [`execution::call_recorded`].
    async fn fake_delay(&self) {
        if !self.fake_latency.is_zero() {
            tokio::time::sleep(self.fake_latency).await;
        }
    }

    /// One call to the provider of this snapshot, bounded by its timeout. Never retries on
    /// another model. The guard's repeats are stored in the response's `usage`.
    pub async fn complete(&self, req: &LlmRequest) -> Result<LlmResponse, ProviderError> {
        with_retries(self.complete_counted(req).await)
    }

    /// [`ActiveAi::complete`], also returning how many times the guard repeated the call (so a
    /// failed call can record it too).
    pub async fn complete_counted(
        &self,
        req: &LlmRequest,
    ) -> (Result<LlmResponse, ProviderError>, u32) {
        let e = &self.endpoints;
        self.guard
            .run_counted(self.timeout, || async {
                match self.kind {
                    AiProviderKind::None => Err(ProviderError::Disabled),
                    AiProviderKind::Fake => {
                        self.fake_delay().await;
                        fake::complete(req, &self.model, &self.fakes)
                    }
                    AiProviderKind::Anthropic => {
                        let key = e.anthropic_api_key.as_deref().unwrap_or_default();
                        anthropic::call(&self.http, key, &self.model, &self.effort, req).await
                    }
                    AiProviderKind::OpenAiCompatible => {
                        let base = e.openai_base_url.as_deref().unwrap_or_default();
                        openai::call(
                            &self.http,
                            base,
                            e.openai_api_key.as_deref(),
                            &self.model,
                            None,
                            self.compat_thinking(),
                            req,
                        )
                        .await
                    }
                    AiProviderKind::OpenAi => {
                        openai::call(
                            &self.http,
                            &e.openai_platform_url,
                            e.openai_platform_key.as_deref(),
                            &self.model,
                            Some(&self.effort),
                            openai::Thinking::default(),
                            req,
                        )
                        .await
                    }
                }
            })
            .await
    }
}

/// See [`ActiveAi::chat_completions_target`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatCompletionsTarget<'a> {
    /// The base URL (`…/v1`) the `chat/completions` path is added to.
    pub base_url: &'a str,
    pub api_key: Option<&'a str>,
    /// The reasoning effort of OpenAI's own API (`None`: an OpenAI-compatible server).
    pub reasoning: Option<&'a str>,
    /// What an OpenAI-compatible model is told about thinking; `Thinking::default()` for OpenAI's
    /// own API, whose room comes from the effort.
    pub thinking: openai::Thinking,
}

/// A response that reports token usage, so the guard's repeats can be added to it.
trait CountsUsage {
    fn usage_mut(&mut self) -> &mut Option<Usage>;
}

impl CountsUsage for LlmResponse {
    fn usage_mut(&mut self) -> &mut Option<Usage> {
        &mut self.usage
    }
}

impl CountsUsage for chat::ChatResponse {
    fn usage_mut(&mut self) -> &mut Option<Usage> {
        &mut self.usage
    }
}

/// Stores how many times the guard repeated a call that ended well in its `usage`.
fn with_retries<R: CountsUsage>(
    (result, retries): (Result<R, ProviderError>, u32),
) -> Result<R, ProviderError> {
    result.map(|mut resp| {
        if retries > 0 {
            resp.usage_mut()
                .get_or_insert_with(Default::default)
                .transport_retries = u64::from(retries);
        }
        resp
    })
}

impl ActiveAi {
    /// One call with tools (the prep chat) on OpenAI's Responses API (`POST /v1/responses`,
    /// [`chat::call`]) or, for an OpenAI-compatible server (NCHC), on chat completions
    /// ([`chat_completions::call`]), bounded by the snapshot's timeout and guarded like every
    /// other call (429 retries, quota cooldown). Only those two providers and the fake provider
    /// support it; the others answer with an error. The fake goes through the same request and
    /// response shapes ([`fake::chat_call`]).
    pub async fn complete_chat(
        &self,
        req: &chat::ChatRequest,
    ) -> Result<chat::ChatResponse, ProviderError> {
        with_retries(self.complete_chat_counted(req).await)
    }

    /// [`ActiveAi::complete_chat`], also returning how many times the guard repeated the call (so
    /// a failed call can record it too).
    pub async fn complete_chat_counted(
        &self,
        req: &chat::ChatRequest,
    ) -> (Result<chat::ChatResponse, ProviderError>, u32) {
        self.guard
            .run_counted(self.timeout, || async {
                match self.kind {
                    AiProviderKind::None => Err(ProviderError::Disabled),
                    AiProviderKind::Fake => {
                        self.fake_delay().await;
                        fake::chat_call(&self.model, &self.effort, req, self.fakes.chat)
                    }
                    AiProviderKind::OpenAi => {
                        chat::call(
                            &self.http,
                            &self.endpoints.openai_platform_url,
                            self.endpoints.openai_platform_key.as_deref(),
                            &self.model,
                            &self.effort,
                            req,
                        )
                        .await
                    }
                    AiProviderKind::OpenAiCompatible => {
                        let base = self.endpoints.openai_base_url.as_deref().unwrap_or_default();
                        chat_completions::call(
                            &self.http,
                            base,
                            self.endpoints.openai_api_key.as_deref(),
                            &self.model,
                            self.compat_thinking(),
                            req,
                        )
                        .await
                    }
                    _ => Err(ProviderError::InvalidOutput(
                        "tool calling is only supported with the OpenAI and OpenAI-compatible providers".into(),
                    )),
                }
            })
            .await
    }

    /// The settings this client runs with, as they are stored on a queued job.
    pub fn settings(&self) -> AiSettings {
        AiSettings {
            kind: self.kind,
            model: self.model.clone(),
            effort: self.effort.clone(),
            timeout_secs: self.timeout.as_secs(),
            thinking: self.thinking,
            compared: self.compared,
        }
    }

    /// Whether the prep chat asks for its answer apart from the tools: on chat completions a strict
    /// `response_format` sent with tools makes the models skip the tools (#613), so the tool phase
    /// goes without it and one last call without tools asks for the answer in the schema.
    pub fn answers_apart(&self) -> bool {
        self.kind == AiProviderKind::OpenAiCompatible
    }

    /// What the research log keeps about a chat request (`input_snapshot.request`), by the API the
    /// call goes to.
    pub fn chat_request_record(&self, req: &chat::ChatRequest) -> Value {
        match self.kind {
            AiProviderKind::OpenAiCompatible => {
                chat_completions::request_record(self.compat_thinking(), req)
            }
            _ => chat::request_record(&self.effort, req),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_request_starts_as_a_first_attempt_without_limits() {
        let req = LlmRequest::new("s", "u", "x", Value::Null, Value::Null);
        assert_eq!(
            (req.attempt, req.max_tokens, req.temperature),
            (1, None, None)
        );
        assert!(req.images.is_empty());
        let req = req.attempt(2).max_tokens(300).temperature(0.6);
        assert_eq!(
            (req.attempt, req.max_tokens, req.temperature),
            (2, Some(300), Some(0.6))
        );
    }

    #[test]
    fn provider_error_classification_and_retry_headers() {
        use reqwest::header::{HeaderMap, HeaderValue};
        let mut h = HeaderMap::new();
        h.insert(
            "x-ratelimit-reset-requests",
            HeaderValue::from_static("6m0s"),
        );
        h.insert("x-ratelimit-reset-tokens", HeaderValue::from_static("20ms"));
        assert_eq!(retry_after(&h), Some(Duration::from_millis(20)));
        h.insert("retry-after", HeaderValue::from_static("2"));
        assert_eq!(retry_after(&h), Some(Duration::from_secs(2)));
        h.insert("retry-after-ms", HeaderValue::from_static("250"));
        assert_eq!(retry_after(&h), Some(Duration::from_millis(250)));
        assert!(matches!(
            http_error(429, r#"{"error":{"code":"insufficient_quota"}}"#, None),
            ProviderError::QuotaExceeded { .. }
        ));
        assert!(matches!(
            http_error(402, "{}", None),
            ProviderError::QuotaExceeded { .. }
        ));
        assert!(matches!(
            http_error(429, "{}", Some(Duration::from_secs(2))),
            ProviderError::RateLimited {
                retry_after: Some(_),
                ..
            }
        ));
        assert!(matches!(
            http_error(503, "busy", None),
            ProviderError::Overloaded { status: 503, .. }
        ));
        assert_eq!(http_error(504, "busy", None), ProviderError::Timeout);
    }

    fn settings(model: &str, timeout_secs: u64) -> AiSettings {
        AiSettings {
            kind: AiProviderKind::Fake,
            model: model.into(),
            effort: "low".into(),
            timeout_secs,
            thinking: false,
            compared: false,
        }
    }

    #[test]
    fn settings_read_back_what_was_written() {
        let s = settings("kimi-k3", 600);
        assert_eq!(AiSettings::from_json(&s.to_json()).as_ref(), Some(&s));
        // A value written before #613 has no `thinking`: it reads as false.
        let mut v = s.to_json();
        v.as_object_mut().unwrap().remove("thinking");
        assert_eq!(AiSettings::from_json(&v).as_ref(), Some(&s));
        // An unknown provider or a missing model is nothing.
        let mut bad = s.to_json();
        bad["provider"] = json!("nope");
        assert_eq!(AiSettings::from_json(&bad), None);
        let mut bad = s.to_json();
        bad.as_object_mut().unwrap().remove("model");
        assert_eq!(AiSettings::from_json(&bad), None);
    }

    #[test]
    fn a_snapshot_keeps_its_settings_when_the_active_ones_change() {
        let client = AiClient::from_config(&Config::for_tests("unused"));
        let before = client.active();
        assert_eq!(before.model, "fake-model");
        client.set_active(settings("next-model", 600), AiSource::Admin);
        // The call that started earlier is unchanged; the next one is the new settings.
        assert_eq!(before.model, "fake-model");
        assert_eq!(before.timeout, Duration::from_secs(5));
        let after = client.active();
        assert_eq!(after.model, "next-model");
        assert_eq!(after.timeout, Duration::from_secs(600));
        assert_eq!(client.active_settings().1, AiSource::Admin);
        // The stale-job checks keep the longest timeout they may have to cover.
        client.set_active(settings("short", 30), AiSource::Admin);
        assert_eq!(client.longest_timeout_secs(), 600);
        client.set_active(client.env_default().clone(), AiSource::Env);
        assert_eq!(client.active().model, "fake-model");
    }

    #[tokio::test]
    async fn a_pinned_scope_ignores_a_later_switch_and_nested_scopes_keep_the_outer_pin() {
        let client = AiClient::from_config(&Config::for_tests("unused"));
        let seen = client
            .pinned(async {
                client.set_active(settings("switched", 600), AiSource::Admin);
                let inside = client.active();
                // A nested job inherits the outer pin, not the switched settings.
                let nested = client.pinned(async { client.active().model }).await;
                (inside.model, nested)
            })
            .await;
        assert_eq!(seen, ("fake-model".to_string(), "fake-model".to_string()));
        // Outside the scope the switched settings apply.
        assert_eq!(client.active().model, "switched");
        // Pinned when called (the job is started), not when first polled.
        let later = client.pinned(async { client.active().model });
        client.set_active(settings("again", 60), AiSource::Admin);
        assert_eq!(later.await, "switched");
    }

    #[test]
    fn an_nchc_snapshot_tells_its_thinking_level() {
        let client = AiClient::from_config(&Config::for_tests("unused"));
        let s = AiSettings {
            kind: AiProviderKind::OpenAiCompatible,
            model: "gemma-4-31B-it".into(),
            effort: "low".into(),
            timeout_secs: 30,
            thinking: false,
            compared: false,
        };
        assert_eq!(
            client.snapshot(&s).compat_thinking(),
            openai::Thinking {
                room: false,
                effort: Some("low"),
            }
        );
        let plain = AiSettings {
            effort: "default".into(),
            ..s
        };
        assert_eq!(
            client.snapshot(&plain).compat_thinking(),
            openai::Thinking::default()
        );
    }

    #[test]
    fn only_configured_real_providers_are_selectable() {
        let mut cfg = Config::for_tests("unused");
        let client = AiClient::from_config(&cfg);
        for kind in [
            AiProviderKind::OpenAi,
            AiProviderKind::OpenAiCompatible,
            AiProviderKind::Anthropic,
            AiProviderKind::Fake,
            AiProviderKind::None,
        ] {
            assert!(!client.provider_configured(kind), "{kind:?}");
        }
        cfg.openai_api_key = Some("k".into());
        cfg.anthropic_api_key = Some("k".into());
        let client = AiClient::from_config(&cfg);
        assert!(client.provider_configured(AiProviderKind::OpenAi));
        assert!(!client.provider_configured(AiProviderKind::OpenAiCompatible));
        // A configured Anthropic key never makes it selectable.
        assert!(!client.provider_configured(AiProviderKind::Anthropic));
        assert!(admin::validate(&client, "anthropic", "m", None, None, 60).is_err());
        let ok =
            admin::validate(&client, "openai", " gpt-5.6-sol ", Some("high"), None, 60).unwrap();
        assert_eq!(
            (ok.model.as_str(), ok.effort.as_str()),
            ("gpt-5.6-sol", "high")
        );
        assert!(admin::validate(&client, "openai", "gpt-5.6-sol", Some("max"), None, 900).is_ok());
        assert!(admin::validate(&client, "openai", "gpt-5.6-sol", None, None, 30).is_ok());
        assert!(admin::validate(&client, "openai", "gpt-5.6-sol", None, None, 29).is_err());
    }

    /// The HTTP client has no overall timeout of its own: the snapshot's bounds the call.
    #[tokio::test]
    async fn the_call_timeout_comes_from_the_snapshot() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut cfg = Config::for_tests("unused");
        cfg.openai_compat_base_url = Some(format!("http://{}/v1", listener.local_addr().unwrap()));
        // A server that accepts and never answers.
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((sock, _)) = listener.accept().await {
                held.push(sock);
            }
        });
        let client = AiClient::from_config(&cfg);
        let snap = client.with_settings(&AiSettings {
            kind: AiProviderKind::OpenAiCompatible,
            model: "m".into(),
            effort: "low".into(),
            timeout_secs: 1,
            thinking: false,
            compared: false,
        });
        let req = LlmRequest::new(String::new(), String::new(), "t", Value::Null, Value::Null);
        let start = std::time::Instant::now();
        assert_eq!(snap.complete(&req).await, Err(ProviderError::Timeout));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn guard_key_is_one_per_openai_account_and_one_per_nchc_model() {
        assert_eq!(guard_key(AiProviderKind::OpenAi, "gpt-5.6-sol"), "openai");
        assert_eq!(guard_key(AiProviderKind::OpenAi, "gpt-4o"), "openai");
        assert_eq!(
            guard_key(AiProviderKind::OpenAiCompatible, "Kimi-K3"),
            "openai_compatible:Kimi-K3"
        );
        assert_eq!(
            guard_key(
                AiProviderKind::OpenAiCompatible,
                "Muse-Spark-Open-816B-A42B"
            ),
            "openai_compatible:Muse-Spark-Open-816B-A42B"
        );
    }

    #[tokio::test]
    async fn a_quota_cooldown_blocks_only_its_own_model() {
        let mut cfg = Config::for_tests("unused");
        cfg.ai_quota_cooldown_secs = 600;
        let client = AiClient::from_config(&cfg);
        let guard_a = client.guard_for(AiProviderKind::OpenAiCompatible, "a");
        let _ = guard_a
            .run(Duration::from_secs(5), || async {
                Err::<(), _>(ProviderError::QuotaExceeded {
                    body: String::new(),
                })
            })
            .await;
        let blocked = client.quota_blocked();
        assert_eq!(blocked.len(), 1);
        assert_eq!(blocked[0].0, "openai_compatible:a");
        assert!((1..=600).contains(&blocked[0].1));
        assert!(client.quota_blocked_secs().is_some());
        let guard_b = client.guard_for(AiProviderKind::OpenAiCompatible, "b");
        assert!(guard_b.blocked_until().is_none());
        client.clear_quota_cooldown_of(AiProviderKind::OpenAiCompatible, "a");
        assert!(client.quota_blocked().is_empty());
    }

    /// Every object node must close its properties and require all of them.
    fn assert_strict(v: &Value, path: &str) {
        match v {
            Value::Object(m) => {
                if m.get("type") == Some(&json!("object")) {
                    assert_eq!(m.get("additionalProperties"), Some(&json!(false)), "{path}");
                    let props: Vec<&String> = m["properties"].as_object().unwrap().keys().collect();
                    let req: Vec<&str> = m["required"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|r| r.as_str().unwrap())
                        .collect();
                    for p in props {
                        assert!(req.contains(&p.as_str()), "{path}.{p} not required");
                    }
                }
                for forbidden in ["minLength", "maxLength", "minimum", "maximum", "minItems"] {
                    assert!(!m.contains_key(forbidden), "{path} uses {forbidden}");
                }
                for (k, child) in m {
                    assert_strict(child, &format!("{path}.{k}"));
                }
            }
            Value::Array(a) => a.iter().for_each(|c| assert_strict(c, path)),
            _ => {}
        }
    }

    #[test]
    fn schemas_are_strict() {
        use crate::unit_core::assist::core_assist_schema;
        assert_strict(&core_assist_schema(), "core");
    }

    /// Every structured output the server asks for, with sample arguments for the schemas that
    /// depend on the request (ids, counts, formats), and every parameter list of the chat tools.
    fn all_schemas() -> Vec<(String, Value)> {
        use crate::worksheet::bloom as ws_bloom;
        use crate::worksheet::revise::Extras;
        use crate::worksheet::template::WsTemplateSupport;
        use crate::worksheet::{images, organizer, table, tiered, vocab_actions};
        let ids = vec!["p1".to_string(), "p2".to_string()];
        let id_refs = ["p1", "p2"];
        let formats = ["選擇題", "簡答題"];
        let support = vec![WsTemplateSupport {
            heading: "Sentence frames".into(),
            ..Default::default()
        }];
        use crate::prep::plan_part::{PartKind, PartRef};
        let part_plan =
            serde_json::from_value::<crate::prep::plan::ActivityPlan>(serde_json::json!({
                "title": "",
                "goals": [
                    { "zh": "學生能說出主旨", "curriculum_codes": [] },
                    { "zh": "學生能用 because 說明原因", "curriculum_codes": [] },
                ],
                "steps": [],
                "curriculum": [],
            }))
            .unwrap();
        let part_ref = |kind: PartKind| PartRef {
            part: kind,
            index: None,
        };
        let mut schemas: Vec<(String, Value)> = vec![
            (
                "core_assist",
                crate::unit_core::assist::core_assist_schema(),
            ),
            ("sop_analysis", crate::sop::schemas::analysis_schema()),
            ("sop_objectives", crate::sop::schemas::objectives_schema()),
            ("sop_goals", crate::sop::stages::goals_schema()),
            ("sop_english", crate::sop::stages::english_schema()),
            (
                "sop_text_english",
                crate::sop::stages::text_english_schema(),
            ),
            ("worksheet_tasks", crate::worksheet::schemas::tasks_schema()),
            (
                "worksheet_warmup",
                crate::worksheet::schemas::warmup_schema(),
            ),
            (
                "worksheet_scaffolds",
                crate::worksheet::schemas::scaffolds_schema(),
            ),
            ("worksheet_exit", crate::worksheet::schemas::exit_schema()),
            ("worksheet_table", table::schema()),
            ("worksheet_organizer", organizer::schema(false)),
            ("worksheet_organizer_tiered", organizer::schema(true)),
            (
                "worksheet_bloom_level",
                ws_bloom::level_schema(&formats, &ids, 3),
            ),
            ("worksheet_bloom_check", ws_bloom::check_schema(&ids)),
            (
                "worksheet_tiered_level",
                tiered::level_schema(&formats, &ids, 3),
            ),
            ("worksheet_vocab_gloss", vocab_actions::gloss_schema(&ids)),
            (
                "worksheet_vocab_replace",
                vocab_actions::replace_schema(&ids, &[]),
            ),
            ("worksheet_picture_slots", images::slots_schema(3)),
            (
                "worksheet_picture_actions",
                images::actions::schema(&ids, &ids, 3),
            ),
            (
                "worksheet_block_revise",
                crate::worksheet::revise::schema(
                    3,
                    5,
                    "p1",
                    &ids,
                    2,
                    &Extras {
                        scaffolds: 1,
                        kinds: vec!["steps".into()],
                        words: 2,
                        glosses: 2,
                    },
                ),
            ),
            (
                "template_outline",
                crate::worksheet::template::outline_schema(),
            ),
            (
                "template_details",
                crate::worksheet::template::details_schema(2),
            ),
            (
                "template_section_plain",
                crate::worksheet::template::section_out_schema(3, (false, false), &[]),
            ),
            (
                "template_section_rich",
                crate::worksheet::template::section_out_schema(3, (true, true), &support),
            ),
            (
                "objective_draft_content",
                crate::objectives::draft_schema(crate::objectives::Stage::Content),
            ),
            (
                "objective_draft_language",
                crate::objectives::draft_schema(crate::objectives::Stage::Language),
            ),
            ("objective_check", crate::objectives::check_schema(&ids)),
            (
                "memory_extraction",
                crate::memory::extraction::answer_schema(),
            ),
            (
                "prep_activity",
                crate::prep::activity_schema(&ids, &Default::default()),
            ),
            (
                "prep_activity_part_goals",
                crate::prep::plan::part_schema(&part_plan, part_ref(PartKind::Goals)),
            ),
            (
                "prep_activity_part_prepare",
                crate::prep::plan::part_schema(&part_plan, part_ref(PartKind::Prepare)),
            ),
            (
                "prep_activity_part_step",
                crate::prep::plan::part_schema(&part_plan, part_ref(PartKind::Step)),
            ),
            (
                "prep_activity_part_review",
                crate::prep::plan::part_schema(&part_plan, part_ref(PartKind::Review)),
            ),
            (
                "prep_activity_part",
                crate::prep::plan_ask::answer_schema(&part_plan, part_ref(PartKind::Review)),
            ),
            ("prep_ask", crate::prep::ask_schema()),
            ("prep_selfcheck", crate::prep::selfcheck::schema(&ids)),
            (
                "prep_draft_check",
                crate::prep::draft_review::check::schema(&id_refs, &["A".into(), "B".into()]),
            ),
        ]
        .into_iter()
        .map(|(n, v)| (n.to_string(), v))
        .collect();
        schemas.extend(
            crate::prep::chat::tools::specs()
                .into_iter()
                .map(|t| (format!("chat_tool_{}", t.name), t.parameters)),
        );
        schemas
    }

    fn check_order(path: &str, v: &Value, problems: &mut Vec<String>) {
        match v {
            Value::Object(o) => {
                if let (Some(Value::Object(props)), Some(Value::Array(required))) =
                    (o.get("properties"), o.get("required"))
                {
                    let keys: Vec<&str> = props.keys().map(String::as_str).collect();
                    let req: Vec<&str> = required.iter().filter_map(Value::as_str).collect();
                    if keys != req {
                        problems.push(format!("{path}: properties {keys:?} vs required {req:?}"));
                    }
                }
                for (k, x) in o {
                    check_order(&format!("{path}.{k}"), x, problems);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    check_order(&format!("{path}[{i}]"), x, problems);
                }
            }
            _ => {}
        }
    }

    /// The gateway's constrained decoding makes the model write properties in the order the
    /// schema lists them. Sorted alphabetically (serde_json without `preserve_order`), the tasks
    /// schema asked for `answer_en` before `prompt_en` and put `title_en` after `items`; the
    /// model then wanted to close the object early and, with only whitespace allowed, wrote
    /// whitespace until `max_tokens` (docs/llm-eval/worksheet-real). The schemas must reach the
    /// provider in the order they are written: the order of `required`.
    #[test]
    fn schemas_keep_their_written_property_order() {
        let mut problems = Vec::new();
        for (name, schema) in all_schemas() {
            check_order(&name, &schema, &mut problems);
            // And the serialised body keeps it too.
            let s = schema.to_string();
            let back: Value = serde_json::from_str(&s).unwrap();
            check_order(&format!("{name} (reparsed)"), &back, &mut problems);
        }
        assert!(problems.is_empty(), "{problems:#?}");
        let tasks = crate::worksheet::schemas::tasks_schema().to_string();
        let at = |k: &str| tasks.find(&format!("\"{k}\"")).unwrap();
        assert!(at("prompt_en") < at("answer_en"));
        assert!(at("title_en") < at("instructions_en"));
        assert!(at("instructions_en") < at("design_reason_zh"));
    }

    #[test]
    fn runaway_whitespace_is_named_and_collapsed() {
        let partial = format!(
            "{{\n  \"background_activities\": [{{\"student_tasks\": [\"討論／分享\"]{}",
            "    \n".repeat(2000)
        );
        let r = Runaway::of(&partial);
        assert_eq!(r.kind, "whitespace");
        assert_eq!(r.longest_whitespace, 10_000);
        assert!(r.excerpt.contains("⟨10000 whitespace⟩"), "{}", r.excerpt);
        assert!(r.excerpt.len() < 400);
        assert!(r.summary().contains("whitespace runaway"));
    }

    #[test]
    fn runaway_repetition_and_plain_long_output() {
        let looped = format!("{{\"student_tasks\": [{}", "\"理解內容\", ".repeat(800));
        let r = Runaway::of(&looped);
        assert_eq!(r.kind, "repetition");
        // Head and tail only.
        assert!(r.excerpt.contains("chars]…"));
        assert!(r.excerpt.chars().count() < 3 * RUNAWAY_EXCERPT);
        let long: String = (0..400).map(|i| format!("word{i} ")).collect();
        assert_eq!(Runaway::of(&long).kind, "long");
        assert_eq!(Runaway::of("").kind, "long");
    }
}
