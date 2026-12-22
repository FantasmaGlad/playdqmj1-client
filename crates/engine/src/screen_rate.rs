use crate::diagnostics::{Reading, cause};

const CALLBACKS: usize = 31;
const LONGEST_MS: f32 = 1_000.0 / 24.0;
const SHORTEST_MS: f32 = 1.0;

#[derive(Debug, Clone, Default)]
pub struct ScreenRate {
    intervals_ms: Vec<f32>,
    shortest_ms: Option<f32>,
}

impl ScreenRate {
    pub fn follow(&mut self, interval_ms: f32) {
        if !(SHORTEST_MS..=LONGEST_MS).contains(&interval_ms) {
            self.intervals_ms.clear();
            return;
        }
        self.intervals_ms.push(interval_ms);
        if self.intervals_ms.len() < CALLBACKS {
            return;
        }
        self.intervals_ms.sort_by(f32::total_cmp);
        let median = self.intervals_ms[CALLBACKS / 2];
        self.shortest_ms = Some(self.shortest_ms.map_or(median, |ms| ms.min(median)));
        self.intervals_ms.clear();
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }

    pub fn hertz(&self) -> Reading {
        self.shortest_ms
            .map(|ms| 1_000.0 / ms)
            .ok_or(cause::PENDING)
    }
}
