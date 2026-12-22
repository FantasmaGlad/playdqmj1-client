use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const IDLE: u8 = 0;
const PENDING: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;
const READBACKS: usize = 3;
pub const TIMED_SPANS: usize = 2;
const QUERIES_PER_READBACK: usize = TIMED_SPANS * 2;
const READBACK_BYTES: u64 = QUERIES_PER_READBACK as u64 * wgpu::QUERY_SIZE as u64;

pub fn timestamp_delta_ms(begin: u64, end: u64, period_ns: f32) -> Option<f32> {
    let ticks = end.checked_sub(begin)?;
    if !period_ns.is_finite() || period_ns <= 0.0 {
        return None;
    }
    let ms = (ticks as f64) * f64::from(period_ns) / 1_000_000.0;
    Some(ms as f32)
}

pub fn timestamps_total_ms(ticks: &[u8], period_ns: f32) -> Option<f32> {
    let (values, rest) = ticks.as_chunks::<8>();
    let (spans, odd) = values.as_chunks::<2>();
    if spans.is_empty() || !odd.is_empty() || !rest.is_empty() {
        return None;
    }
    spans
        .iter()
        .map(|[begin, end]| {
            timestamp_delta_ms(
                u64::from_le_bytes(*begin),
                u64::from_le_bytes(*end),
                period_ns,
            )
        })
        .sum()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingState {
    Unsupported,
    Idle,
    Pending,
    Measured,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PassEnds {
    pub first: bool,
    pub last: bool,
}

impl PassEnds {
    pub const ONLY: Self = Self {
        first: true,
        last: true,
    };
}

#[derive(Debug)]
struct Readback {
    queries: u32,
    resolve: wgpu::Buffer,
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    label: u64,
    bytes: u64,
    last_tick: u64,
}

#[derive(Debug)]
pub struct IntervalTimer {
    set: wgpu::QuerySet,
    readbacks: Vec<Readback>,
    period_ns: f32,
    current: Option<usize>,
    spans: usize,
}

impl IntervalTimer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("ds_frame_timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: (READBACKS * QUERIES_PER_READBACK) as u32,
        });
        Some(Self {
            set,
            readbacks: (0..READBACKS)
                .map(|index| Readback::new(device, (index * QUERIES_PER_READBACK) as u32))
                .collect(),
            period_ns: queue.get_timestamp_period(),
            current: None,
            spans: 0,
        })
    }

    pub fn allocated_bytes(&self) -> u64 {
        let readbacks = self.readbacks.iter();
        readbacks
            .map(|readback| readback.resolve.size() + readback.buffer.size())
            .sum()
    }

    pub fn begin(&mut self, label: u64) -> bool {
        self.spans = 0;
        self.current = self
            .readbacks
            .iter()
            .position(|readback| readback.state.load(Ordering::Acquire) == IDLE);
        if let Some(index) = self.current {
            self.readbacks[index].label = label;
        }
        self.current.is_some()
    }

    pub const fn cancel(&mut self) {
        self.current = None;
    }

    pub fn collect(&mut self, mut each: impl FnMut(u64, Option<f32>)) {
        for readback in &mut self.readbacks {
            let sample = match readback.state.load(Ordering::Acquire) {
                READY => {
                    let sample = readback.read(self.period_ns);
                    readback.buffer.unmap();
                    sample
                }
                FAILED => None,
                _ => continue,
            };
            readback.state.store(IDLE, Ordering::Release);
            each(readback.label, sample);
        }
    }

    pub const fn next_span(&mut self) -> Option<usize> {
        let span = self.spans;
        if self.current.is_none() || span == TIMED_SPANS {
            return None;
        }
        self.spans += 1;
        Some(span)
    }

    pub fn pass_writes(
        &self,
        span: usize,
        ends: PassEnds,
    ) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let first = (self.current? * QUERIES_PER_READBACK + span * 2) as u32;
        (ends.first || ends.last).then_some(wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: ends.first.then_some(first),
            end_of_pass_write_index: ends.last.then_some(first + 1),
        })
    }

    pub fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if let Some(index) = self.current.take()
            && self.spans > 0
        {
            self.readbacks[index].resolve(&self.set, encoder, self.spans);
        }
    }
}

