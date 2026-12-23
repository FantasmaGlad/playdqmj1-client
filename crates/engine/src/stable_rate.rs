use crate::auto_resolution::FrameLoad;
use crate::cadence::{FrameRate, MAX_RATE};
use crate::patience::Patience;

const WINDOW_MS: f32 = 500.0;
const WINDOW_FRAMES: u32 = 100;
const LEAST_READINGS: u32 = 25;
const SETTLE_FRAMES: u32 = 8;
const MARGIN: f32 = 1.25;
const GAP: f32 = 1.25;
const FULL: f32 = 0.95;
const LATE: f32 = 1.5;
const FRAMES_PER_DEAR: u32 = 100;
const FRAMES_PER_LATE: u32 = 50;
const FRAMES_PER_USUAL: u32 = 2;
const SLOWER: f32 = 1.1;
const SHORTEST_MS: f32 = 1_000.0 / MAX_RATE as f32;
const LEAST_COST_MS: f32 = 0.01;
const CLASSES_PER_DOUBLE: f32 = 16.0;
const CLASSES: usize = 273;

#[derive(Debug, Clone, PartialEq)]
struct FrameCosts {
    classes: [u32; CLASSES],
    count: u32,
}

impl Default for FrameCosts {
    fn default() -> Self {
        Self {
            classes: [0; CLASSES],
            count: 0,
        }
    }
}

impl FrameCosts {
    fn add(&mut self, ms: f32) {
        let doubles = (ms.max(LEAST_COST_MS) / LEAST_COST_MS).log2();
        let class = (doubles * CLASSES_PER_DOUBLE).ceil() as usize;
        self.classes[class.min(CLASSES - 1)] += 1;
        self.count += 1;
    }

    fn of_all_but_one_in(&self, share: u32) -> Option<f32> {
        if self.count < LEAST_READINGS {
            return None;
        }
        let mut above = (self.count / share).max(1);
        for (class, count) in self.classes.iter().enumerate().rev() {
            if *count > above {
                return Some(LEAST_COST_MS * (class as f32 / CLASSES_PER_DOUBLE).exp2());
            }
            above -= count;
        }
        None
    }
}

#[derive(Debug, Default)]
struct Window {
    frames: u32,
    late: u32,
    elapsed_ms: f32,
    busy_ms: f32,
    periods: FrameCosts,
    reached: FrameCosts,
    cpu: FrameCosts,
    gpu: FrameCosts,
}

impl Window {
    fn is_full(&self) -> bool {
        self.elapsed_ms >= WINDOW_MS && self.frames >= WINDOW_FRAMES
    }

    fn usual_ms(&self) -> Option<f32> {
        self.reached.of_all_but_one_in(FRAMES_PER_USUAL)
    }
}

#[derive(Debug, Default)]
pub struct StableRate {
    period_ms: Option<f32>,
    window: Window,
    settling: u32,
    gpu_ms: Option<f32>,
    patience: Patience,
}

impl StableRate {
    pub fn period_ms(&self, floor_ms: f32) -> f32 {
        self.period_ms.map_or(floor_ms, |ms| ms.min(floor_ms))
    }

    pub fn rate(&self, floor_ms: f32) -> Option<FrameRate> {
        let period_ms = self.period_ms(floor_ms);
        if period_ms < floor_ms {
            FrameRate::nearest(1_000.0 / period_ms)
        } else {
            FrameRate::at_least(1_000.0 / floor_ms)
        }
    }

    pub const fn is_gpu_timed(&self) -> bool {
        self.gpu_ms.is_some()
    }

    pub fn rearm(&mut self) {
        self.settle();
        self.gpu_ms = None;
        self.patience = Patience::default();
    }

    pub fn wait_at_the_floor(&mut self) {
        if self.period_ms.take().is_some() || self.window.frames > 0 {
            self.settle();
            self.patience.restart();
        }
    }

    fn settle(&mut self) {
        self.window = Window::default();
        self.settling = SETTLE_FRAMES;
    }

    pub fn observe(&mut self, floor_ms: f32, frame: FrameLoad) {
        if !(frame.period_ms.is_finite() && frame.period_ms > 0.0) {
            return;
        }
        let latest_ms = self.period_ms(floor_ms) * LATE;
        let blocked_ms = self.gpu_ms.map_or(0.0, |_| frame.blocked_ms);
        if frame.idle_ms > latest_ms || blocked_ms > floor_ms {
            return;
        }
        if self.settling > 0 {
            self.settling -= 1;
            return;
        }
        let busy_ms = frame.period_ms - frame.idle_ms - blocked_ms;
        let late = busy_ms > latest_ms;
        let busy_ms = busy_ms.max(self.period_ms(floor_ms));
        let window = &mut self.window;
        window.frames += 1;
        window.late += u32::from(late);
        window.elapsed_ms += frame.period_ms;
        window.busy_ms += busy_ms;
        window.periods.add(busy_ms);
        window.reached.add(frame.period_ms);
        if let Some(ms) = frame.cpu_ms {
            window.cpu.add(ms);
        }
        if let Some(ms) = frame.gpu_ms {
            window.gpu.add(ms);
        }
        if window.is_full() {
            let window = core::mem::take(&mut self.window);
            self.judge(floor_ms, &window, frame.is_gpu_due);
        }
    }

    fn judge(&mut self, floor_ms: f32, window: &Window, is_gpu_due: bool) {
        self.gpu_ms = window
            .gpu
            .of_all_but_one_in(FRAMES_PER_DEAR)
            .or(self.gpu_ms);
        let period_ms = self.period_ms(floor_ms);
        let costs = [window.cpu.of_all_but_one_in(FRAMES_PER_DEAR), self.gpu_ms];
        let Some(cost_ms) = costs.into_iter().flatten().reduce(f32::max) else {
            return;
        };
        let wanted_ms = (cost_ms * MARGIN).max(SHORTEST_MS);
        let is_unknown = is_gpu_due && self.gpu_ms.is_none();
        if cost_ms > period_ms * FULL {
            self.fall_to(wanted_ms, floor_ms);
        } else if window.late * FRAMES_PER_LATE > window.frames {
            let reached_ms = window.busy_ms / window.frames as f32;
            let usual_ms = window.periods.of_all_but_one_in(FRAMES_PER_LATE);
            let slower_ms = [
                reached_ms * SLOWER,
                period_ms * MARGIN,
                usual_ms.unwrap_or_default() / LATE,
            ];
            self.fall_to(slower_ms.into_iter().fold(wanted_ms, f32::max), floor_ms);
        } else if let Some(usual_ms) = window.usual_ms().filter(|ms| *ms > period_ms * SLOWER) {
            self.fall_to(wanted_ms.max(usual_ms * SLOWER), floor_ms);
        } else if is_unknown || wanted_ms * GAP > period_ms {
            self.patience.restart();
        } else if self.patience.rests(window.elapsed_ms) {
            self.period_ms = Some(wanted_ms);
            self.patience.rise();
            self.settle();
        }
    }

    fn fall_to(&mut self, period_ms: f32, floor_ms: f32) {
        if self.period_ms(floor_ms) < floor_ms {
            self.period_ms = Some(period_ms);
            self.patience.fall();
            self.settle();
        }
        self.patience.restart();
    }
}
