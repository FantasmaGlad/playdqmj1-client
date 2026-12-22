use core::time::Duration;

const FIRST_RETRY: Duration = Duration::from_millis(250);
const LONGEST_RETRY: Duration = Duration::from_secs(8);
const STALL: Duration = Duration::from_secs(2);
const PPM: u64 = 1_000_000;
const FIRST_FAULT: u32 = 2;
pub(crate) const OUTPUT_WORDS: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFault {
    NoDevice,
    DeviceUnavailable,
    DeviceBusy,
    HostUnavailable,
    PermissionDenied,
    UnsupportedConfig,
    StreamFailed,
    Stalled,
}

impl OutputFault {
    pub const ALL: [Self; 8] = [
        Self::NoDevice,
        Self::DeviceUnavailable,
        Self::DeviceBusy,
        Self::HostUnavailable,
        Self::PermissionDenied,
        Self::UnsupportedConfig,
        Self::StreamFailed,
        Self::Stalled,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::NoDevice => "no_default_device",
            Self::DeviceUnavailable => "device_unavailable",
            Self::DeviceBusy => "device_busy",
            Self::HostUnavailable => "host_unavailable",
            Self::PermissionDenied => "permission_denied",
            Self::UnsupportedConfig => "unsupported_config",
            Self::StreamFailed => "stream_failed",
            Self::Stalled => "stream_stalled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputState {
    #[default]
    Closed,
    Live,
    Down(OutputFault),
}

impl OutputState {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Live => "live",
            Self::Down(fault) => fault.id(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputNotice {
    Rerouted,
    RealtimeDenied,
}

impl OutputNotice {
    const ALL: [Self; 2] = [Self::Rerouted, Self::RealtimeDenied];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Rerouted => "output_rerouted",
            Self::RealtimeDenied => "realtime_priority_denied",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureGap {
    OutputClosed,
    FirstWindow,
    NoTimestamp,
    NoWorkletClock,
}

impl MeasureGap {
    pub const ALL: [Self; 4] = [
        Self::OutputClosed,
        Self::FirstWindow,
        Self::NoTimestamp,
        Self::NoWorkletClock,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::OutputClosed => "output_closed",
            Self::FirstWindow => "first_window_incomplete",
            Self::NoTimestamp => "no_playback_timestamp",
            Self::NoWorkletClock => "no_clock_in_audio_worklet",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SynthesisLoad {
    pub mean_ppm: u32,
    pub max_ppm: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputReport {
    pub state: OutputState,
    pub notice: Option<OutputNotice>,
    pub load: Result<SynthesisLoad, MeasureGap>,
    pub latency_us: Result<u32, MeasureGap>,
}

impl OutputReport {
    pub const fn without_measures(state: OutputState) -> Self {
        Self {
            state,
            notice: None,
            load: Err(MeasureGap::OutputClosed),
            latency_us: Err(MeasureGap::OutputClosed),
        }
    }

    pub const fn worklet() -> Self {
        Self {
            state: OutputState::Live,
            notice: None,
            load: Err(MeasureGap::NoWorkletClock),
            latency_us: Err(MeasureGap::NoTimestamp),
        }
    }

    pub fn set_latency(&mut self, latency: Option<Duration>) {
        self.latency_us = latency
            .and_then(|delay| u32::try_from(delay.as_micros()).ok())
            .ok_or(MeasureGap::NoTimestamp);
    }

    pub(crate) fn to_words(self) -> [u32; OUTPUT_WORDS] {
        let state = match self.state {
            OutputState::Closed => 0,
            OutputState::Live => 1,
            OutputState::Down(fault) => FIRST_FAULT + fault as u32,
        };
        let notice = self.notice.map_or(0, |notice| 1 + notice as u32);
        let (load_gap, mean, max) = match self.load {
            Ok(load) => (0, load.mean_ppm, load.max_ppm),
            Err(gap) => (1 + gap as u32, 0, 0),
        };
        let (latency_gap, latency) = match self.latency_us {
            Ok(latency) => (0, latency),
            Err(gap) => (1 + gap as u32, 0),
        };
        [state, notice, load_gap, mean, max, latency_gap, latency]
    }

    pub(crate) fn from_words(words: [u32; OUTPUT_WORDS]) -> Option<Self> {
        let [
            state,
            notice,
            load_gap,
            mean_ppm,
            max_ppm,
            latency_gap,
            latency,
        ] = words;
        Some(Self {
            state: match state {
                0 => OutputState::Closed,
                1 => OutputState::Live,
                code => OutputState::Down(entry(&OutputFault::ALL, code - FIRST_FAULT)?),
            },
            notice: match notice {
                0 => None,
                code => Some(entry(&OutputNotice::ALL, code - 1)?),
            },
            load: match load_gap {
                0 => Ok(SynthesisLoad { mean_ppm, max_ppm }),
                code => Err(entry(&MeasureGap::ALL, code - 1)?),
            },
            latency_us: match latency_gap {
                0 => Ok(latency),
                code => Err(entry(&MeasureGap::ALL, code - 1)?),
            },
        })
    }
}

fn entry<T: Copy>(all: &[T], code: u32) -> Option<T> {
    all.get(usize::try_from(code).ok()?).copied()
}

impl Default for OutputReport {
    fn default() -> Self {
        Self::without_measures(OutputState::Closed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadMeter {
    sample_rate: u32,
    frames: u64,
    busy_ns: u64,
    max_ppm: u32,
    published: Result<SynthesisLoad, MeasureGap>,
}

impl LoadMeter {
    pub const fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            frames: 0,
            busy_ns: 0,
            max_ppm: 0,
            published: Err(MeasureGap::FirstWindow),
        }
    }

    pub fn record(&mut self, busy: Duration, frames: usize) {
        let busy_ns = u64::try_from(busy.as_nanos()).unwrap_or(u64::MAX);
        let frames = frames as u64;
        self.max_ppm = self.max_ppm.max(self.ppm(busy_ns, frames));
        self.busy_ns = self.busy_ns.saturating_add(busy_ns);
        self.frames += frames;
        if self.frames < u64::from(self.sample_rate) {
            return;
        }
        self.published = Ok(SynthesisLoad {
            mean_ppm: self.ppm(self.busy_ns, self.frames),
            max_ppm: self.max_ppm,
        });
        self.frames = 0;
        self.busy_ns = 0;
        self.max_ppm = 0;
    }

    pub const fn load(&self) -> Result<SynthesisLoad, MeasureGap> {
        self.published
    }

    fn ppm(&self, busy_ns: u64, frames: u64) -> u32 {
        let buffer_ns = frames * 1_000_000_000 / u64::from(self.sample_rate.max(1));
        busy_ns
            .saturating_mul(PPM)
            .checked_div(buffer_ns)
            .map_or(0, |ppm| u32::try_from(ppm).unwrap_or(u32::MAX))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recovery {
    state: OutputState,
    failures: u32,
    changed_at: Duration,
    frames: u64,
    progress_at: Duration,
}

impl Recovery {
    pub const fn new(now: Duration) -> Self {
        Self {
            state: OutputState::Closed,
            failures: 0,
            changed_at: now,
            frames: 0,
            progress_at: now,
        }
    }

    pub const fn state(&self) -> OutputState {
        self.state
    }

    pub const fn opened(&mut self, now: Duration) {
        self.state = OutputState::Live;
        self.changed_at = now;
        self.frames = 0;
        self.progress_at = now;
    }

    pub const fn failed(&mut self, fault: OutputFault, now: Duration) {
        self.state = OutputState::Down(fault);
        self.failures = self.failures.saturating_add(1);
        self.changed_at = now;
    }

    pub fn is_stalled(&mut self, frames: u64, now: Duration) -> bool {
        if self.state != OutputState::Live {
            return false;
        }
        if frames != self.frames {
            self.frames = frames;
            self.progress_at = now;
            if now.saturating_sub(self.changed_at) >= LONGEST_RETRY {
                self.failures = 0;
            }
        }
        now.saturating_sub(self.progress_at) >= STALL
    }

    pub fn until_retry(&self, now: Duration) -> Option<Duration> {
        let delay = match self.state {
            OutputState::Live => return None,
            OutputState::Closed => Duration::ZERO,
            OutputState::Down(_) => retry_delay(self.failures),
        };
        Some((self.changed_at + delay).saturating_sub(now))
    }
}

fn retry_delay(failures: u32) -> Duration {
    2u32.checked_pow(failures.saturating_sub(1))
        .and_then(|factor| FIRST_RETRY.checked_mul(factor))
        .map_or(LONGEST_RETRY, |delay| delay.min(LONGEST_RETRY))
}

pub fn spread_stereo(stereo: &[f32], data: &mut [f32], channels: usize) {
    let pairs = stereo.as_chunks::<2>().0;
    for (out, pair) in data.chunks_exact_mut(channels.max(1)).zip(pairs) {
        if out.len() == 1 {
            out[0] = f32::midpoint(pair[0], pair[1]);
        } else {
            out[..2].copy_from_slice(pair);
            out[2..].fill(0.0);
        }
    }
}
