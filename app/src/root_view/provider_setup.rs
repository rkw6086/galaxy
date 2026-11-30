use std::io;
use std::time::Duration;

use command::r#async::Command;
use futures::future::{select, Either};
use galaxy_core::channel::ChannelState;
use galaxy_core::user_preferences::GetUserPreferences as _;
use galaxyui::platform::FullscreenState;
use galaxyui::r#async::{SpawnedFutureHandle, Timer};
use galaxyui::{AppContext, SingletonEntity, ViewContext, ViewHandle};
use settings::Setting as _;

use super::provider_onboarding::{ProviderOnboardingEvent, ProviderOnboardingView};
use super::{quake_mode_window_id, AuthOnboardingState, RootView};
use crate::settings::ai::{AISettings, BedrockAuthMethod};

const SETUP_KEY: &str = "GalaxyProviderOnboarding";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    FirstLaunch,
    Resume,
    Replay,
}

pub(super) struct Presentation {
    pub(super) view: ViewHandle<ProviderOnboardingView>,
    intro: Option<SpawnedFutureHandle>,
    entered_fullscreen: bool,
    on_startup: bool,
}

impl Drop for Presentation {
    fn drop(&mut self) {
        if let Some(task) = &self.intro {
            task.abort();
        }
    }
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

pub(crate) fn show_on_startup(ctx: &mut AppContext) -> bool {
    if !ChannelState::channel().is_local_first() {
        return false;
    }
    let entry = match ctx.private_user_preferences().read_value(SETUP_KEY) {
        Ok(Some(value)) if value == "started" => Entry::Resume,
        Ok(Some(_)) => return false,
        Ok(None) if has_connection(ctx) => {
            remember("complete", ctx);
            return false;
        }
        Ok(None) => Entry::FirstLaunch,
        Err(error) => {
            log::warn!("Could not read Galaxy setup progress: {error}");
            return false;
        }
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
        ctx.subscribe_to_view(
            &view,
            |me, sender, ProviderOnboardingEvent::Completed, ctx| {
                if me
                    .provider_setup
                    .as_ref()
                    .is_some_and(|setup| setup.view == sender)
                {
                    me.finish_provider_setup(ctx);
                }
            },
        );
        ctx.focus(&view);
        let view_id = view.id();
        let intro = (entry != Entry::Resume).then(|| {
            ctx.spawn(play_galaxy_intro(), move |me, result, ctx| {
                let Some(setup) = me
                    .provider_setup
                    .as_mut()
                    .filter(|setup| setup.view.id() == view_id)
                else {
                    return;
                };
                if let Err(error) = result {
                    log::warn!("Galaxy intro unavailable, continuing to provider setup: {error}");
                }
                setup.intro = None;
                me.enter_setup_fullscreen(ctx);
            })
        });
        self.provider_setup = Some(Presentation {
            view,
            intro,
            entered_fullscreen: false,
            on_startup: entry != Entry::Replay,
        });
        if entry == Entry::FirstLaunch {
            remember("started", ctx);
        }
        ctx.notify();
        if entry == Entry::Resume {
            self.enter_setup_fullscreen(ctx);
        }
    }

    fn enter_setup_fullscreen(&mut self, ctx: &mut ViewContext<Self>) {
        if let Some(setup) = &mut self.provider_setup {
            if ctx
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
        remember("complete", ctx);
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

async fn play_galaxy_intro() -> io::Result<()> {
    let path = std::env::current_exe()?
        .with_file_name(format!("galaxy-intro{}", std::env::consts::EXE_SUFFIX));
    let mut child = Command::new(path).kill_on_drop(true).spawn()?;
    // Bound startup as well as playback in case the system webview fails to initialize.
    match select(
        Box::pin(child.status()),
        Timer::after(Duration::from_secs(25)),
    )
    .await
    {
        Either::Left((status, _)) => {
            let status = status?;
            if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!("intro exited with {status}")))
            }
        }
        Either::Right(_) => Err(io::Error::new(io::ErrorKind::TimedOut, "intro timed out")),
    }
}
