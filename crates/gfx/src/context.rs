use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::errors::ErrorQueue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterSummary {
    pub name: String,
    pub backend: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AdapterChoice {
    #[default]
    Fastest,
    Software,
}

#[derive(Debug)]
pub struct GpuContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub summary: AdapterSummary,
    pub errors: ErrorQueue,
    lost: Arc<AtomicBool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextError {
    Adapter(String),
    Device(String),
}

impl core::fmt::Display for ContextError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Adapter(err) => write!(f, "adapter request failed: {err}"),
            Self::Device(err) => write!(f, "device request failed: {err}"),
        }
    }
}

impl core::error::Error for ContextError {}

impl GpuContext {
    pub fn new_instance() -> wgpu::Instance {
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle())
    }

    pub async fn request(
        instance: wgpu::Instance,
        compatible_surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, ContextError> {
        Self::request_adapter(instance, compatible_surface, AdapterChoice::Fastest).await
    }

    pub async fn request_adapter(
        instance: wgpu::Instance,
        compatible_surface: Option<&wgpu::Surface<'_>>,
        choice: AdapterChoice,
    ) -> Result<Self, ContextError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface,
                force_fallback_adapter: choice == AdapterChoice::Software,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|err| ContextError::Adapter(err.to_string()))?;
        let info = adapter.get_info();
        let base = if info.backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::downlevel_defaults()
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("playdqmj1_device"),
                required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
                required_limits: base.using_resolution(adapter.limits()),
                ..wgpu::DeviceDescriptor::default()
            })
            .await
            .map_err(|err| ContextError::Device(err.to_string()))?;
        let lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Release));
        let errors = ErrorQueue::default();
        let uncaptured = errors.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            uncaptured.push(format!("gpu error: {error}"));
        }));
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            summary: AdapterSummary {
                name: info.name,
                backend: format!("{:?}", info.backend),
            },
            errors,
            lost,
        })
    }

    pub fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }
}
