use crate::diagnostics::measure::GpuReading;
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
    pub cpu_ms: f32,
    pub gpu_frames: u32,
    pub gpu_ms: Option<f32>,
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
    pub cpu_ms: f32,
    pub gpu: GpuReading,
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
    entries: [Option<OptionCost>; CONFIGURATIONS],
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
        let gpu_ms = frame.gpu.ms.ok().filter(|_| fresh);
        if conditions != self.conditions {
            self.entries = [None; CONFIGURATIONS];
            self.conditions = conditions;
            self.active = None;
        }
        let configuration = configuration(settings);
        if self.settle(configuration, frame) {
            let entry = &mut self.entries[configuration];
            *entry = Some(averaged(*entry, frame.cpu_ms, gpu_ms));
        }
    }

    pub fn get(&self, settings: Settings) -> Option<OptionCost> {
        self.entries[configuration(settings)]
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

fn averaged(previous: Option<OptionCost>, cpu_ms: f32, gpu_ms: Option<f32>) -> OptionCost {
    let mut cost = previous.unwrap_or(OptionCost {
        frames: 0,
        cpu_ms,
        gpu_frames: 0,
        gpu_ms: None,
    });
    cost.frames = cost.frames.saturating_add(1);
    cost.cpu_ms = smoothed(cost.cpu_ms, cpu_ms, cost.frames);
    if let Some(gpu) = gpu_ms {
        cost.gpu_frames = cost.gpu_frames.saturating_add(1);
        cost.gpu_ms = Some(smoothed(cost.gpu_ms.unwrap_or(gpu), gpu, cost.gpu_frames));
    }
    cost
}

fn smoothed(mean: f32, value: f32, count: u32) -> f32 {
    mean + (value - mean) / count.min(SMOOTHING_FRAMES) as f32
}
