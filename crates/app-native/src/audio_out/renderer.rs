use std::sync::atomic::AtomicU32;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use playdqmj1_audio::{
    AudioCommand, AudioPlayer, LoadMeter, MeasureGap, OutputFault, OutputNotice, OutputReport,
    OutputState, PlayerReport, PreparedSequence, spread_stereo,
};

const STEREO: usize = 2;
const CHUNK_FRAMES: usize = 256;
pub const COMMAND_SLOTS: usize = 8;
const RETIRED_SLOTS: usize = COMMAND_SLOTS * 2;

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

type RetiredSequence = Arc<PreparedSequence>;
pub type ControlPorts = Ports<SyncSender<AudioCommand>, Receiver<RetiredSequence>>;
pub type RenderPorts = Ports<Receiver<AudioCommand>, SyncSender<RetiredSequence>>;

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
    shared: Arc<Shared>,
    load: LoadMeter,
    stereo: [f32; CHUNK_FRAMES * STEREO],
    channels: usize,
}

impl Renderer {
    pub fn new(
        ports: RenderPorts,
        shared: Arc<Shared>,
        sample_rate: u32,
        channels: u16,
    ) -> Result<Self, OutputFault> {
        let player = AudioPlayer::new(sample_rate);
        if player.sample_rate() != sample_rate {
            return Err(OutputFault::UnsupportedConfig);
        }
        Ok(Self {
            player,
            ports,
            shared,
            load: LoadMeter::new(sample_rate),
            stereo: [0.0; CHUNK_FRAMES * STEREO],
            channels: usize::from(channels).max(1),
        })
    }

    pub fn fill(&mut self, data: &mut [f32], latency: Option<Duration>) {
        let start = Instant::now();
        while let Ok(command) = self.ports.commands.try_recv() {
            if let Some(retired) = self.player.apply(command) {
                drop(self.ports.retired.try_send(retired));
            }
        }
        for chunk in data.chunks_mut(CHUNK_FRAMES * self.channels) {
            let stereo = &mut self.stereo[..chunk.len() / self.channels * STEREO];
            self.player.render(stereo);
            spread_stereo(stereo, chunk, self.channels);
        }
        self.load
            .record(start.elapsed(), data.len() / self.channels);
        self.publish(latency);
    }

    fn publish(&self, latency: Option<Duration>) {
        let mut report = self.player.report();
        report.output.load = self.load.load();
        report.output.latency_us = latency
            .and_then(|delay| u32::try_from(delay.as_micros()).ok())
            .ok_or(MeasureGap::NoTimestamp);
        if let Ok(mut live) = self.shared.live.try_lock() {
            *live = report;
        }
    }
}
