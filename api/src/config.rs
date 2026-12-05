//! Runtime configuration from environment variables.

use std::path::PathBuf;

use crate::embedding::EmbeddingConfig;
use crate::google_login::GoogleConfig;
use crate::identity::IdentityKey;
use crate::materials::ocr::OcrConfig;
use crate::storage::StorageConfig;
use crate::worksheet::images::ImageConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiProviderKind {
    /// AI endpoints answer with status `disabled`.
    None,
    /// Deterministic offline provider for tests and CI.
    Fake,
    /// Anthropic Messages API. Overseas: demo environment only.
    Anthropic,
    /// OpenAI-compatible chat completions (the NCHC model).
    OpenAiCompatible,
    /// OpenAI's own API (`https://api.openai.com/v1`, `OPENAI_API_KEY`, the key the pictures
    /// already use), for GPT-5 and later: a reasoning effort from `AI_EFFORT`, room for the
    /// reasoning in the token limit, no temperature. Overseas: the PI accepted it (2026-11-19).
    OpenAi,
}

impl AiProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fake => "fake",
            Self::Anthropic => "anthropic",
            Self::OpenAiCompatible => "openai_compatible",
            Self::OpenAi => "openai",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "none" => Some(Self::None),
            "fake" => Some(Self::Fake),
            "anthropic" => Some(Self::Anthropic),
            "openai_compatible" | "openai-compatible" => Some(Self::OpenAiCompatible),
            "openai" => Some(Self::OpenAi),
            _ => None,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("environment variable {0} is required")]
    Missing(&'static str),
    #[error("environment variable {var} has an invalid value {value:?}: {reason}")]
    Invalid {
        var: &'static str,
        value: String,
        reason: &'static str,
    },
    #[error(
        "AI_PROVIDER=anthropic is refused because DEMO_MODE is not true. Anthropic is an overseas \
         API and the spec (section 2) forbids sending real teacher data to it; it may only be used in \
         the demo environment. Set DEMO_MODE=true for the demo deployment, or use \
         AI_PROVIDER=openai_compatible (NCHC) / none."
    )]
    AnthropicRequiresDemoMode,
    #[error(
        "Google sign-in is configured (GOOGLE_CLIENT_ID) but IDENTITY_KEY is not set. The key \
         encrypts the Emails of Google accounts; set it to 32 random bytes in base64 \
         (openssl rand -base64 32) and keep a copy: without the same key the stored Emails \
         cannot be read again."
    )]
    GoogleNeedsIdentityKey,
}

/// `PLATFORM_LIBRARY_BYTES` when unset: 5 GB.
pub const DEFAULT_PLATFORM_LIBRARY_BYTES: u64 = 5 * 1024 * 1024 * 1024;

