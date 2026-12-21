pub const BUCKETS_PER_SECOND: u64 = 60;
pub const HISTORY_SECONDS: u64 = 10;
pub const HISTORY_BUCKETS: usize = (BUCKETS_PER_SECOND * HISTORY_SECONDS) as usize;
const NANOS_PER_SECOND: u64 = 1_000_000_000;
const NOT_MEASURED: &str = "no frame measured";
const NOT_FINITE: &str = "reading is not a finite number";

pub type Reading = Result<f32, &'static str>;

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
}

const METRICS: usize = Metric::DroppedFrames as usize + 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Readings {
    pub gpu_ms: Reading,
    pub audio_load_percent: Reading,
    pub audio_rate_kbit_s: Reading,
    pub module_memory_mib: Reading,
    pub gpu_memory_mib: Reading,
}

impl Default for Readings {
    fn default() -> Self {
        const NO_AUDIO: Reading = Err("not reported by the audio output");
        const NO_MEMORY: Reading = Err("sampled only while F3 is open");
        Self {
            gpu_ms: Err("no frame rendered"),
            audio_load_percent: NO_AUDIO,
            audio_rate_kbit_s: NO_AUDIO,
            module_memory_mib: NO_MEMORY,
            gpu_memory_mib: NO_MEMORY,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bucket {
    pub min: f32,
    pub max: f32,
    pub sum: f32,
    pub count: u32,
}

impl Bucket {
    const fn of(value: f32) -> Self {
        Self {
            min: value,
            max: value,
            sum: value,
            count: 1,
        }
    }

    #[must_use]
    pub fn merged(self, other: Self) -> Self {
        match (self.count, other.count) {
            (0, _) => other,
            (_, 0) => self,
            _ => Self {
                min: self.min.min(other.min),
                max: self.max.max(other.max),
                sum: self.sum + other.sum,
                count: self.count + other.count,
            },
        }
    }

    pub fn mean(&self) -> Option<f32> {
        (self.count > 0).then(|| self.sum / self.count as f32)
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
            causes: [Some(NOT_MEASURED); METRICS],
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
        let reading = reading.and_then(|value| {
            if value.is_finite() {
                Ok(value)
            } else {
                Err(NOT_FINITE)
            }
        });
        self.causes[metric as usize] = reading.err();
        if let Ok(value) = reading {
            self.fill(metric, value);
        }
    }

    pub fn count(&mut self, metric: Metric, events: u64) {
        self.causes[metric as usize] = None;
        self.fill(metric, 0.0);
        let head = slot(self.head);
        let bucket = &mut self.series[metric as usize][head];
        *bucket = bucket.merged(Bucket::of(events as f32));
    }

    pub const fn head(&self) -> u64 {
        self.head
    }

    pub const fn cause(&self, metric: Metric) -> Option<&'static str> {
        self.causes[metric as usize]
    }

    pub fn total(&self, metric: Metric) -> Bucket {
        self.series[metric as usize]
            .iter()
            .fold(Bucket::default(), |total, bucket| total.merged(*bucket))
    }

    pub fn columns(&self, metric: Metric, group: usize) -> impl Iterator<Item = Bucket> + '_ {
        let group = group.clamp(1, HISTORY_BUCKETS) as u64;
        let count = HISTORY_BUCKETS as u64 / group;
        let newest = self.head / group;
        let oldest = self.head - HISTORY_BUCKETS as u64 + 1;
        let series = &self.series[metric as usize];
        (0..count).map(move |column| {
            let start = (newest + 1 + column).saturating_sub(count) * group;
            (start.max(oldest)..=(start + group - 1).min(self.head))
                .fold(Bucket::default(), |merged, index| {
                    merged.merged(series[slot(index)])
                })
        })
    }

    fn fill(&mut self, metric: Metric, value: f32) {
        let (head, opened) = (self.head, self.opened.max(1));
        let series = &mut self.series[metric as usize];
        for index in head + 1 - opened..=head {
            let bucket = &mut series[slot(index)];
            *bucket = bucket.merged(Bucket::of(value));
        }
    }
}

const fn slot(index: u64) -> usize {
    (index % HISTORY_BUCKETS as u64) as usize
}
