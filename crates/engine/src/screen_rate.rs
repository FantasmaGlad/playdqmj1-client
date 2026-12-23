use crate::diagnostics::{Reading, cause};

const CALLBACKS: usize = 31;
const LONGEST_MS: f32 = 1_000.0 / 24.0;
const SHORTEST_MS: f32 = 1.0;
const STEADY: f32 = 0.05;
const SLOWER_READINGS: u32 = 40;

#[derive(Debug, Clone, Default)]
pub struct ScreenRate {
    intervals_ms: Vec<f32>,
    shortest_ms: Option<f32>,
    slower: Option<(f32, u32)>,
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
        self.intervals_ms.clear();
        self.read(median);
    }

    fn read(&mut self, median: f32) {
        let Some(shortest) = self.shortest_ms.filter(|ms| median > ms * (1.0 + STEADY)) else {
            self.shortest_ms = Some(self.shortest_ms.map_or(median, |ms| ms.min(median)));
            self.slower = None;
            return;
        };
        let is_same = |ms: f32| (median / ms - 1.0).abs() < STEADY;
        let (ms, count) = match self.slower {
            Some((ms, count)) if is_same(ms) => (ms.min(median), count + 1),
            _ => (median, 1),
        };
        let is_another_screen = count >= SLOWER_READINGS;
        self.slower = (!is_another_screen).then_some((ms, count));
        self.shortest_ms = Some(if is_another_screen { ms } else { shortest });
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
