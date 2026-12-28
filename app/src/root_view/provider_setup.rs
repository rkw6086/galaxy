use galaxy_core::channel::ChannelState;
use galaxy_core::user_preferences::GetUserPreferences as _;
use galaxyui::platform::FullscreenState;
use galaxyui::{AppContext, SingletonEntity, ViewContext, ViewHandle};
use settings::Setting as _;

use super::provider_onboarding::{ProviderOnboardingEvent, ProviderOnboardingView};
use super::{quake_mode_window_id, AuthOnboardingState, RootView};
use crate::settings::ai::{AISettings, BedrockAuthMethod};

const SETUP_KEY: &str = "GalaxyProviderOnboarding";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    FirstLaunch,
    ResumeGuide,
    Replay,
}

pub(super) struct Presentation {
    pub(super) view: ViewHandle<ProviderOnboardingView>,
    entered_fullscreen: bool,
    on_startup: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartupDecision {
    Show(Entry),
    RememberComplete,
    Skip,
}

fn remember(value: &str, ctx: &AppContext) {
    if let Err(error) = ctx
        .private_user_preferences()
        .write_value(SETUP_KEY, value.into())
    {
        log::warn!("Could not save Galaxy setup progress: {error}");
    }
}

// Bedrock is enabled by default on fresh installs. Only saved connection details count.
fn has_connection(app: &AppContext) -> bool {
    let settings = AISettings::as_ref(app);
    !settings.openai_providers.value().is_empty()
        || !settings.openai_base_url.value().is_empty()
        || !settings.openai_models.value().is_empty()
        || !settings.configured_acp_providers().is_empty()
        || !settings.bedrock_models.value().is_empty()
        || settings.bedrock_profile.value() != "default"
        || !settings.bedrock_region.value().is_empty()
        || *settings.bedrock_auth_method.value() != BedrockAuthMethod::Profile
        || settings.bedrock_connection_name.value() != "AWS Bedrock"
}

fn startup_decision(saved: Option<&str>, has_connection: bool) -> StartupDecision {
    match saved {
        Some("guide") | Some("guide-muted") => StartupDecision::Show(Entry::ResumeGuide),
        Some("started") => StartupDecision::Show(Entry::FirstLaunch),
        // The previous wizard treated skipping a provider as completing the whole tour.
        Some("complete") if !has_connection => StartupDecision::Show(Entry::FirstLaunch),
        Some("complete") | Some("guide-complete") => StartupDecision::Skip,
        Some(other) => {
            log::warn!("Unknown Galaxy setup progress: {other}");
            StartupDecision::Skip
        }
        None if has_connection => StartupDecision::RememberComplete,
        None => StartupDecision::Show(Entry::FirstLaunch),
    }
}

pub(crate) fn show_on_startup(ctx: &mut AppContext) -> bool {
    if !ChannelState::channel().is_local_first() {
        return false;
    }
    let saved = match ctx.private_user_preferences().read_value(SETUP_KEY) {
        Ok(value) => value,
        Err(error) => {
            log::warn!("Could not read Galaxy setup progress: {error}");
            return false;
        }
    };
    let entry = match startup_decision(saved.as_deref(), has_connection(ctx)) {
        StartupDecision::Show(entry) => entry,
        StartupDecision::RememberComplete => {
            remember("guide-complete", ctx);
            return false;
        }
        StartupDecision::Skip => return false,
    };
    let quake = quake_mode_window_id();
    let root = ctx
        .windows()
        .frontmost_window_id()
        .into_iter()
        .chain(ctx.window_ids())
        .filter(|id| Some(*id) != quake)
        .filter_map(|id| ctx.root_view::<RootView>(id))
        .find(|root| {
            matches!(
                root.as_ref(ctx).auth_onboarding_state,
                AuthOnboardingState::Terminal(_)
            )
        });
    let Some(root) = root else { return false };
    root.update(ctx, |root, ctx| root.open_provider_setup(entry, ctx));
    true
}

impl RootView {
    pub(super) fn open_provider_setup(&mut self, entry: Entry, ctx: &mut ViewContext<Self>) {
        if !ChannelState::channel().is_local_first()
            || self.provider_setup.is_some()
            || !matches!(self.auth_onboarding_state, AuthOnboardingState::Terminal(_))
        {
            return;
        }
        if let Some(id) = ctx
            .window_ids()
            .filter(|id| *id != self.window_id)
            .find(|id| {
                ctx.root_view::<Self>(*id)
                    .is_some_and(|root| root.as_ref(ctx).provider_setup.is_some())
            })
        {
            ctx.windows().show_window_and_focus_app(id);
            return;
        }
        let view = ctx.add_typed_action_view(ProviderOnboardingView::new);
        ctx.subscribe_to_view(&view, |me, sender, event, ctx| {
            if me
                .provider_setup
                .as_ref()
                .is_none_or(|setup| setup.view != sender)
            {
                return;
            }
            match event {
                ProviderOnboardingEvent::Completed => me.finish_provider_setup(ctx),
            }
        });
        ctx.focus(&view);
        self.provider_setup = Some(Presentation {
            view,
            entered_fullscreen: false,
            on_startup: entry != Entry::Replay,
        });
        if entry == Entry::FirstLaunch {
            remember("started", ctx);
        }
        ctx.notify();
        self.start_provider_guide(ctx);
    }

    fn start_provider_guide(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(setup) = &self.provider_setup else {
            return;
        };
        setup.view.update(ctx, |view, ctx| view.start_guide(ctx));
        if setup.on_startup {
            remember("guide", ctx);
        }
        self.enter_setup_fullscreen(ctx);
    }

    fn enter_setup_fullscreen(&mut self, ctx: &mut ViewContext<Self>) {
        if let Some(setup) = &mut self.provider_setup {
            ctx.windows().show_window_and_focus_app(self.window_id);
            if !setup.entered_fullscreen
                && ctx
                    .windows()
                    .platform_window(self.window_id)
                    .is_some_and(|window| window.fullscreen_state() != FullscreenState::Fullscreen)
            {
                setup.entered_fullscreen = true;
                ctx.toggle_fullscreen();
            }
        }
    }

    fn finish_provider_setup(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(setup) = self.provider_setup.take() else {
            return;
        };
        remember("guide-complete", ctx);
        if setup.entered_fullscreen
            && ctx
                .windows()
                .platform_window(self.window_id)
                .is_some_and(|window| window.fullscreen_state() == FullscreenState::Fullscreen)
        {
            ctx.toggle_fullscreen();
        }
        self.focus(ctx);
        ctx.notify();
        if cfg!(target_os = "macos") && setup.on_startup {
            crate::full_disk_access::prompt_on_startup(ctx);
        }
    }
}

#[cfg(test)]
#[path = "provider_setup_tests.rs"]
mod tests;
