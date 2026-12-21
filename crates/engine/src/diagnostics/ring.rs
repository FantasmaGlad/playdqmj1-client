pub const FRAME_RING_LEN: usize = 1_000;

#[derive(Debug, Clone, PartialEq)]
pub struct FrameTimeRing {
    samples_ms: [f32; FRAME_RING_LEN],
    cursor: usize,
    filled: usize,
}

impl FrameTimeRing {
    pub const fn new() -> Self {
        Self {
            samples_ms: [0.0; FRAME_RING_LEN],
            cursor: 0,
            filled: 0,
        }
    }

    pub fn push(&mut self, frame_ms: f32) {
        self.samples_ms[self.cursor] = frame_ms.max(0.001);
        self.cursor = (self.cursor + 1) % FRAME_RING_LEN;
        if self.filled < FRAME_RING_LEN {
            self.filled += 1;
        }
    }

    pub fn fps_stats(&self) -> Option<FpsStats> {
        if self.filled == 0 {
            return None;
        }
        let last_idx = (self.cursor + FRAME_RING_LEN - 1) % FRAME_RING_LEN;
        let mut sorted = self.samples_ms;
        let samples = &mut sorted[..self.filled];
        samples.sort_by(f32::total_cmp);
        let worst = |per_mille: usize| {
            let idx = (self.filled * (1_000 - per_mille)) / 1_000;
            1000.0 / samples[idx.min(self.filled - 1)]
        };
        Some(FpsStats {
            instant: 1000.0 / self.samples_ms[last_idx],
            min: 1000.0 / samples[self.filled - 1],
            one_percent_low: worst(10),
            point_one_percent_low: worst(1),
            jitter_ms: self.jitter_ms(),
            samples: self.filled,
        })
    }
}

impl FrameTimeRing {
    pub fn chronological(&self) -> impl Iterator<Item = f32> + '_ {
        let start = if self.filled < FRAME_RING_LEN {
            0
        } else {
            self.cursor
        };
        (0..self.filled).map(move |i| self.samples_ms[(start + i) % FRAME_RING_LEN])
    }

    fn jitter_ms(&self) -> f32 {
        if self.filled < 2 {
            return 0.0;
        }
        let mut previous = None;
        let mut total = 0.0;
        for sample in self.chronological() {
            if let Some(last) = previous {
                total += f32::abs(sample - last);
            }
            previous = Some(sample);
        }
        total / (self.filled - 1) as f32
    }
}

impl Default for FrameTimeRing {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FpsStats {
    pub instant: f32,
    pub min: f32,
    pub one_percent_low: f32,
    pub point_one_percent_low: f32,
    pub jitter_ms: f32,
    pub samples: usize,
}
