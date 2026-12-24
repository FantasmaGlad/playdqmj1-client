use playdqmj1_audio::driver::clock::{BUS_CLOCK_HZ, FRAME_CYCLES};

pub const DS_CPU_HZ: u128 = BUS_CLOCK_HZ as u128;
pub const DS_FRAME_CYCLES: u128 = FRAME_CYCLES as u128;
pub const DEFAULT_MAX_CATCH_UP: u32 = 4;
const NANOS_PER_SECOND: u128 = 1_000_000_000;
const FRAME_UNIT: u128 = DS_FRAME_CYCLES * NANOS_PER_SECOND;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FrameSteps {
    pub steps: u32,
    pub alpha: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DsClock {
    accumulator: u128,
    max_catch_up: u32,
    pub frames: u64,
    pub dropped: u64,
}

impl DsClock {
    pub const fn new(max_catch_up: u32) -> Self {
        Self {
            accumulator: 0,
            max_catch_up: if max_catch_up == 0 { 1 } else { max_catch_up },
            frames: 0,
            dropped: 0,
        }
    }

    pub const fn frame_seconds() -> f64 {
        DS_FRAME_CYCLES as f64 / DS_CPU_HZ as f64
    }

    pub fn advance(&mut self, elapsed_ns: u64) -> FrameSteps {
        self.accumulator += u128::from(elapsed_ns) * DS_CPU_HZ;
        let due = self.accumulator / FRAME_UNIT;
        self.accumulator %= FRAME_UNIT;
        let steps = u32::try_from(due).unwrap_or(u32::MAX);
        let run = steps.min(self.max_catch_up);
        self.dropped += u64::from(steps - run);
        self.frames += u64::from(run);
        FrameSteps {
            steps: run,
            alpha: (self.accumulator as f64 / FRAME_UNIT as f64) as f32,
        }
    }
}

impl Default for DsClock {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_CATCH_UP)
    }
}
