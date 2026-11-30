use std::io;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use command::r#async::Command;
use futures::future::{select, Either};
use futures::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use futures::StreamExt as _;
use galaxy_core::channel::ChannelState;
use galaxy_core::user_preferences::GetUserPreferences as _;
use galaxyui::platform::FullscreenState;
use galaxyui::r#async::{SpawnedFutureHandle, Timer};
use galaxyui::{AppContext, SingletonEntity, ViewContext, ViewHandle};
use settings::Setting as _;

use super::onboarding_music::OnboardingMusic;
use super::provider_onboarding::{ProviderOnboardingEvent, ProviderOnboardingView};
use super::{quake_mode_window_id, AuthOnboardingState, RootView};
use crate::settings::ai::{AISettings, BedrockAuthMethod};

const SETUP_KEY: &str = "GalaxyProviderOnboarding";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Entry {
    FirstLaunch,
    ResumeGuide { music_enabled: bool },
    Replay,
}

pub(super) struct Presentation {
    pub(super) view: ViewHandle<ProviderOnboardingView>,
    intro: Option<SpawnedFutureHandle>,
    music: Arc<OnboardingMusic>,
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
        Ok(Some(value)) if value == "guide" || value == "guide-muted" => Entry::ResumeGuide {
            music_enabled: value == "guide",
        },
        Ok(Some(value)) if value == "started" => Entry::FirstLaunch,
        // The previous wizard treated skipping a provider as completing the whole tour.
        Ok(Some(value)) if value == "complete" && !has_connection(ctx) => Entry::FirstLaunch,
        Ok(Some(_)) => return false,
        Ok(None) if has_connection(ctx) => {
            remember("guide-complete", ctx);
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
        ctx.subscribe_to_view(&view, |me, sender, event, ctx| {
            let Some(setup) = me
                .provider_setup
                .as_ref()
                .filter(|setup| setup.view == sender)
            else {
                return;
            };
            match event {
                ProviderOnboardingEvent::Completed => me.finish_provider_setup(ctx),
                ProviderOnboardingEvent::ContinueWithoutIntro => me.start_provider_guide(ctx),
                ProviderOnboardingEvent::ToggleMusic => {
                    setup.music.set_enabled(!setup.music.is_enabled());
                    me.sync_guide_music(ctx);
                }
            }
        });
        ctx.focus(&view);
        let view_id = view.id();
        let music = Arc::new(OnboardingMusic::new());
        let intro = (!matches!(entry, Entry::ResumeGuide { .. })).then(|| {
            view.update(ctx, |view, ctx| view.show_intro_pending(ctx));
            ctx.spawn(play_galaxy_intro(music.clone()), move |me, result, ctx| {
                let Some(setup) = me
                    .provider_setup
                    .as_mut()
                    .filter(|setup| setup.view.id() == view_id && setup.intro.is_some())
                else {
                    return;
                };
                setup.intro = None;
                match result {
                    Ok(IntroExit::Next) => me.start_provider_guide(ctx),
                    other => {
                        if let Err(error) = other {
                            log::warn!("Galaxy intro unavailable: {error}");
                        }
                        setup
                            .view
                            .update(ctx, |view, ctx| view.show_intro_fallback(ctx));
                        me.enter_setup_fullscreen(ctx);
                    }
                }
            })
        });
        self.provider_setup = Some(Presentation {
            view,
            intro,
            music,
            entered_fullscreen: false,
            on_startup: entry != Entry::Replay,
        });
        if entry == Entry::FirstLaunch {
            remember("started", ctx);
        }
        ctx.notify();
        if let Entry::ResumeGuide { music_enabled } = entry {
            if let Some(setup) = &self.provider_setup {
                setup.music.set_enabled(music_enabled);
            }
            self.start_provider_guide(ctx);
        }
    }

    fn start_provider_guide(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(setup) = &mut self.provider_setup else {
            return;
        };
        if let Some(task) = setup.intro.take() {
            task.abort();
        }
        setup.music.enable_if_unset();
        setup.view.update(ctx, |view, ctx| view.start_guide(ctx));
        self.sync_guide_music(ctx);
        self.enter_setup_fullscreen(ctx);
    }

    fn sync_guide_music(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(setup) = &self.provider_setup else {
            return;
        };
        let enabled = setup.music.is_enabled();
        setup
            .view
            .update(ctx, |view, ctx| view.set_music_enabled(enabled, ctx));
        if setup.on_startup {
            remember(if enabled { "guide" } else { "guide-muted" }, ctx);
        }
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
        setup.music.finish();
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

enum IntroExit {
    Next,
    Closed,
}

async fn play_galaxy_intro(music: Arc<OnboardingMusic>) -> io::Result<IntroExit> {
    let path = std::env::current_exe()?
        .with_file_name(format!("galaxy-intro{}", std::env::consts::EXE_SUFFIX));
    let mut child = Command::new(path)
        .arg("--galaxy-parent-pipe")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    // The helper exits on EOF if Galaxy is terminated while its title screen is open.
    // Keep this handle separate because status() closes the child's stdin.
    let _parent_lifetime = child.stdin.take();
    let mut ready_pipe = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing intro readiness pipe"))?;
    let mut message = [0; 6];
    match select(
        Box::pin(ready_pipe.read_exact(&mut message)),
        Timer::after(Duration::from_secs(25)),
    )
    .await
    {
        Either::Left((read, _)) => read?,
        Either::Right(_) => {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the welcome window did not become ready",
            ))
        }
    }
    if &message != b"READY\n" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unexpected intro readiness message",
        ));
    }
    // The main process owns one player across the cinematic and the native lessons.
    // The helper only reports the user's sound choice and closes its pipe on exit.
    let read_music = Box::pin(async {
        let mut lines = BufReader::new(ready_pipe).lines();
        while let Some(line) = lines.next().await {
            match line?.as_str() {
                "MUSIC ON" => music.set_enabled(true),
                "MUSIC OFF" => music.set_enabled(false),
                _ => {}
            }
        }
        Ok::<_, io::Error>(())
    });
    // Once the welcome screen is visible it belongs to the user, including time spent
    // reading the title or using assistive technology before choosing Next.
    let status = match select(read_music, Box::pin(child.status())).await {
        Either::Left((read, exit)) => {
            read?;
            exit.await?
        }
        Either::Right((status, read)) => {
            // Drain the final mute choice, even if a webview subprocess inherited stdout
            // and keeps it open after the intro itself exits.
            if let Either::Left((result, _)) =
                select(read, Timer::after(Duration::from_millis(200))).await
            {
                result?;
            }
            status?
        }
    };
    match status.code() {
        Some(0) => Ok(IntroExit::Next),
        Some(2) => Ok(IntroExit::Closed),
        _ => Err(io::Error::other(format!("intro exited with {status}"))),
    }
}
