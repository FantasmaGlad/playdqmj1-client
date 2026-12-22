use std::num::NonZeroU8;
use std::sync::atomic::AtomicU32;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use playdqmj1_audio::{
    AudioCommand, AudioPlayer, LoadMeter, MeasureGap, OutputFault, OutputNotice, OutputReport,
    OutputState, PlayerReport, Retired, spread_stereo,
};

const STEREO: usize = 2;
const CHUNK_FRAMES: usize = 256;
pub const COMMAND_SLOTS: usize = 8;
pub const RETIRED_SLOTS: usize = COMMAND_SLOTS * 2;

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Default)]
pub struct Shared {
    pub live: Mutex<PlayerReport>,
    pub status: Mutex<(OutputState, Option<OutputNotice>)>,
    pub xruns: AtomicU32,
}

impl Shared {
    pub fn report(&self) -> PlayerReport {
        let (state, notice) = *lock(&self.status);
        if state != OutputState::Live {
            return PlayerReport {
                output: OutputReport::without_measures(state),
                ..PlayerReport::default()
            };
        }
        let mut report = *lock(&self.live);
        report.output.state = state;
        report.output.notice = notice;
        report
    }

    pub fn frames(&self) -> u64 {
        lock(&self.live).metrics.map_or(0, |m| m.frames_rendered)
    }
}

pub struct Ports<C, R> {
    pub commands: C,
    pub retired: R,
}

pub type ControlPorts = Ports<SyncSender<AudioCommand>, Receiver<Retired>>;
pub type RenderPorts = Ports<Receiver<AudioCommand>, SyncSender<Retired>>;

pub fn ports() -> (ControlPorts, RenderPorts) {
    let (commands, inbox) = mpsc::sync_channel(COMMAND_SLOTS);
    let (outbox, retired) = mpsc::sync_channel(RETIRED_SLOTS);
    let render = Ports {
        commands: inbox,
        retired: outbox,
    };
    (Ports { commands, retired }, render)
}

pub struct Renderer {
    player: AudioPlayer,
    ports: RenderPorts,
    returning: Option<Retired>,
    shared: Arc<Shared>,
    load: LoadMeter,
    stereo: [f32; CHUNK_FRAMES * STEREO],
    channels: NonZeroU8,
}

impl Renderer {
    pub fn new(
        ports: RenderPorts,
        shared: Arc<Shared>,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Self, OutputFault> {
        let player = AudioPlayer::new(sample_rate);
        let channels = u8::try_from(channels).ok().and_then(NonZeroU8::new);
        let followed = channels.filter(|_| player.sample_rate() == sample_rate);
        let channels = followed.ok_or(OutputFault::UnsupportedConfig)?;
        Ok(Self {
            player,
            ports,
            returning: None,
            shared,
            load: LoadMeter::new(sample_rate),
            stereo: [0.0; CHUNK_FRAMES * STEREO],
            channels,
        })
    }

    pub fn fill(&mut self, data: &mut [f32], latency: Option<Duration>) {
        let start = Instant::now();
        while self.hand_back()
            && let Ok(command) = self.ports.commands.try_recv()
        {
            self.returning = self.player.apply(command).map(Retired::Sequence);
        }
        let channels = usize::from(self.channels.get());
        for chunk in data.chunks_mut(CHUNK_FRAMES * channels) {
            let stereo = &mut self.stereo[..chunk.len() / channels * STEREO];
            self.player.render(stereo);
            spread_stereo(stereo, chunk, channels);
        }
        self.hand_back();
        self.load.record(start.elapsed(), data.len() / channels);
        self.publish(latency);
    }

    fn hand_back(&mut self) -> bool {
        while let Some(sound) = self.returning.take().or_else(|| self.player.take_retired()) {
            if let Err(TrySendError::Full(sound) | TrySendError::Disconnected(sound)) =
                self.ports.retired.try_send(sound)
            {
                self.returning = Some(sound);
                return false;
            }
        }
        true
    }

    fn publish(&self, latency: Option<Duration>) {
        let mut report = self.player.report();
        if let Some(metrics) = report.metrics.as_mut() {
            metrics.output_channels = self.channels.get();
        }
        report.output.load = self.load.load();
        report.output.latency_us = latency
            .and_then(|delay| u32::try_from(delay.as_micros()).ok())
            .ok_or(MeasureGap::NoTimestamp);
        if let Ok(mut live) = self.shared.live.try_lock() {
            *live = report;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn renderer(sample_rate: u32, channels: u16) -> Result<(Renderer, Arc<Shared>), OutputFault> {
        let shared = Arc::new(Shared::default());
        *lock(&shared.status) = (OutputState::Live, None);
        let renderer = Renderer::new(ports().1, Arc::clone(&shared), sample_rate, channels)?;
        Ok((renderer, shared))
    }

    #[test]
    fn the_output_rate_counts_the_channels_of_the_device() -> Result<(), OutputFault> {
        for (channels, bits_per_second) in [(1, 1_536_000), (2, 3_072_000), (6, 9_216_000)] {
            let (mut renderer, shared) = renderer(RATE, channels)?;
            let mut buffer = vec![0.0; 480 * usize::from(channels)];
            renderer.fill(&mut buffer, None);
            let first = shared.report();
            renderer.fill(&mut buffer, None);
            assert_eq!(shared.frames(), 960, "{channels} channels");
            let rates = shared.report().rates_since(&first);
            let written = rates.map(|rates| rates.output_bits_per_second);
            assert_eq!(written, Some(bits_per_second), "{channels} channels");
        }
        Ok(())
    }

    #[test]
    fn a_rate_or_a_channel_count_that_cannot_be_followed_is_refused() {
        for (sample_rate, channels, followed) in [
            (8_000, 1, true),
            (192_000, 255, true),
            (7_999, 2, false),
            (192_001, 2, false),
            (RATE, 0, false),
            (RATE, 256, false),
        ] {
            let refused = renderer(sample_rate, channels).err();
            let expected = (!followed).then_some(OutputFault::UnsupportedConfig);
            assert_eq!(refused, expected, "{sample_rate} Hz {channels} channels");
        }
    }

    #[test]
    fn one_second_of_sound_publishes_the_load() -> Result<(), OutputFault> {
        let (mut renderer, shared) = renderer(RATE, 2)?;
        let mut buffer = vec![0.0; 24_000 * STEREO];
        renderer.fill(&mut buffer, None);
        assert_eq!(shared.report().output.load, Err(MeasureGap::FirstWindow));
        renderer.fill(&mut buffer, None);
        let load = shared.report().output.load;
        assert!(load.is_ok_and(|load| load.mean_ppm > 0 && load.max_ppm >= load.mean_ppm));
        Ok(())
    }
}