pub const VALID_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    /// Most connections the API keeps open (`DATABASE_MAX_CONNECTIONS`, default 20). A deploy
    /// briefly runs two instances, so keep twice this well under the database's own limit.
    pub database_max_connections: u32,
    /// Independent login with SELECT on research views only.
    pub research_database_url: Option<String>,
    pub port: u16,
    pub static_dir: PathBuf,
    pub ai_provider: AiProviderKind,
    pub ai_model: String,
    pub ai_effort: String,
    pub ai_timeout_secs: u64,
    pub ai_rate_limit_retries: u32,
    pub ai_quota_cooldown_secs: u64,
    /// Persistent text-work queue. Disabled keeps the legacy direct background jobs.
    pub ai_queue_enabled: bool,
    pub ai_max_running_jobs: usize,
    pub ai_max_running_per_teacher: usize,
    pub ai_max_queued_per_teacher: usize,
    pub ai_job_lease_secs: u64,
    pub ai_job_max_attempts: i32,
    pub ai_shutdown_grace_secs: u64,
    /// `FAKE_LATENCY_MS`: how long the fake provider takes per call (load tests only).
    pub fake_latency_ms: u64,
    pub anthropic_api_key: Option<String>,
    pub openai_compat_base_url: Option<String>,
    pub openai_compat_api_key: Option<String>,
    /// `OPENAI_API_KEY`: the text model's key with `AI_PROVIDER=openai` (the pictures read it
    /// themselves). Never logged.
    pub openai_api_key: Option<String>,
    /// Where the `openai` text model is called: always [`crate::ai::openai::OPENAI_BASE_URL`].
    /// Not an environment variable (the key must only ever go to OpenAI); tests point it at a
    /// local stand-in.
    pub openai_base_url: String,
    pub demo_mode: bool,
    pub admin_bootstrap_code: Option<String>,
    /// `ADMIN_BOOTSTRAP_EMAIL`: while there is no `PI-001`, the Google account with this Email
    /// becomes `PI-001` on its first sign-in.
    pub admin_bootstrap_email: Option<String>,
    /// Google sign-in (`GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `GOOGLE_REDIRECT_URI`); None
    /// when they are not set. Never printed except the client id and redirect URI.
    pub google: Option<GoogleConfig>,
    /// `IDENTITY_KEY`: encrypts the Emails in `identity_map`. Required with Google sign-in.
    pub identity_key: Option<IdentityKey>,
    pub rag_top_k: usize,
    /// Where material files are kept (`STORAGE_BACKEND`, docs/API.md Phase 2.2).
    pub storage: StorageConfig,
    /// Embeddings for hybrid retrieval. Never fails: a bad setting disables embeddings.
    pub embedding: EmbeddingConfig,
    /// All files of the platform library (教材參考 and 學習單範本) together
    /// (`PLATFORM_LIBRARY_BYTES`, default 5 GB). Per-teacher quotas do not apply to it.
    pub platform_library_bytes: u64,
    /// OCR of scanned files (`OCR_*`, docs/API.md「Phase 2.10」). Never fails: a bad setting
    /// disables OCR.
    pub ocr: OcrConfig,
    /// Pictures on worksheets (`IMAGE_*`, `OPENAI_API_KEY`, docs/API.md「學習單的圖片」). Never
    /// fails: a bad setting turns pictures off.
    pub images: ImageConfig,
    /// The optional Graphiti index of teacher habits (`GRAPHITI_URL`, `GRAPHITI_TOKEN`,
    /// `MEMORY_PROXY_URL`, docs/TEACHER_MEMORY.md). Never fails: it stays off (Phase 1 only)
    /// when incomplete or when the models cannot be forwarded.
    pub memory: crate::memory::graph::MemoryConfig,
    /// `INTERNAL_PORT` (default 8081): the listener for the memory index's model forwarder,
    /// opened only when the index is configured. Never routed by the reverse proxy.
    pub internal_port: u16,
}

// Hand-written so API keys and the bootstrap code never reach logs.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("port", &self.port)
            .field("static_dir", &self.static_dir)
            .field("ai_provider", &self.ai_provider)
            .field("ai_model", &self.ai_model)
            .field("ai_effort", &self.ai_effort)
            .field("ai_timeout_secs", &self.ai_timeout_secs)
            .field("openai_compat_base_url", &self.openai_compat_base_url)
            .field("demo_mode", &self.demo_mode)
            .field("rag_top_k", &self.rag_top_k)
            .field("storage", &self.storage)
            .field("embedding", &self.embedding)
            .field("platform_library_bytes", &self.platform_library_bytes)
            .field("ocr", &self.ocr)
            .field("images", &self.images)
            .field("memory", &self.memory)
            .field("internal_port", &self.internal_port)
            .field("google", &self.google)
            .field("identity_key_set", &self.identity_key.is_some())
            .finish_non_exhaustive()
    }
}

fn parse_bool(var: &'static str, v: Option<String>) -> Result<bool, ConfigError> {
    match v.as_deref().map(|s| s.trim().to_ascii_lowercase()) {
        None => Ok(false),
        Some(s) => match s.as_str() {
            "" | "0" | "false" | "no" | "off" => Ok(false),
            "1" | "true" | "yes" | "on" => Ok(true),
            _ => Err(ConfigError::Invalid {
                var,
                value: s,
                reason: "expected true or false",
            }),
        },
    }
}

