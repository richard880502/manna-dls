//! The model settings of the AI tests.

use manna_api::ai::{AiSettings, AiSource};
use manna_api::config::AiProviderKind;

use super::TestApp;

/// Settings for `model`, with the values a test leaves as they are.
pub fn ai_settings(kind: AiProviderKind, model: &str) -> AiSettings {
    AiSettings {
        kind,
        model: model.into(),
        effort: "medium".into(),
        timeout_secs: 60,
        thinking: false,
        compared: false,
    }
}

impl TestApp {
    /// Makes `settings` the active model, as the PI's switch does.
    pub fn use_model(&self, settings: AiSettings) {
        self.state.ai.set_active(settings, AiSource::Admin);
    }
}
