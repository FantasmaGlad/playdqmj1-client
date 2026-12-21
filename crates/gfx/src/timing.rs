use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const IDLE: u8 = 0;
const PENDING: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;
const QUERY_BYTES: u64 = 2 * wgpu::QUERY_SIZE as u64;

pub fn timestamp_delta_ms(begin: u64, end: u64, period_ns: f32) -> Option<f32> {
    let ticks = end.checked_sub(begin)?;
    if !period_ns.is_finite() || period_ns <= 0.0 {
        return None;
    }
    let ms = (ticks as f64) * f64::from(period_ns) / 1_000_000.0;
    Some(ms as f32)
}

#[derive(Debug)]
pub struct GpuTimer {
    query_set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
    period_ns: f32,
    state: Arc<AtomicU8>,
    last_ms: Option<f32>,
}

impl GpuTimer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("ds_frame_timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ds_timestamp_resolve"),
            size: QUERY_BYTES,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ds_timestamp_readback"),
            size: QUERY_BYTES,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Some(Self {
            query_set,
            resolve,
            readback,
            period_ns: queue.get_timestamp_period(),
            state: Arc::new(AtomicU8::new(IDLE)),
            last_ms: None,
        })
    }

    pub fn allocated_bytes(&self) -> u64 {
        self.resolve.size() + self.readback.size()
    }

    pub fn last_ms(&self) -> Option<f32> {
        self.last_ms
    }

    pub fn collect(&mut self) {
        match self.state.load(Ordering::Acquire) {
            READY => {
                self.last_ms = self.read_mapped();
                self.readback.unmap();
                self.state.store(IDLE, Ordering::Release);
            }
            FAILED => {
                self.last_ms = None;
                self.state.store(IDLE, Ordering::Release);
            }
            _ => {}
        }
    }

    pub fn pass_writes(&self) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        (self.state.load(Ordering::Acquire) == IDLE).then_some(wgpu::RenderPassTimestampWrites {
            query_set: &self.query_set,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: Some(1),
        })
    }

    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        if self.state.load(Ordering::Acquire) != IDLE {
            return;
        }
        encoder.resolve_query_set(&self.query_set, 0..2, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, QUERY_BYTES);
        self.state.store(PENDING, Ordering::Release);
        let state = Arc::clone(&self.state);
        encoder.map_buffer_on_submit(&self.readback, wgpu::MapMode::Read, .., move |result| {
            let next = if result.is_ok() { READY } else { FAILED };
            state.store(next, Ordering::Release);
        });
    }

    fn read_mapped(&self) -> Option<f32> {
        let view = self.readback.get_mapped_range(..).ok()?;
        let begin = u64::from_le_bytes(view.get(0..8)?.try_into().ok()?);
        let end = u64::from_le_bytes(view.get(8..16)?.try_into().ok()?);
        timestamp_delta_ms(begin, end, self.period_ns)
    }
}
