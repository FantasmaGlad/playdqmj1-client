use crate::cadence::FrameLimit;
use crate::diagnostics::{Reading, cause};
use crate::patience::Patience;
use crate::resolution::Scale;
use crate::screen_rate::USUAL_SCREEN_MS;
use crate::settings::{Settings, VsyncMode};

const WINDOW_MS: f32 = 500.0;
const WINDOW_FRAMES: u32 = 16;
const LEAST_READINGS: usize = 8;
const MOST_READINGS: usize = 256;
const SETTLE_FRAMES: u32 = 8;
const MISSED: f32 = 1.02;
const GPU_BOUND: f32 = 0.9;
const COMFORT: f32 = 0.75;
const LEAST_GAIN: f32 = 0.95;
const WINDOWS_WITHOUT_GPU: u32 = 8;

pub fn target_ms(settings: Settings, follows_screen: bool, refresh_hz: Reading) -> Reading {
    let screen = match refresh_hz {
        Err(cause::PENDING) => Ok(USUAL_SCREEN_MS),
        refresh_hz => refresh_hz.map(|hz| 1_000.0 / hz),
    };
    match (settings.vsync, settings.limit) {
        (_, FrameLimit::Stable | FrameLimit::Unlimited) => screen,
        (VsyncMode::Unlocked, limit) if !follows_screen => limit_ms(limit).map_or(screen, Ok),
        (_, limit) => screen.map(|ms| limit_ms(limit).map_or(ms, |limit| limit.max(ms))),
    }
}

