use crate::cadence::FrameLimit;
use crate::diagnostics::measure::Reading;
use crate::format::PictureFormat;
use crate::resolution::Resolution;
use crate::settings::{DisplayMode, QualityPreset, Settings, VsyncMode};

pub const SETTLE_FRAMES: u32 = 30;
pub const SETTLE_MS: f32 = 500.0;
const SMOOTHING_FRAMES: u32 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PeriodConditions {
    pub rom: u32,
    pub model: Option<usize>,
    pub surface: (u32, u32),
    pub display: DisplayMode,
    pub format: PictureFormat,
    pub quality: QualityPreset,
    pub resolution: Resolution,
    pub limit: FrameLimit,
    pub debug_text: bool,
    pub debug_graphs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Mean {
    count: u32,
    ms: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Active {
    vsync: VsyncMode,
    frame_index: u64,
    frames: u32,
    elapsed_ms: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FramePeriods {
    means: [Mean; VsyncMode::ALL.len()],
    conditions: PeriodConditions,
    active: Option<Active>,
}

const fn slot(vsync: VsyncMode) -> usize {
    match vsync {
        VsyncMode::Auto => 0,
        VsyncMode::Unlocked => 1,
    }
}

impl FramePeriods {
    pub fn record(
        &mut self,
        settings: Settings,
        conditions: PeriodConditions,
        frame_index: u64,
        period_ms: Reading,
    ) {
        if conditions != self.conditions {
            *self = Self {
                conditions,
                ..Self::default()
            };
        }
        let settled = self.settle(settings.vsync, frame_index, period_ms);
        let Some(ms) = period_ms.ok().filter(|_| settled) else {
            return;
        };
        let mean = &mut self.means[slot(settings.vsync)];
        mean.count = mean.count.saturating_add(1);
        mean.ms += (ms - mean.ms) / mean.count.min(SMOOTHING_FRAMES) as f32;
    }

    pub fn get(&self, vsync: VsyncMode) -> Option<f32> {
        let mean = self.means[slot(vsync)];
        (mean.count > 0).then_some(mean.ms)
    }

    fn settle(&mut self, vsync: VsyncMode, frame_index: u64, period_ms: Reading) -> bool {
        let previous = self.active.filter(|active| {
            active.vsync == vsync && active.frame_index.checked_add(1) == Some(frame_index)
        });
        let (frames, elapsed_ms) = previous.map_or((0, 0.0), |a| (a.frames, a.elapsed_ms));
        self.active = Some(Active {
            vsync,
            frame_index,
            frames: frames.saturating_add(1),
            elapsed_ms: previous.map_or(0.0, |_| elapsed_ms + period_ms.unwrap_or_default()),
        });
        frames >= SETTLE_FRAMES && elapsed_ms >= SETTLE_MS
    }
}
