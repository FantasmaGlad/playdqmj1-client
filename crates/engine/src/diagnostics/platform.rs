use playdqmj1_gfx::SurfaceCounters;

use crate::diagnostics::measure::{Measure, Reading, cause, measured_ms};
use crate::display::Display;

const UNSPECIFIED_REFRESH_MHZ: u32 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GpuMemoryStats {
    pub textures: u32,
    pub allocated_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceStats {
    pub width: u32,
    pub height: u32,
    pub dpi_scale: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GpuReport {
    pub backend: String,
    pub adapter: String,
    pub gpu_ms: Option<f32>,
    pub timing: &'static str,
    pub memory: GpuMemoryStats,
    pub counters: SurfaceCounters,
}

impl GpuReport {
    pub fn adapter(&self) -> Measure<&str> {
        if self.adapter.is_empty() {
            Err(cause::NOT_EXPOSED)
        } else {
            Ok(&self.adapter)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlatformReport {
    pub target: &'static str,
    pub cpu_scope: &'static str,
    pub gpu: Option<GpuReport>,
    pub present_mode: Measure<&'static str>,
    pub unlocked_mode: Measure<&'static str>,
    pub surface: Option<SurfaceStats>,
    pub refresh_mhz: Option<u32>,
    pub memory_bytes: Option<u64>,
}

impl PlatformReport {
    pub const fn new(target: &'static str, cpu_scope: &'static str) -> Self {
        Self {
            target,
            cpu_scope,
            gpu: None,
            present_mode: Err(cause::NO_SURFACE),
            unlocked_mode: Err(cause::NO_SURFACE),
            surface: None,
            refresh_mhz: None,
            memory_bytes: None,
        }
    }

    #[must_use]
    pub fn with_display(self, display: &Display) -> Self {
        Self {
            gpu: display.report(),
            present_mode: display.present_mode(),
            unlocked_mode: display.unlocked_mode(),
            ..self
        }
    }

    pub fn gpu(&self) -> Measure<&GpuReport> {
        self.gpu.as_ref().ok_or(cause::NO_SURFACE)
    }

    pub fn gpu_ms(&self) -> Reading {
        let gpu = self.gpu()?;
        gpu.gpu_ms.ok_or(gpu.timing).and_then(measured_ms)
    }

    pub fn surface(&self) -> Measure<SurfaceStats> {
        self.surface.ok_or(cause::NO_SURFACE)
    }

    pub fn refresh_hz(&self) -> Reading {
        let mhz = self.refresh_mhz.ok_or(cause::NOT_EXPOSED)?;
        if mhz <= UNSPECIFIED_REFRESH_MHZ {
            Err(cause::NOT_REPORTED)
        } else {
            Ok(mhz as f32 / 1_000.0)
        }
    }

    pub fn module_memory(&self) -> Measure<u64> {
        self.memory_bytes.ok_or(if self.target == "native" {
            cause::NATIVE_TARGET
        } else {
            cause::NOT_REPORTED
        })
    }
}