fn limit_ms(limit: FrameLimit) -> Option<f32> {
    limit.period().map(|period| period.as_secs_f32() * 1_000.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FrameLoad {
    pub period_ms: f32,
    pub cpu_ms: Option<f32>,
    pub gpu_ms: Option<f32>,
    pub idle_ms: f32,
    pub blocked_ms: f32,
    pub is_gpu_due: bool,
}

#[derive(Debug)]
struct Window {
    frames: u32,
    elapsed_ms: f32,
    cpu_frames: u32,
    cpu_total_ms: f32,
    gpu_seen: usize,
    gpu_ms: Vec<f32>,
}

impl Window {
    fn new() -> Self {
        Self {
            frames: 0,
            elapsed_ms: 0.0,
            cpu_frames: 0,
            cpu_total_ms: 0.0,
            gpu_seen: 0,
            gpu_ms: Vec::with_capacity(MOST_READINGS),
        }
    }

    fn clear(&mut self) {
        self.frames = 0;
        self.elapsed_ms = 0.0;
        self.cpu_frames = 0;
        self.cpu_total_ms = 0.0;
        self.gpu_seen = 0;
        self.gpu_ms.clear();
    }

    fn add(&mut self, frame: FrameLoad) {
        self.frames += 1;
        self.elapsed_ms += frame.period_ms;
        if let Some(ms) = frame.cpu_ms {
            self.cpu_frames += 1;
            self.cpu_total_ms += ms;
        }
        if let Some(ms) = frame.gpu_ms {
            if self.gpu_ms.len() < MOST_READINGS {
                self.gpu_ms.push(ms);
            } else {
                self.gpu_ms[self.gpu_seen % MOST_READINGS] = ms;
            }
            self.gpu_seen += 1;
        }
    }

    fn is_full(&self) -> bool {
        self.elapsed_ms >= WINDOW_MS && self.frames >= WINDOW_FRAMES
    }

    fn period_ms(&self) -> f32 {
        self.elapsed_ms / self.frames as f32
    }

    fn cpu_ms(&self) -> Option<f32> {
        (self.cpu_frames * 2 > self.frames).then_some(self.cpu_total_ms / self.cpu_frames as f32)
    }

    fn gpu_ms(&mut self) -> Option<f32> {
        if self.gpu_ms.len() < LEAST_READINGS {
            return None;
        }
        self.gpu_ms.sort_by(f32::total_cmp);
        Some(self.gpu_ms[self.gpu_ms.len() / 2])
    }
}

#[derive(Debug)]
pub struct AutoResolution {
    scale: Scale,
    window: Window,
    settling: u32,
    missing: bool,
    suspected: bool,
    patience: Patience,
    before_fall_ms: Option<f32>,
    vain: Option<Patience>,
    unseen: u32,
}

impl Default for AutoResolution {
    fn default() -> Self {
        Self {
            scale: Scale::Whole,
            window: Window::new(),
            settling: SETTLE_FRAMES,
            missing: false,
            suspected: false,
            patience: Patience::default(),
            before_fall_ms: None,
            vain: None,
            unseen: 0,
        }
    }
}

impl AutoResolution {
    pub const fn scale(&self) -> Scale {
        self.scale
    }

    pub fn needs_gpu(&self) -> bool {
        self.missing || self.scale < Scale::Whole || self.is_blind()
    }

    pub const fn is_blind(&self) -> bool {
        self.unseen >= WINDOWS_WITHOUT_GPU
    }

    pub const fn see(&mut self) {
        self.unseen = 0;
    }

    pub fn rearm(&mut self) {
        self.settle();
        self.missing = false;
        self.suspected = false;
        self.patience = Patience::default();
        self.before_fall_ms = None;
        self.vain = None;
    }

    pub fn reset(&mut self) {
        self.scale = Scale::Whole;
        self.rearm();
    }

    fn settle(&mut self) {
        self.window.clear();
        self.settling = SETTLE_FRAMES;
        self.patience.restart();
    }

    pub fn observe(&mut self, target_ms: f32, frame: FrameLoad) {
        if !(frame.period_ms.is_finite() && frame.period_ms > 0.0) {
            self.settle();
            return;
        }
        if self.settling > 0 {
            self.settling -= 1;
            return;
        }
        self.window.add(frame);
        if self.window.is_full() {
            if self.loses_sight() {
                self.reset();
            } else {
                self.judge(target_ms);
            }
            self.window.clear();
        }
    }

    fn loses_sight(&mut self) -> bool {
        if self.window.gpu_seen > 0 {
            self.see();
        } else if self.scale < Scale::Whole {
            self.unseen += 1;
        }
        self.is_blind()
    }

    fn judge(&mut self, target_ms: f32) {
        let gpu_ms = self.window.gpu_ms();
        let period_ms = self.window.period_ms();
        let elapsed_ms = self.window.elapsed_ms;
        let vain = self.vain.as_mut();
        let may_fall = vain.is_none_or(|delay| delay.rests(elapsed_ms));
        if let Some((before, after)) = self.before_fall_ms.zip(gpu_ms) {
            self.before_fall_ms = None;
            if after > before * LEAST_GAIN {
                self.cancel_fall();
                return;
            }
            self.vain = None;
        }
        if period_ms > target_ms * MISSED {
            self.patience.restart();
            let bound = gpu_ms.zip(self.window.cpu_ms());
            let longest = |gpu: f32| gpu / GPU_BOUND + target_ms;
            let is_gpu = bound.is_some_and(|(gpu, cpu)| {
                gpu >= target_ms * GPU_BOUND && gpu > cpu && period_ms < longest(gpu)
            });
            let suspected = is_gpu || gpu_ms.is_none();
            let confirmed = core::mem::replace(&mut self.suspected, suspected) && is_gpu;
            self.missing = true;
            if let Some(lower) = self.scale.lower().filter(|_| confirmed && may_fall) {
                self.before_fall_ms = gpu_ms;
                self.fall_to(lower);
            }
            return;
        }
        self.missing = false;
        self.suspected = false;
        let higher = self.scale.higher().filter(|scale| *scale <= Scale::Whole);
        let rests = gpu_ms.zip(higher).is_some_and(|(gpu, higher)| {
            gpu * higher.pixels() / self.scale.pixels() <= target_ms * COMFORT
        });
        if !rests {
            self.patience.restart();
            return;
        }
        let rested = self.patience.rests(elapsed_ms);
        if let Some(higher) = higher.filter(|_| rested) {
            self.scale = higher;
            self.before_fall_ms = None;
            self.patience.rise();
            self.settle();
        }
    }

    fn fall_to(&mut self, lower: Scale) {
        self.scale = lower;
        self.patience.fall();
        self.settle();
    }

    fn cancel_fall(&mut self) {
        self.vain = Some(self.vain.map_or_else(Patience::default, |mut delay| {
            delay.rise();
            delay.fall();
            delay
        }));
        self.suspected = false;
        self.scale = self.scale.higher().unwrap_or(self.scale);
        self.settle();
    }
}
