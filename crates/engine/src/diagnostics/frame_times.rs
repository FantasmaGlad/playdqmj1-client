use std::collections::VecDeque;

use crate::diagnostics::measure::{Reading, cause, measured_ms};

const SLICES: usize = 6;
const SLICE_MS: f32 = 5_000.0;
pub const WINDOW_MS: f32 = SLICES as f32 * SLICE_MS;
const FINE_CLASSES: usize = 2_000;
const FINE_CLASS_MS: f32 = 0.02;
const FINE_LIMIT_MS: f32 = FINE_CLASSES as f32 * FINE_CLASS_MS;
const COARSE_CLASSES: usize = 961;
const CLASSES: usize = FINE_CLASSES + COARSE_CLASSES;
const MEAN_MS: f32 = 500.0;
const MEAN_PART_MS: f32 = 50.0;
pub const ONE_PERCENT_SAMPLES: usize = 100;
pub const POINT_ONE_PERCENT_SAMPLES: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FpsStats {
    pub mean: Reading,
    pub instant: Reading,
    pub min: f32,
    pub one_percent_low: Option<f32>,
    pub point_one_percent_low: Option<f32>,
    pub median_ms: f32,
    pub jitter_ms: Reading,
    pub samples: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct Slice {
    classes: [u16; CLASSES],
    samples: usize,
    longest_ms: f32,
    change_ms: f32,
    changes: u32,
}

impl Slice {
    const EMPTY: Self = Self {
        classes: [0; CLASSES],
        samples: 0,
        longest_ms: 0.0,
        change_ms: 0.0,
        changes: 0,
    };
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrameTimes {
    slices: Vec<Slice>,
    current: usize,
    elapsed_ms: f32,
    last_ms: Reading,
    presented: PresentedRate,
}

impl Default for FrameTimes {
    fn default() -> Self {
        Self {
            slices: vec![Slice::EMPTY; SLICES],
            current: 0,
            elapsed_ms: 0.0,
            last_ms: Err(cause::NO_FRAME),
            presented: PresentedRate::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
struct PresentedRate {
    parts: VecDeque<(u32, f32)>,
}

impl PresentedRate {
    fn add(&mut self, elapsed_ms: f32, is_presented: bool) {
        match self.parts.back_mut() {
            Some((count, ms)) if *ms < MEAN_PART_MS => {
                *count += u32::from(is_presented);
                *ms += elapsed_ms;
            }
            _ => self.parts.push_back((u32::from(is_presented), elapsed_ms)),
        }
        let mut total_ms = self.elapsed_ms();
        while let Some((_, oldest_ms)) = self.parts.front()
            && total_ms - oldest_ms >= MEAN_MS
        {
            total_ms -= oldest_ms;
            self.parts.pop_front();
        }
    }

    fn elapsed_ms(&self) -> f32 {
        self.parts.iter().map(|(_, ms)| ms).sum()
    }

    fn mean(&self) -> Reading {
        let elapsed_ms = self.elapsed_ms();
        let count: u32 = self.parts.iter().map(|(count, _)| count).sum();
        if elapsed_ms < MEAN_MS {
            Err(cause::NOT_ENOUGH_FRAMES)
        } else if count == 0 {
            Err(cause::NOT_PRESENTED)
        } else {
            Ok(count as f32 * 1_000.0 / elapsed_ms)
        }
    }
}

impl FrameTimes {
    pub fn mean_rate(&self) -> Reading {
        self.presented.mean()
    }

    pub fn present(&mut self, elapsed_ms: f32, is_presented: bool) {
        self.presented.add(elapsed_ms, is_presented);
    }

    pub fn push(&mut self, frame_ms: f32) {
        self.elapse(frame_ms);
        let change = self.last_ms.map(|last| (frame_ms - last).abs());
        self.last_ms = Ok(frame_ms);
        let slice = &mut self.slices[self.current];
        let class = &mut slice.classes[class_of(frame_ms)];
        if let Some(count) = class.checked_add(1) {
            *class = count;
            slice.samples += 1;
        }
        slice.longest_ms = slice.longest_ms.max(frame_ms);
        if let Ok(change) = change {
            slice.change_ms += change;
            slice.changes += 1;
        }
    }

    pub fn pause(&mut self, pause_ms: f32) {
        self.elapse(pause_ms.min(WINDOW_MS));
        self.last_ms = Err(cause::AFTER_PAUSE);
        self.presented = PresentedRate::default();
    }

    pub const fn miss(&mut self, cause: &'static str) {
        self.last_ms = Err(cause);
    }

    pub fn fps_stats(&self) -> Option<FpsStats> {
        let samples: usize = self.slices.iter().map(|slice| slice.samples).sum();
        if samples == 0 {
            return None;
        }
        let slices = self.slices.iter();
        let longest = slices.clone().map(|s| s.longest_ms).fold(0.0, f32::max);
        let (change_ms, changes) = slices.fold((0.0, 0), |(total, count), slice| {
            (total + slice.change_ms, count + slice.changes)
        });
        let low = |per_mille: usize, required: usize| {
            (samples >= required).then(|| 1000.0 / self.slower_than_all_but(samples, per_mille))
        };
        Some(FpsStats {
            mean: self.mean_rate(),
            instant: self.last_ms.map(|ms| 1000.0 / ms),
            min: 1000.0 / longest,
            one_percent_low: low(10, ONE_PERCENT_SAMPLES),
            point_one_percent_low: low(1, POINT_ONE_PERCENT_SAMPLES),
            median_ms: self.slower_than_all_but(samples, 500),
            jitter_ms: if changes == 0 {
                Err(cause::NOT_ENOUGH_FRAMES)
            } else {
                measured_ms(change_ms / changes as f32)
            },
            samples,
        })
    }

    fn elapse(&mut self, elapsed_ms: f32) {
        self.elapsed_ms += elapsed_ms;
        while self.elapsed_ms >= SLICE_MS {
            self.elapsed_ms -= SLICE_MS;
            self.current = (self.current + 1) % SLICES;
            self.slices[self.current] = Slice::EMPTY;
        }
    }

    fn slower_than_all_but(&self, samples: usize, per_mille: usize) -> f32 {
        let mut slower = samples * per_mille / 1_000;
        for class in (0..CLASSES).rev() {
            let count: usize = self
                .slices
                .iter()
                .map(|slice| usize::from(slice.classes[class]))
                .sum();
            if count > slower {
                return class_ms(class);
            }
            slower -= count;
        }
        class_ms(0)
    }
}

fn class_of(frame_ms: f32) -> usize {
    if frame_ms < FINE_LIMIT_MS {
        ((frame_ms / FINE_CLASS_MS).round() as usize).clamp(1, FINE_CLASSES - 1)
    } else {
        FINE_CLASSES + ((frame_ms - FINE_LIMIT_MS).round() as usize).min(COARSE_CLASSES - 1)
    }
}

fn class_ms(class: usize) -> f32 {
    if class < FINE_CLASSES {
        class.max(1) as f32 * FINE_CLASS_MS
    } else {
        FINE_LIMIT_MS + (class - FINE_CLASSES) as f32
    }
}
