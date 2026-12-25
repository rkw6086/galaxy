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

#[cfg(test)]
#[path = "provider_model_toggles_tests.rs"]
mod tests;