fn parse_num<T: std::str::FromStr>(
    var: &'static str,
    v: Option<String>,
    default: T,
) -> Result<T, ConfigError> {
    match v {
        None => Ok(default),
        Some(s) => s.trim().parse().map_err(|_| ConfigError::Invalid {
            var,
            value: s,
            reason: "expected a positive number",
        }),
    }
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// Builds the config from any key lookup (unit tests pass a map). Empty values count as unset.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |k: &str| lookup(k).filter(|v| !v.trim().is_empty());

        let database_url = get("DATABASE_URL").ok_or(ConfigError::Missing("DATABASE_URL"))?;
        let database_max_connections = parse_num(
            "DATABASE_MAX_CONNECTIONS",
            get("DATABASE_MAX_CONNECTIONS"),
            20u32,
        )?;
        if database_max_connections == 0 {
            return Err(ConfigError::Invalid {
                var: "DATABASE_MAX_CONNECTIONS",
                value: "0".into(),
                reason: "must be at least 1",
            });
        }
        let port = parse_num("PORT", get("PORT"), 8080u16)?;
        let internal_port = parse_num("INTERNAL_PORT", get("INTERNAL_PORT"), 8081u16)?;
        if internal_port == port {
            return Err(ConfigError::Invalid {
                var: "INTERNAL_PORT",
                value: internal_port.to_string(),
                reason: "must differ from PORT (the proxy routes PORT only)",
            });
        }
        let static_dir = PathBuf::from(get("STATIC_DIR").unwrap_or_else(|| "./web-dist".into()));

        let provider_raw = get("AI_PROVIDER").unwrap_or_default();
        let ai_provider =
            AiProviderKind::parse(&provider_raw).ok_or_else(|| ConfigError::Invalid {
                var: "AI_PROVIDER",
                value: provider_raw.clone(),
                reason: "expected anthropic, openai_compatible, openai, fake or none",
            })?;
        let demo_mode = parse_bool("DEMO_MODE", get("DEMO_MODE"))?;

        let ai_model = match (get("AI_MODEL"), ai_provider) {
            (Some(m), _) => m.trim().to_string(),
            (None, AiProviderKind::Anthropic) => "claude-opus-5-5".into(),
            (None, AiProviderKind::Fake) => "fake-model".into(),
            (None, AiProviderKind::None) => String::new(),
            (None, AiProviderKind::OpenAiCompatible | AiProviderKind::OpenAi) => {
                return Err(ConfigError::Missing("AI_MODEL"));
            }
        };
        let ai_effort = get("AI_EFFORT")
            .map(|e| e.trim().to_ascii_lowercase())
            .unwrap_or_else(|| "medium".into());
        if !VALID_EFFORTS.contains(&ai_effort.as_str()) {
            return Err(ConfigError::Invalid {
                var: "AI_EFFORT",
                value: ai_effort,
                reason: "expected low, medium, high, xhigh or max",
            });
        }
        let ai_timeout_secs = parse_num("AI_TIMEOUT_SECS", get("AI_TIMEOUT_SECS"), 60u64)?;
        if ai_timeout_secs == 0 {
            return Err(ConfigError::Invalid {
                var: "AI_TIMEOUT_SECS",
                value: "0".into(),
                reason: "must be greater than zero",
            });
        }
        let ai_queue_enabled = parse_bool("AI_QUEUE_ENABLED", get("AI_QUEUE_ENABLED"))?;
        let rag_top_k = parse_num("RAG_TOP_K", get("RAG_TOP_K"), 8usize)?;
        if rag_top_k == 0 {
            return Err(ConfigError::Invalid {
                var: "RAG_TOP_K",
                value: "0".into(),
                reason: "must be greater than zero",
            });
        }

        let platform_library_bytes = parse_num(
            "PLATFORM_LIBRARY_BYTES",
            get("PLATFORM_LIBRARY_BYTES"),
            DEFAULT_PLATFORM_LIBRARY_BYTES,
        )?;

        let anthropic_api_key = get("ANTHROPIC_API_KEY");
        let openai_compat_base_url = get("OPENAI_COMPAT_BASE_URL");
        let openai_compat_api_key = get("OPENAI_COMPAT_API_KEY");
        let openai_api_key = get("OPENAI_API_KEY");

        match ai_provider {
            AiProviderKind::Anthropic => {
                // Hard rule (spec §2): real teacher data must never reach an overseas API.
                if !demo_mode {
                    return Err(ConfigError::AnthropicRequiresDemoMode);
                }
                if anthropic_api_key.is_none() {
                    return Err(ConfigError::Missing("ANTHROPIC_API_KEY"));
                }
            }
            AiProviderKind::OpenAiCompatible => {
                if openai_compat_base_url.is_none() {
                    return Err(ConfigError::Missing("OPENAI_COMPAT_BASE_URL"));
                }
            }
            AiProviderKind::OpenAi => {
                if openai_api_key.is_none() {
                    return Err(ConfigError::Missing("OPENAI_API_KEY"));
                }
            }
            AiProviderKind::Fake | AiProviderKind::None => {}
        }

        let embedding = EmbeddingConfig::from_lookup(get);
        let (google, identity_key) = google_from_lookup(get)?;

        Ok(Self {
            database_url,
            database_max_connections,
            research_database_url: get("RESEARCH_DATABASE_URL"),
            port,
            static_dir,
            ai_provider,
            ai_model,
            ai_effort,
            ai_timeout_secs,
            ai_rate_limit_retries: parse_num(
                "AI_RATE_LIMIT_RETRIES",
                get("AI_RATE_LIMIT_RETRIES"),
                2u32,
            )?,
            ai_quota_cooldown_secs: parse_num(
                "AI_QUOTA_COOLDOWN_SECS",
                get("AI_QUOTA_COOLDOWN_SECS"),
                600u64,
            )?,
            ai_queue_enabled,
            ai_max_running_jobs: parse_num(
                "AI_MAX_RUNNING_JOBS",
                get("AI_MAX_RUNNING_JOBS"),
                6usize,
            )?,
            ai_max_running_per_teacher: parse_num(
                "AI_MAX_RUNNING_PER_TEACHER",
                get("AI_MAX_RUNNING_PER_TEACHER"),
                2usize,
            )?,
            ai_max_queued_per_teacher: parse_num(
                "AI_MAX_QUEUED_PER_TEACHER",
                get("AI_MAX_QUEUED_PER_TEACHER"),
                10usize,
            )?,
            ai_job_lease_secs: parse_num("AI_JOB_LEASE_SECS", get("AI_JOB_LEASE_SECS"), 90u64)?,
            ai_job_max_attempts: parse_num(
                "AI_JOB_MAX_ATTEMPTS",
                get("AI_JOB_MAX_ATTEMPTS"),
                2i32,
            )?,
            fake_latency_ms: parse_num("FAKE_LATENCY_MS", get("FAKE_LATENCY_MS"), 0u64)?,
            ai_shutdown_grace_secs: parse_num(
                "AI_SHUTDOWN_GRACE_SECS",
                get("AI_SHUTDOWN_GRACE_SECS"),
                60u64,
            )?,
            anthropic_api_key,
            openai_compat_base_url,
            openai_compat_api_key,
            openai_api_key,
            openai_base_url: crate::ai::openai::OPENAI_BASE_URL.to_string(),
            demo_mode,
            admin_bootstrap_code: get("ADMIN_BOOTSTRAP_CODE").map(|c| c.trim().to_string()),
            admin_bootstrap_email: get("ADMIN_BOOTSTRAP_EMAIL")
                .map(|e| crate::identity::normalize_email(&e)),
            google,
            identity_key,
            rag_top_k,
            // Never an error: a broken storage configuration only turns uploads off.
            storage: StorageConfig::from_lookup(get),
            embedding,
            platform_library_bytes,
            ocr: OcrConfig::from_lookup(get, ai_provider == AiProviderKind::Fake),
            images: ImageConfig::from_lookup(get, ai_provider == AiProviderKind::Fake),
            memory: crate::memory::graph::MemoryConfig::from_lookup(get),
            internal_port,
        })
    }

    /// Config for tests: fake AI provider, no static dir, given database URL. OCR is off (as
    /// `OCR_PROVIDER=none`) so uploads in other tests keep their text as extracted; the OCR
    /// tests turn the fake on. Pictures are off too (the requests to the text model are the
    /// ones without `image_slots`); the picture tests turn the fake on.
    pub fn for_tests(database_url: impl Into<String>) -> Self {
        Self {
            database_url: database_url.into(),
            database_max_connections: 20,
            research_database_url: None,
            port: 0,
            static_dir: PathBuf::from("./does-not-exist-web-dist"),
            ai_provider: AiProviderKind::Fake,
            ai_model: "fake-model".into(),
            ai_effort: "medium".into(),
            ai_timeout_secs: 5,
            ai_rate_limit_retries: 2,
            ai_quota_cooldown_secs: 600,
            ai_queue_enabled: false,
            ai_max_running_jobs: 2,
            ai_max_running_per_teacher: 2,
            ai_max_queued_per_teacher: 10,
            ai_job_lease_secs: 90,
            ai_job_max_attempts: 2,
            ai_shutdown_grace_secs: 1,
            fake_latency_ms: 0,
            anthropic_api_key: None,
            openai_compat_base_url: None,
            openai_compat_api_key: None,
            openai_api_key: None,
            openai_base_url: crate::ai::openai::OPENAI_BASE_URL.to_string(),
            demo_mode: false,
            admin_bootstrap_code: None,
            admin_bootstrap_email: None,
            google: None,
            identity_key: None,
            rag_top_k: 8,
            storage: StorageConfig::none(),
            embedding: EmbeddingConfig::disabled(),
            platform_library_bytes: DEFAULT_PLATFORM_LIBRARY_BYTES,
            ocr: OcrConfig::disabled(),
            images: ImageConfig::disabled(),
            memory: crate::memory::graph::MemoryConfig::default(),
            internal_port: 0,
        }
    }

    pub fn ai_enabled(&self) -> bool {
        self.ai_provider != AiProviderKind::None
    }
}

