use crate::diagnostics::measure::{GpuReading, Reading, cause, in_mean, measured_ms};
use crate::settings::{SettingKind, Settings};

pub const SETTLE_FRAMES: u32 = 30;
pub const SETTLE_MS: f32 = 500.0;
const SMOOTHING_FRAMES: u32 = 120;
const CONFIGURATIONS: usize = SettingKind::Display.changes().len()
    * SettingKind::Quality.changes().len()
    * SettingKind::Vsync.changes().len();

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OptionCost {
    pub frames: u32,
    pub cpu_ms: Reading,
    pub gpu_frames: u32,
    pub gpu_ms: Reading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CostConditions {
    pub rom: u32,
    pub model: Option<usize>,
    pub surface: (u32, u32),
    pub debug_text: bool,
    pub debug_graphs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameCost {
    pub frame_index: u64,
    pub dt_ms: f32,
    pub cpu_ms: Reading,
    pub gpu: GpuReading,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Mean {
    count: u32,
    ms: f32,
    gap: &'static str,
}

impl Mean {
    const EMPTY: Self = Self {
        count: 0,
        ms: 0.0,
        gap: cause::PENDING,
    };

    fn add(&mut self, share: Reading) {
        match share {
            Ok(ms) => {
                self.count = self.count.saturating_add(1);
                self.ms += (ms - self.ms) / self.count.min(SMOOTHING_FRAMES) as f32;
            }
            Err(cause) => self.gap = cause,
        }
    }

    fn reading(self) -> Reading {
        if self.count == 0 {
            Err(self.gap)
        } else {
            measured_ms(self.ms)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Means {
    cpu: Mean,
    gpu: Mean,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ActiveConfiguration {
    configuration: usize,
    frame_index: u64,
    frames: u32,
    elapsed_ms: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CostTable {
    entries: [Option<Means>; CONFIGURATIONS],
    conditions: CostConditions,
    active: Option<ActiveConfiguration>,
    last_gpu_sample: u64,
}

impl Default for CostTable {
    fn default() -> Self {
        Self {
            entries: [None; CONFIGURATIONS],
            conditions: CostConditions::default(),
            active: None,
            last_gpu_sample: 0,
        }
    }
}

impl CostTable {
    pub fn record(&mut self, settings: Settings, conditions: CostConditions, frame: FrameCost) {
        let fresh = frame.gpu.sample != self.last_gpu_sample;
        self.last_gpu_sample = frame.gpu.sample;
        if conditions != self.conditions {
            self.entries = [None; CONFIGURATIONS];
            self.conditions = conditions;
            self.active = None;
        }
        let configuration = configuration(settings);
        if self.settle(configuration, frame) {
            let means = self.entries[configuration].get_or_insert(Means {
                cpu: Mean::EMPTY,
                gpu: Mean::EMPTY,
            });
            means.cpu.add(in_mean(frame.cpu_ms));
            let gpu = in_mean(frame.gpu.ms);
            if fresh || gpu.is_err() {
                means.gpu.add(gpu);
            }
        }
    }

    pub fn get(&self, settings: Settings) -> Option<OptionCost> {
        self.entries[configuration(settings)].map(|means| OptionCost {
            frames: means.cpu.count,
            cpu_ms: means.cpu.reading(),
            gpu_frames: means.gpu.count,
            gpu_ms: means.gpu.reading(),
        })
    }

    fn settle(&mut self, configuration: usize, frame: FrameCost) -> bool {
        let previous = self.active.filter(|active| {
            active.configuration == configuration
                && active.frame_index.checked_add(1) == Some(frame.frame_index)
        });
        let (frames, elapsed_ms) = previous.map_or((0, 0.0), |a| (a.frames, a.elapsed_ms));
        let settled = frames >= SETTLE_FRAMES && elapsed_ms >= SETTLE_MS;
        self.active = Some(ActiveConfiguration {
            configuration,
            frame_index: frame.frame_index,
            frames: frames.saturating_add(1),
            elapsed_ms: if previous.is_some() {
                elapsed_ms + frame.dt_ms
            } else {
                0.0
            },
        });
        settled
    }
}

fn configuration(settings: Settings) -> usize {
    SettingKind::RENDERING.into_iter().fold(0, |index, kind| {
        let changes = kind.changes();
        let value = settings.value_id(kind);
        let position = changes
            .iter()
            .position(|change| change.value_id() == value)
            .unwrap_or(0);
        index * changes.len() + position
    })
}
