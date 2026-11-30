#[cfg(feature = "gui")]
pub(super) use desktop::OnboardingMusic;

#[cfg(feature = "gui")]
mod desktop {
    use std::io::Cursor;
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use parking_lot::{Condvar, Mutex};
    use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

    const TRACK: &[u8] = include_bytes!("../../assets/onboarding/forward-motion.mp3");
    const VOLUME: f32 = 0.32;
    const FADE: Duration = Duration::from_secs(2);

    #[derive(Clone, Copy, Default, PartialEq, Eq)]
    enum Playback {
        #[default]
        Unset,
        Playing,
        Muted,
        Finish,
        Stop,
    }

    #[derive(Default)]
    struct State {
        playback: Playback,
        started: bool,
        open_requested: bool,
        device_lost: bool,
    }

    #[derive(Default)]
    struct Control {
        state: Mutex<State>,
        changed: Condvar,
    }

    pub(in crate::root_view) struct OnboardingMusic(Arc<Control>);

    impl OnboardingMusic {
        pub(in crate::root_view) fn new() -> Self {
            Self(Arc::default())
        }

        pub(in crate::root_view) fn enable_if_unset(&self) {
            self.set_playback(true, true);
        }

        pub(in crate::root_view) fn set_enabled(&self, enabled: bool) {
            self.set_playback(enabled, false);
        }

        pub(in crate::root_view) fn is_enabled(&self) -> bool {
            self.0.state.lock().playback == Playback::Playing
        }

        fn set_playback(&self, enabled: bool, only_if_unset: bool) {
            let mut state = self.0.state.lock();
            let requested = if enabled {
                Playback::Playing
            } else {
                Playback::Muted
            };
            if matches!(state.playback, Playback::Finish | Playback::Stop)
                || (only_if_unset && state.playback != Playback::Unset)
                || state.playback == requested
            {
                return;
            }
            state.playback = requested;
            state.open_requested = enabled;
            if enabled && !state.started {
                let control = Arc::clone(&self.0);
                match thread::Builder::new()
                    .name("onboarding-music".into())
                    .spawn(move || play(control))
                {
                    Ok(_) => state.started = true,
                    Err(error) => log::warn!("Could not start onboarding music: {error}"),
                }
            }
            self.0.changed.notify_one();
        }

        pub(in crate::root_view) fn finish(&self) {
            let mut state = self.0.state.lock();
            if !matches!(state.playback, Playback::Finish | Playback::Stop) {
                state.playback = if state.playback == Playback::Playing {
                    Playback::Finish
                } else {
                    Playback::Stop
                };
                self.0.changed.notify_one();
            }
        }
    }

    impl Drop for OnboardingMusic {
        fn drop(&mut self) {
            let mut state = self.0.state.lock();
            if state.playback != Playback::Finish {
                state.playback = Playback::Stop;
                self.0.changed.notify_one();
            }
        }
    }

    fn open(control: Arc<Control>) -> anyhow::Result<(Player, MixerDeviceSink)> {
        let decoder = Decoder::builder()
            .with_data(Cursor::new(TRACK))
            .with_byte_len(TRACK.len() as u64)
            .with_hint("mp3")
            .build_looped()?;
        let mut device = DeviceSinkBuilder::from_default_device()?
            .with_error_callback(move |error| {
                {
                    let mut state = control.state.lock();
                    // Coalesce failures until the worker releases the device.
                    if state.device_lost {
                        return;
                    }
                    state.device_lost = true;
                    control.changed.notify_one();
                }
                log::warn!("Onboarding audio device failed: {error}");
            })
            .open_sink_or_fallback()?;
        device.log_on_drop(false);
        let player = Player::connect_new(device.mixer());
        player.pause();
        player.set_volume(VOLUME);
        player.append(decoder);
        Ok((player, device))
    }

    fn play(control: Arc<Control>) {
        let mut output: Option<(Player, MixerDeviceSink)> = None;
        let mut applied = Playback::Unset;
        loop {
            let (playback, device_lost, open_requested) = {
                let mut state = control.state.lock();
                while state.playback == applied && !state.device_lost && !state.open_requested {
                    control.changed.wait(&mut state);
                }
                (
                    state.playback,
                    std::mem::take(&mut state.device_lost),
                    std::mem::take(&mut state.open_requested),
                )
            };
            if device_lost {
                output = None;
            }
            applied = playback;
            match playback {
                Playback::Playing => {
                    // Only a transition to enabled can open (or retry) an audio device.
                    if output.is_none() && open_requested {
                        match open(Arc::clone(&control)) {
                            Ok(stream) => output = Some(stream),
                            Err(error) => {
                                log::warn!("Could not play onboarding music: {error}");
                            }
                        }
                    }
                    // Opening the device can take time. Respect a mute or close during startup.
                    if control.state.lock().playback == Playback::Playing {
                        if let Some((player, _device)) = &output {
                            player.play();
                        }
                    }
                }
                Playback::Muted | Playback::Unset => {
                    if let Some((player, _device)) = &output {
                        player.pause();
                    }
                }
                Playback::Finish => {
                    if let Some((player, _device)) = &output {
                        if !player.is_paused() {
                            let start = Instant::now();
                            while start.elapsed() < FADE {
                                let remaining = FADE.saturating_sub(start.elapsed());
                                player.set_volume(
                                    VOLUME * (remaining.as_secs_f32() / FADE.as_secs_f32()),
                                );
                                thread::sleep(Duration::from_millis(20).min(remaining));
                            }
                            player.set_volume(0.0);
                        }
                    }
                    return;
                }
                Playback::Stop => return,
            }
        }
    }
}

#[cfg(not(feature = "gui"))]
pub(super) struct OnboardingMusic;

#[cfg(not(feature = "gui"))]
impl OnboardingMusic {
    pub(super) fn new() -> Self {
        Self
    }
    pub(super) fn enable_if_unset(&self) {}
    pub(super) fn set_enabled(&self, _: bool) {}
    pub(super) fn is_enabled(&self) -> bool {
        false
    }
    pub(super) fn finish(&self) {}
}