#[derive(Debug)]
pub struct GpuTimer {
    intervals: Option<IntervalTimer>,
    state: TimingState,
    sequence: u64,
    collected: u64,
    readings: u64,
    samples: u64,
    last_ms: Option<f32>,
}

impl GpuTimer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let intervals = IntervalTimer::new(device, queue);
        Self {
            state: if intervals.is_some() {
                TimingState::Idle
            } else {
                TimingState::Unsupported
            },
            intervals,
            sequence: 0,
            collected: 0,
            readings: 0,
            samples: 0,
            last_ms: None,
        }
    }

    pub fn allocated_bytes(&self) -> u64 {
        let intervals = self.intervals.as_ref();
        intervals.map_or(0, IntervalTimer::allocated_bytes)
    }

    pub const fn state(&self) -> TimingState {
        self.state
    }

    pub const fn last_ms(&self) -> Option<f32> {
        self.last_ms
    }

    pub const fn samples(&self) -> u64 {
        self.samples
    }

    pub const fn readings(&self) -> u64 {
        self.readings
    }

    pub const fn intervals(&self) -> Option<&IntervalTimer> {
        self.intervals.as_ref()
    }

    pub fn begin_frame(&mut self, wanted: bool) {
        self.collect(wanted);
        let Some(intervals) = self.intervals.as_mut() else {
            return;
        };
        if !wanted {
            intervals.cancel();
            self.state = TimingState::Idle;
            self.last_ms = None;
            return;
        }
        if self.state == TimingState::Idle {
            self.state = TimingState::Pending;
        }
        if intervals.begin(self.sequence + 1) {
            self.sequence += 1;
        }
    }

    fn collect(&mut self, wanted: bool) {
        let Some(intervals) = self.intervals.as_mut() else {
            return;
        };
        intervals.collect(|sequence, sample| {
            if !wanted || sequence < self.collected {
                return;
            }
            self.collected = sequence;
            self.last_ms = sample;
            self.readings += 1;
            self.samples += u64::from(sample.is_some());
            self.state = if sample.is_some() {
                TimingState::Measured
            } else {
                TimingState::Failed
            };
        });
    }

    pub fn next_span(&mut self) -> Option<usize> {
        self.intervals.as_mut()?.next_span()
    }

    pub fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if let Some(intervals) = self.intervals.as_mut() {
            intervals.resolve(encoder);
        }
    }
}

impl Readback {
    fn new(device: &wgpu::Device, queries: u32) -> Self {
        let buffer = |label, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: READBACK_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries,
            resolve: buffer(
                "ds_timestamp_resolve",
                wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            ),
            buffer: buffer(
                "ds_timestamp_readback",
                wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            ),
            state: Arc::new(AtomicU8::new(IDLE)),
            label: 0,
            bytes: 0,
            last_tick: 0,
        }
    }

    fn resolve(&mut self, set: &wgpu::QuerySet, encoder: &mut wgpu::CommandEncoder, spans: usize) {
        let count = (spans * 2) as u32;
        self.bytes = u64::from(count) * u64::from(wgpu::QUERY_SIZE);
        encoder.resolve_query_set(set, self.queries..self.queries + count, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.buffer, 0, self.bytes);
        self.state.store(PENDING, Ordering::Release);
        let state = Arc::clone(&self.state);
        encoder.map_buffer_on_submit(
            &self.buffer,
            wgpu::MapMode::Read,
            0..self.bytes,
            move |result| {
                let next = if result.is_ok() { READY } else { FAILED };
                state.store(next, Ordering::Release);
            },
        );
    }

    fn read(&mut self, period_ns: f32) -> Option<f32> {
        let view = self.buffer.get_mapped_range(0..self.bytes).ok()?;
        let first = u64::from_le_bytes(*view.first_chunk()?);
        if core::mem::replace(&mut self.last_tick, first) == first {
            return None;
        }
        timestamps_total_ms(&view, period_ns)
    }
}
