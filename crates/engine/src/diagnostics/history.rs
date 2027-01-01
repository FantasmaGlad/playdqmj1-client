use crate::diagnostics::measure::{Reading, cause, finite};

pub const BUCKETS_PER_SECOND: u64 = 60;
pub const HISTORY_SECONDS: u64 = 10;
pub const HISTORY_BUCKETS: usize = (BUCKETS_PER_SECOND * HISTORY_SECONDS) as usize;
const NANOS_PER_SECOND: u64 = 1_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    FramePeriod,
    Cpu,
    Gpu,
    AudioLoad,
    AudioRate,
    ModuleMemory,
    GpuMemory,
    DroppedFrames,
    MissedRefreshes,
}

const METRICS: usize = Metric::MissedRefreshes as usize + 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Readings {
    pub gpu_ms: Reading,
    pub audio_load_percent: Reading,
    pub audio_rate_kbit_s: Reading,
    pub module_memory_mib: Reading,
    pub gpu_memory_mib: Reading,
    pub refresh_hz: Reading,
}

const NO_AUDIO: Reading = Err(cause::NO_AUDIO_REPORT);
pub const NOT_SAMPLED: Reading = Err(cause::F3_CLOSED);

impl Default for Readings {
    fn default() -> Self {
        Self {
            gpu_ms: Err(cause::NO_FRAME),
            audio_load_percent: NO_AUDIO,
            audio_rate_kbit_s: NO_AUDIO,
            module_memory_mib: NOT_SAMPLED,
            gpu_memory_mib: NOT_SAMPLED,
            refresh_hz: NOT_SAMPLED,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bucket {
    pub min: f32,
    pub max: f32,
    pub sum: f32,
    pub count: u32,
    frames_sum: f32,
    frames: u32,
}

impl Bucket {
    const fn of(value: f32) -> Self {
        Self {
            min: value,
            max: value,
            sum: value,
            count: 1,
            frames_sum: 0.0,
            frames: 0,
        }
    }

    fn add(&mut self, other: &Self) {
        self.frames_sum += other.frames_sum;
        self.frames += other.frames;
        if other.count == 0 {
            return;
        }
        (self.min, self.max) = if self.count == 0 {
            (other.min, other.max)
        } else {
            (self.min.min(other.min), self.max.max(other.max))
        };
        self.sum += other.sum;
        self.count += other.count;
    }

    pub fn mean(&self) -> Option<f32> {
        let (sum, count) = if self.frames > 0 {
            (self.frames_sum, self.frames)
        } else {
            (self.sum, self.count)
        };
        (self.count > 0).then_some(sum / count as f32)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct History {
    series: Vec<[Bucket; HISTORY_BUCKETS]>,
    causes: [Option<&'static str>; METRICS],
    head: u64,
    remainder: u64,
    opened: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
            series: vec![[Bucket::default(); HISTORY_BUCKETS]; METRICS],
            causes: [Some(cause::NO_FRAME); METRICS],
            head: HISTORY_BUCKETS as u64,
            remainder: 0,
            opened: 0,
        }
    }
}

impl History {
    pub fn advance(&mut self, elapsed_ns: u64) {
        let elapsed = elapsed_ns
            .saturating_mul(BUCKETS_PER_SECOND)
            .saturating_add(self.remainder);
        let steps = elapsed / NANOS_PER_SECOND;
        self.remainder = elapsed % NANOS_PER_SECOND;
        self.head += steps;
        self.opened = steps.min(HISTORY_BUCKETS as u64);
        for index in self.head - self.opened..self.head {
            for series in &mut self.series {
                series[slot(index + 1)] = Bucket::default();
            }
        }
    }

    pub fn record(&mut self, metric: Metric, reading: Reading) {
        let reading = reading.and_then(finite);
        self.causes[metric as usize] = reading.err();
        match reading {
            Ok(value) => {
                self.fill(metric, Bucket::of(value));
                self.tally(metric, value);
            }
            Err(cause::BELOW_CLOCK_RESOLUTION) => self.tally(metric, 0.0),
            Err(_) => {}
        }
    }

    pub fn count(&mut self, metric: Metric, events: u64) {
        self.causes[metric as usize] = None;
        self.fill(metric, Bucket::of(0.0));
        let head = slot(self.head);
        self.series[metric as usize][head].add(&Bucket::of(events as f32));
        self.tally(metric, events as f32);
    }

    fn tally(&mut self, metric: Metric, value: f32) {
        let bucket = &mut self.series[metric as usize][slot(self.head)];
        bucket.frames_sum += value;
        bucket.frames += 1;
    }

    pub const fn head(&self) -> u64 {
        self.head
    }

    pub const fn cause(&self, metric: Metric) -> Option<&'static str> {
        self.causes[metric as usize]
    }

    pub fn columns(&self, metric: Metric, group: usize, out: &mut Vec<Bucket>) -> Bucket {
        let group = group.clamp(1, HISTORY_BUCKETS);
        let count = (HISTORY_BUCKETS / group) as u64;
        let oldest = self.head + 1 - HISTORY_BUCKETS as u64;
        let first = (self.head / group as u64 + 1 - count) * group as u64;
        let (newer, older) = self.series[metric as usize].split_at(slot(oldest));
        let mut skipped = first - oldest;
        let mut filled = 0;
        let mut column = Bucket::default();
        let mut total = Bucket::default();
        for bucket in older.iter().chain(newer) {
            total.add(bucket);
            if skipped > 0 {
                skipped -= 1;
                continue;
            }
            column.add(bucket);
            filled += 1;
            if filled == group {
                out.push(core::mem::take(&mut column));
                filled = 0;
            }
        }
        if filled > 0 {
            out.push(column);
        }
        total
    }

    fn fill(&mut self, metric: Metric, bucket: Bucket) {
        let (head, opened) = (self.head, self.opened.max(1));
        let series = &mut self.series[metric as usize];
        for index in head + 1 - opened..=head {
            series[slot(index)].add(&bucket);
        }
    }
}

const fn slot(index: u64) -> usize {
    (index % HISTORY_BUCKETS as u64) as usize
}
