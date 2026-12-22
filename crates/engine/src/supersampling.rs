use crate::output::OutputLimits;

const BUDGET_MS: f32 = 4.0;
const SETTLE_SAMPLES: u32 = 10;
const TRIAL_SAMPLES: usize = 31;
const MAGNITUDES: usize = u32::BITS as usize + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Load {
    pub sizes: [Option<(u32, u32)>; 2],
    pub triangles: Option<u32>,
}

impl Load {
    fn is_like(self, other: Self) -> bool {
        self.sizes == other.sizes && self.magnitude() == other.magnitude()
    }

    fn magnitude(self) -> usize {
        let magnitude = self.triangles.and_then(u32::checked_ilog2);
        magnitude.map_or(0, |magnitude| magnitude as usize + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trial {
    Single,
    Double,
    Done { double: bool },
    Failed,
}

#[derive(Debug)]
pub struct Supersampling {
    trial: Trial,
    load: Option<Load>,
    verdicts: [Option<bool>; MAGNITUDES],
    seen: u64,
    skipped: u32,
    failures: usize,
    times: Vec<f32>,
}

impl Default for Supersampling {
    fn default() -> Self {
        Self {
            trial: Trial::Done { double: false },
            load: None,
            verdicts: [None; MAGNITUDES],
            seen: 0,
            skipped: 0,
            failures: 0,
            times: Vec::with_capacity(TRIAL_SAMPLES),
        }
    }
}

impl Supersampling {
    pub const fn is_on(&self) -> bool {
        matches!(self.trial, Trial::Double | Trial::Done { double: true })
    }

    pub fn doubles(&self, limits: OutputLimits, sizes: [Option<(u32, u32)>; 2]) -> bool {
        self.is_on() && limits.allow_supersampling(sizes)
    }

    pub const fn is_measuring(&self) -> bool {
        matches!(self.trial, Trial::Single | Trial::Double)
    }

    pub const fn has_failed(&self) -> bool {
        matches!(self.trial, Trial::Failed)
    }

    pub fn is_trying(&self, load: Load) -> bool {
        self.load.is_some_and(|known| known.is_like(load))
    }

    pub fn is_settled(&self, load: Load) -> bool {
        self.is_trying(load) && !self.is_measuring()
    }

    pub fn stop(&mut self) {
        self.load = None;
        self.enter(Trial::Done { double: false });
    }

    fn follow(&mut self, load: Load) {
        let resized = self.load.is_none_or(|known| known.sizes != load.sizes);
        if resized {
            self.verdicts = [None; MAGNITUDES];
        }
        let verdict = self.verdicts[load.magnitude()];
        let unknown = if self.is_on() && !resized {
            Trial::Double
        } else {
            Trial::Single
        };
        self.load = Some(load);
        self.enter(verdict.map_or(unknown, |double| Trial::Done { double }));
    }

    fn conclude(&mut self, load: Load, double: bool) {
        self.verdicts[load.magnitude()] = Some(double);
        self.enter(Trial::Done { double });
    }

    fn enter(&mut self, trial: Trial) {
        self.trial = trial;
        self.skipped = 0;
        self.failures = 0;
        self.times.clear();
    }

    pub fn observe(&mut self, load: Load, readings: u64, gpu_ms: Option<f32>) {
        if !self.is_trying(load) {
            self.follow(load);
            self.seen = readings;
            return;
        }
        let fresh = readings != self.seen;
        self.seen = readings;
        if !fresh || !self.is_measuring() {
            return;
        }
        let Some(ms) = gpu_ms else {
            self.failures += 1;
            if self.failures == TRIAL_SAMPLES {
                self.enter(Trial::Failed);
            }
            return;
        };
        if self.skipped < SETTLE_SAMPLES {
            self.skipped += 1;
            return;
        }
        self.times.push(ms);
        if self.times.len() == TRIAL_SAMPLES {
            self.times.sort_by(f32::total_cmp);
            let median = self.times[TRIAL_SAMPLES / 2];
            match self.trial {
                Trial::Single if median * 2.0 <= BUDGET_MS => self.enter(Trial::Double),
                trial => self.conclude(load, trial == Trial::Double && median <= BUDGET_MS),
            }
        }
    }
}