/// Google sign-in and the identity key. All three `GOOGLE_*` or none; Google needs the key, the
/// key alone is fine (the PI's account list still decrypts Emails with it).
fn google_from_lookup(
    get: impl Fn(&str) -> Option<String>,
) -> Result<(Option<GoogleConfig>, Option<IdentityKey>), ConfigError> {
    let identity_key = match get("IDENTITY_KEY") {
        None => None,
        Some(raw) => Some(IdentityKey::parse(&raw).ok_or(ConfigError::Invalid {
            var: "IDENTITY_KEY",
            value: "(hidden)".into(),
            reason: "expected 32 bytes as base64 (openssl rand -base64 32) or 64 hex digits",
        })?),
    };
    let id = get("GOOGLE_CLIENT_ID").map(|v| v.trim().to_string());
    let secret = get("GOOGLE_CLIENT_SECRET").map(|v| v.trim().to_string());
    let redirect = get("GOOGLE_REDIRECT_URI").map(|v| v.trim().to_string());
    let google = match (id, secret, redirect) {
        (None, None, None) => None,
        (None, _, _) => return Err(ConfigError::Missing("GOOGLE_CLIENT_ID")),
        (_, None, _) => return Err(ConfigError::Missing("GOOGLE_CLIENT_SECRET")),
        (_, _, None) => return Err(ConfigError::Missing("GOOGLE_REDIRECT_URI")),
        (Some(id), Some(secret), Some(redirect)) => {
            let valid = reqwest::Url::parse(&redirect)
                .is_ok_and(|u| matches!(u.scheme(), "https" | "http") && u.host().is_some());
            if !valid {
                return Err(ConfigError::Invalid {
                    var: "GOOGLE_REDIRECT_URI",
                    value: redirect,
                    reason: "expected the full URL of /api/auth/google/callback",
                });
            }
            if identity_key.is_none() {
                return Err(ConfigError::GoogleNeedsIdentityKey);
            }
            Some(GoogleConfig::new(id, secret, redirect))
        }
    };
    Ok((google, identity_key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    const DB: (&str, &str) = ("DATABASE_URL", "postgres://u:p@localhost/db");

    #[test]
    fn database_url_is_required() {
        assert_eq!(cfg(&[]).err(), Some(ConfigError::Missing("DATABASE_URL")));
    }

    #[test]
    fn defaults() {
        let c = cfg(&[DB]).unwrap();
        assert_eq!(c.port, 8080);
        assert_eq!(c.database_max_connections, 20);
        assert_eq!(c.ai_provider, AiProviderKind::None);
        assert!(!c.ai_enabled());
        assert_eq!(c.ai_effort, "medium");
        assert_eq!(c.ai_timeout_secs, 60);
        assert_eq!(c.rag_top_k, 8);
        assert!(!c.demo_mode);
        assert_eq!(c.static_dir, PathBuf::from("./web-dist"));
    }

    #[test]
    fn the_pool_size_can_be_set_but_not_to_zero() {
        let c = cfg(&[DB, ("DATABASE_MAX_CONNECTIONS", "30")]).unwrap();
        assert_eq!(c.database_max_connections, 30);
        for bad in ["0", "-1", "many"] {
            assert!(
                matches!(
                    cfg(&[DB, ("DATABASE_MAX_CONNECTIONS", bad)]),
                    Err(ConfigError::Invalid {
                        var: "DATABASE_MAX_CONNECTIONS",
                        ..
                    })
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn anthropic_without_demo_mode_is_refused() {
        let r = cfg(&[DB, ("AI_PROVIDER", "anthropic"), ("ANTHROPIC_API_KEY", "k")]);
        assert_eq!(r.err(), Some(ConfigError::AnthropicRequiresDemoMode));
        let r = cfg(&[
            DB,
            ("AI_PROVIDER", "anthropic"),
            ("ANTHROPIC_API_KEY", "k"),
            ("DEMO_MODE", "false"),
        ]);
        assert_eq!(r.err(), Some(ConfigError::AnthropicRequiresDemoMode));
    }

    #[test]
    fn anthropic_in_demo_mode_is_allowed_and_defaults_model() {
        let c = cfg(&[
            DB,
            ("AI_PROVIDER", "anthropic"),
            ("ANTHROPIC_API_KEY", "k"),
            ("DEMO_MODE", "true"),
        ])
        .unwrap();
        assert_eq!(c.ai_model, "claude-opus-5-5");
        assert!(c.demo_mode);
        let dbg = format!("{c:?}");
        assert!(!dbg.contains("\"k\""), "api key must not be printed: {dbg}");
    }

    #[test]
    fn the_openai_key_is_never_printed() {
        let c = cfg(&[
            DB,
            ("IMAGE_PROVIDER", "openai"),
            ("OPENAI_API_KEY", "sk-very-secret"),
        ])
        .unwrap();
        assert!(c.images.enabled());
        let dbg = format!("{c:?}");
        assert!(!dbg.contains("sk-very-secret"), "{dbg}");
        // A bad picture setting never stops the server.
        let c = cfg(&[DB, ("IMAGE_PROVIDER", "openai")]).unwrap();
        assert!(!c.images.enabled() && c.images.warning.is_some());
    }

    #[test]
    fn anthropic_requires_key() {
        let r = cfg(&[DB, ("AI_PROVIDER", "anthropic"), ("DEMO_MODE", "1")]);
        assert_eq!(r.err(), Some(ConfigError::Missing("ANTHROPIC_API_KEY")));
    }

    #[test]
    fn openai_compatible_requires_base_url_and_model() {
        let r = cfg(&[DB, ("AI_PROVIDER", "openai_compatible"), ("AI_MODEL", "m")]);
        assert_eq!(
            r.err(),
            Some(ConfigError::Missing("OPENAI_COMPAT_BASE_URL"))
        );
        let r = cfg(&[
            DB,
            ("AI_PROVIDER", "openai_compatible"),
            ("OPENAI_COMPAT_BASE_URL", "http://x/v1"),
        ]);
        assert_eq!(r.err(), Some(ConfigError::Missing("AI_MODEL")));
        let c = cfg(&[
            DB,
            ("AI_PROVIDER", "openai_compatible"),
            ("OPENAI_COMPAT_BASE_URL", "http://x/v1"),
            ("AI_MODEL", "nchc-model"),
        ])
        .unwrap();
        assert_eq!(c.ai_provider, AiProviderKind::OpenAiCompatible);
        assert!(!c.demo_mode, "openai_compatible does not need demo mode");
    }

    #[test]
    fn invalid_values_are_rejected() {
        assert!(cfg(&[DB, ("AI_PROVIDER", "gpt")]).is_err());
        assert!(cfg(&[DB, ("AI_EFFORT", "extreme")]).is_err());
        // OpenAI's own API: a model and OPENAI_API_KEY (no base URL setting).
        assert_eq!(
            cfg(&[DB, ("AI_PROVIDER", "openai"), ("AI_MODEL", "gpt-5.6-terra")]).err(),
            Some(ConfigError::Missing("OPENAI_API_KEY"))
        );
        assert_eq!(
            cfg(&[DB, ("AI_PROVIDER", "openai"), ("OPENAI_API_KEY", "sk-x")]).err(),
            Some(ConfigError::Missing("AI_MODEL"))
        );
        let o = cfg(&[
            DB,
            ("AI_PROVIDER", "openai"),
            ("AI_MODEL", "gpt-5.6-terra"),
            ("OPENAI_API_KEY", "sk-very-secret"),
        ])
        .unwrap();
        assert_eq!(o.ai_provider, AiProviderKind::OpenAi);
        assert_eq!(o.ai_provider.as_str(), "openai");
        assert!(!format!("{o:?}").contains("sk-very-secret"));
        assert!(cfg(&[DB, ("PORT", "eighty")]).is_err());
        assert!(cfg(&[DB, ("DEMO_MODE", "maybe")]).is_err());
        assert!(cfg(&[DB, ("RAG_TOP_K", "0")]).is_err());
        assert!(cfg(&[DB, ("AI_TIMEOUT_SECS", "0")]).is_err());
        assert_eq!(o.internal_port, 8081);
        assert!(cfg(&[DB, ("INTERNAL_PORT", "8080")]).is_err());
        assert!(!o.memory.enabled());
    }

    #[test]
    fn the_queue_switch_reads_like_every_other_switch() {
        assert!(!cfg(&[DB]).unwrap().ai_queue_enabled);
        for on in ["1", "TRUE", "on", "yes", " true "] {
            let c = cfg(&[DB, ("AI_QUEUE_ENABLED", on)]).unwrap();
            assert!(c.ai_queue_enabled, "{on:?}");
        }
        for off in ["0", "FALSE", "off", "no"] {
            let c = cfg(&[DB, ("AI_QUEUE_ENABLED", off)]).unwrap();
            assert!(!c.ai_queue_enabled, "{off:?}");
        }
        assert_eq!(
            cfg(&[DB, ("AI_QUEUE_ENABLED", "maybe")]).err(),
            Some(ConfigError::Invalid {
                var: "AI_QUEUE_ENABLED",
                value: "maybe".into(),
                reason: "expected true or false",
            })
        );
    }

    #[test]
    fn memory_wiring_survives_an_initially_disabled_text_provider() {
        let c = cfg(&[
            DB,
            ("GRAPHITI_URL", "http://manna-memory:8000"),
            ("GRAPHITI_TOKEN", "service-secret"),
            (
                "MEMORY_PROXY_URL",
                "http://manna-api:8081/api/internal/memory/v1",
            ),
        ])
        .unwrap();
        assert!(
            c.memory.enabled(),
            "provider capability is checked at runtime"
        );
        assert!(!format!("{c:?}").contains("service-secret"));
    }

    #[test]
    fn google_sign_in_needs_all_three_settings_and_the_identity_key() {
        const KEY: (&str, &str) = (
            "IDENTITY_KEY",
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=",
        );
        let google = [
            ("GOOGLE_CLIENT_ID", "client.apps.googleusercontent.com"),
            ("GOOGLE_CLIENT_SECRET", "very-secret-value"),
            (
                "GOOGLE_REDIRECT_URI",
                "https://manna.example/api/auth/google/callback",
            ),
        ];
        let off = cfg(&[DB]).unwrap();
        assert!(off.google.is_none() && off.identity_key.is_none());

        let mut pairs = vec![DB, KEY];
        pairs.extend(google);
        let c = cfg(&pairs).unwrap();
        assert_eq!(
            c.google.as_ref().unwrap().client_id,
            "client.apps.googleusercontent.com"
        );
        assert!(c.identity_key.is_some());
        let printed = format!("{c:?}");
        assert!(!printed.contains("very-secret-value"), "{printed}");
        assert!(!printed.contains("AAECAwQF"), "{printed}");

        // Google without the key: refused with a clear message.
        let mut no_key = vec![DB];
        no_key.extend(google);
        assert_eq!(
            cfg(&no_key).err(),
            Some(ConfigError::GoogleNeedsIdentityKey)
        );
        assert!(ConfigError::GoogleNeedsIdentityKey
            .to_string()
            .contains("IDENTITY_KEY"));
        // Half the Google settings: the missing one is named.
        assert_eq!(
            cfg(&[DB, KEY, google[0], google[2]]).err(),
            Some(ConfigError::Missing("GOOGLE_CLIENT_SECRET"))
        );
        assert_eq!(
            cfg(&[DB, KEY, google[0], google[1]]).err(),
            Some(ConfigError::Missing("GOOGLE_REDIRECT_URI"))
        );
        assert!(matches!(
            cfg(&[
                DB,
                KEY,
                google[0],
                google[1],
                ("GOOGLE_REDIRECT_URI", "/api/auth/google/callback")
            ]),
            Err(ConfigError::Invalid {
                var: "GOOGLE_REDIRECT_URI",
                ..
            })
        ));
        // A bad key is refused and never echoed.
        let bad = cfg(&[DB, ("IDENTITY_KEY", "too-short-secret")])
            .err()
            .unwrap();
        assert!(!bad.to_string().contains("too-short-secret"));
        // The key alone is allowed (Google off).
        assert!(cfg(&[DB, KEY]).unwrap().identity_key.is_some());
        // The bootstrap Email is compared case-insensitively.
        let c = cfg(&[DB, ("ADMIN_BOOTSTRAP_EMAIL", " PI@Example.com ")]).unwrap();
        assert_eq!(c.admin_bootstrap_email.as_deref(), Some("pi@example.com"));
    }

    #[test]
    fn empty_values_count_as_unset() {
        let c = cfg(&[
            DB,
            ("AI_PROVIDER", ""),
            ("PORT", " "),
            ("ADMIN_BOOTSTRAP_CODE", ""),
        ])
        .unwrap();
        assert_eq!(c.ai_provider, AiProviderKind::None);
        assert_eq!(c.port, 8080);
        assert!(c.admin_bootstrap_code.is_none());
    }
}
