//! Shared helpers for provider model enablement on the Settings → Providers page.

/// Combined on/off state for a provider's model list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToggleAllState {
    AllOn,
    AllOff,
    Mixed,
    Empty,
}

impl ToggleAllState {
    pub(crate) fn from_enabled_flags(flags: impl IntoIterator<Item = bool>) -> Self {
        let mut saw_on = false;
        let mut saw_off = false;
        for enabled in flags {
            if enabled {
                saw_on = true;
            } else {
                saw_off = true;
            }
            if saw_on && saw_off {
                return Self::Mixed;
            }
        }
        match (saw_on, saw_off) {
            (true, false) => Self::AllOn,
            (false, true) => Self::AllOff,
            (false, false) => Self::Empty,
            (true, true) => Self::Mixed,
        }
    }

    /// A mixed list turns fully on, matching a standard tri-state control.
    pub(crate) fn next_enabled(self) -> Option<bool> {
        match self {
            Self::AllOn => Some(false),
            Self::AllOff | Self::Mixed => Some(true),
            Self::Empty => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AllOn => "All models on",
            Self::AllOff => "All models off",
            Self::Mixed => "Some models on",
            Self::Empty => "No models",
        }
    }
}

/// Sets every model in `models` to `enabled`. Returns whether anything changed.
pub(crate) fn set_all_enabled(models: &mut [impl ModelEnabled], enabled: bool) -> bool {
    let mut changed = false;
    for model in models {
        if model.enabled() != enabled {
            model.set_enabled(enabled);
            changed = true;
        }
    }
    changed
}

pub(crate) trait ModelEnabled {
    fn enabled(&self) -> bool;
    fn set_enabled(&mut self, enabled: bool);
}

impl ModelEnabled for crate::settings::OpenAIModelConfig {
    fn enabled(&self) -> bool {
        self.enabled
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
}

impl ModelEnabled for crate::settings::BedrockModelConfig {
    fn enabled(&self) -> bool {
        self.enabled
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
}

/// A saved Anthropic connection is a Claude subscription when its credential is a
/// Galaxy-stored Claude token or OAuth session. Any other Anthropic credential is
/// an Anthropic API key.
pub(crate) fn anthropic_connection_is_subscription(
    provider: &crate::settings::OpenAIProviderConfig,
) -> bool {
    provider.kind == crate::settings::OpenAIProviderKind::Anthropic
        && provider
            .api_key
            .as_deref()
            .is_some_and(crate::ai::claude_subscription::is_subscription_credential)
}

/// Settings shows a provider only after it has been configured. The old
/// provider-level enabled flag is ignored: configured connections stay listed,
/// and Delete is how a connection is removed.
pub(crate) fn openai_provider_is_configured(
    provider: &crate::settings::OpenAIProviderConfig,
) -> bool {
    !provider.name.trim().is_empty()
}

pub(crate) fn bedrock_connection_is_configured(model_count: usize) -> bool {
    model_count > 0
}

pub(crate) fn providers_page_is_empty(
    openai_provider_count: usize,
    bedrock_model_count: usize,
    acp_provider_count: usize,
) -> bool {
    openai_provider_count == 0 && bedrock_model_count == 0 && acp_provider_count == 0
}

#[cfg(test)]
#[path = "provider_model_toggles_tests.rs"]
mod tests;
