use crate::diagnostics::{Reading, cause, in_mean};

const CALLBACKS: usize = 31;
const LONGEST_MS: f32 = 1_000.0 / 24.0;
const SHORTEST_MS: f32 = 1.0;
const STEADY: f32 = 0.05;
const SLOWER_READINGS: u32 = 40;
const IDLE_SHARE: f32 = 0.45;
pub const USUAL_SCREEN_MS: f32 = 1_000.0 / 60.0;

pub fn longest_work_ms(cpu_ms: Reading, gpu_ms: Reading) -> Option<f32> {
    let (cpu_ms, gpu_ms) = (in_mean(cpu_ms).ok()?, in_mean(gpu_ms).ok()?);
    Some(cpu_ms.max(gpu_ms))
}

fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slowness {
    Screen,
    Work,
    Unmeasured,
}

#[derive(Debug, Clone, Default)]
pub struct ScreenRate {
    intervals_ms: Vec<f32>,
    works_ms: Vec<f32>,
    known_ms: Option<f32>,
    slower: Option<(f32, u32)>,
}

impl ScreenRate {
    pub fn follow(&mut self, interval_ms: f32, work_ms: Option<f32>) {
        if !(SHORTEST_MS..=LONGEST_MS).contains(&interval_ms) {
            self.intervals_ms.clear();
            self.works_ms.clear();
            return;
        }
        self.intervals_ms.push(interval_ms);
        self.works_ms.extend(work_ms);
        if self.intervals_ms.len() < CALLBACKS {
            return;
        }
        let interval_ms = median(&mut self.intervals_ms);
        let slowness = self.slowness(interval_ms);
        self.intervals_ms.clear();
        self.works_ms.clear();
        self.read(interval_ms, slowness);
    }

    fn slowness(&mut self, interval_ms: f32) -> Slowness {
        if self.works_ms.len() * 2 <= CALLBACKS {
            Slowness::Unmeasured
        } else if median(&mut self.works_ms) < interval_ms * IDLE_SHARE {
            Slowness::Screen
        } else {
            Slowness::Work
        }
    }

    fn read(&mut self, interval_ms: f32, slowness: Slowness) {
        let least_ms = self.known_ms.unwrap_or(USUAL_SCREEN_MS);
        if interval_ms <= least_ms * (1.0 + STEADY) {
            self.known_ms = Some(self.known_ms.map_or(interval_ms, |ms| ms.min(interval_ms)));
            self.slower = None;
            return;
        }
        match slowness {
            Slowness::Unmeasured => {}
            Slowness::Work => self.slower = None,
            Slowness::Screen if self.known_ms.is_none() => self.known_ms = Some(interval_ms),
            Slowness::Screen => self.count(interval_ms),
        }
    }

    fn count(&mut self, interval_ms: f32) {
        let is_same = |ms: f32| (interval_ms / ms - 1.0).abs() < STEADY;
        let (ms, count) = match self.slower {
            Some((ms, count)) if is_same(ms) => (ms.min(interval_ms), count + 1),
            _ => (interval_ms, 1),
        };
        if count >= SLOWER_READINGS {
            self.known_ms = Some(ms);
            self.slower = None;
        } else {
            self.slower = Some((ms, count));
        }
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }

    pub fn hertz(&self) -> Reading {
        self.known_ms.map(|ms| 1_000.0 / ms).ok_or(cause::PENDING)
    }
}
