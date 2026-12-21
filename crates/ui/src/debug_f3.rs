use alloc::string::String;
use alloc::vec::Vec;

use crate::mode::{DisplayMode, QualityPreset, VsyncMode};
use crate::report::JsonObject;

pub const FRAME_RING_LEN: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum F3Shortcut {
    ToggleOverlay,
    ToggleGraphs,
    ToggleGrid,
    ToggleHitboxes,
    ToggleReplay,
    CopySnapshotJson,
    ClearLog,
}

impl F3Shortcut {
    pub fn from_combo(combo: &str) -> Option<Self> {
        match combo.to_ascii_uppercase().as_str() {
            "F3" => Some(Self::ToggleOverlay),
            "F3+P" => Some(Self::ToggleGraphs),
            "F3+G" => Some(Self::ToggleGrid),
            "F3+B" => Some(Self::ToggleHitboxes),
            "F3+R" => Some(Self::ToggleReplay),
            "F3+C" => Some(Self::CopySnapshotJson),
            "F3+D" => Some(Self::ClearLog),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum F3Action {
    StateChanged,
    CopyJson,
    ClearedLog,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag mirrors one independent F3 shortcut toggle"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DebugFlags {
    pub visible: bool,
    pub show_graphs: bool,
    pub show_grid: bool,
    pub show_hitboxes: bool,
    pub show_replay: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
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
        let mut sorted = [0.0f32; FRAME_RING_LEN];
        sorted[..self.filled].copy_from_slice(&self.samples_ms[..self.filled]);
        sorted[..self.filled].sort_by(f32::total_cmp);
        let max_ms = sorted[self.filled - 1];
        let p99_idx = ((self.filled * 99) / 100).min(self.filled - 1);
        Some(FpsStats {
            instant: 1000.0 / self.samples_ms[last_idx],
            min: 1000.0 / max_ms,
            one_percent_low: 1000.0 / sorted[p99_idx],
        })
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrawStats {
    pub draw_calls: u32,
    pub triangles: u32,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuTimingState {
    Measured,
    Pending,
    Unsupported,
    NoSurface,
}

impl GpuTimingState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "timestamp-query",
            Self::Pending => "pending",
            Self::Unsupported => "unsupported by adapter",
            Self::NoSurface => "no gpu surface",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioStats {
    pub sseq_id: Option<u16>,
    pub sbnk_id: Option<u16>,
    pub active_channels: usize,
    pub sample_rate: u32,
    pub output_underruns: Option<u32>,
    pub interpolation: &'static str,
    pub pan_law: &'static str,
    pub modulation: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugSnapshot {
    pub version: String,
    pub target: &'static str,
    pub rom_region: String,
    pub rom_sha256_prefix: String,
    pub rom_files: u32,
    pub instance_id: u8,
    pub frame_index: u64,
    pub gpu_backend: String,
    pub gpu_adapter: String,
    pub fps: Option<FpsStats>,
    pub cpu_ms: f32,
    pub cpu_scope: &'static str,
    pub gpu_ms: Option<f32>,
    pub gpu_timing: GpuTimingState,
    pub draw: Option<DrawStats>,
    pub gpu_memory: Option<GpuMemoryStats>,
    pub model_path: String,
    pub model_triangles: u32,
    pub model_textures: u32,
    pub surface: Option<SurfaceStats>,
    pub display_mode: DisplayMode,
    pub quality_preset: QualityPreset,
    pub vsync_mode: VsyncMode,
    pub texture_filter: &'static str,
    pub audio: AudioStats,
    pub camera_target: Option<[f32; 3]>,
    pub wasm_memory_bytes: Option<u64>,
}

impl DebugSnapshot {
    pub fn to_json(&self) -> String {
        let fps = self.fps;
        let surface = self.surface;
        JsonObject::new()
            .string("version", &self.version)
            .string("target", self.target)
            .string("rom_region", &self.rom_region)
            .string("rom_sha256_prefix", &self.rom_sha256_prefix)
            .number("rom_files", self.rom_files)
            .number("instance_id", self.instance_id)
            .number("frame_index", self.frame_index)
            .string("gpu_backend", &self.gpu_backend)
            .string("gpu_adapter", &self.gpu_adapter)
            .opt_fixed("fps_instant", fps.map(|f| f.instant), 2)
            .opt_fixed("fps_min", fps.map(|f| f.min), 2)
            .opt_fixed("fps_one_percent_low", fps.map(|f| f.one_percent_low), 2)
            .fixed("cpu_ms", self.cpu_ms, 3)
            .string("cpu_scope", self.cpu_scope)
            .opt_fixed("gpu_ms", self.gpu_ms, 3)
            .string("gpu_timing", self.gpu_timing.as_str())
            .opt_number("draw_calls", self.draw.map(|d| d.draw_calls))
            .opt_number("triangles", self.draw.map(|d| d.triangles))
            .opt_number("gpu_textures", self.gpu_memory.map(|m| m.textures))
            .opt_number(
                "gpu_allocated_bytes",
                self.gpu_memory.map(|m| m.allocated_bytes),
            )
            .string("model_path", &self.model_path)
            .number("model_triangles", self.model_triangles)
            .number("model_textures", self.model_textures)
            .opt_number("width", surface.map(|v| v.width))
            .opt_number("height", surface.map(|v| v.height))
            .opt_fixed("dpi_scale", surface.map(|v| v.dpi_scale), 2)
            .string("display_mode", self.display_mode.as_str())
            .string("quality_preset", self.quality_preset.as_str())
            .string("vsync_mode", self.vsync_mode.as_str())
            .string("texture_filter", self.texture_filter)
            .opt_number("audio_sseq_id", self.audio.sseq_id)
            .opt_number("audio_sbnk_id", self.audio.sbnk_id)
            .number("audio_active_channels", self.audio.active_channels)
            .number("audio_sample_rate", self.audio.sample_rate)
            .opt_number("audio_underruns", self.audio.output_underruns)
            .string("audio_interpolation", self.audio.interpolation)
            .string("audio_pan_law", self.audio.pan_law)
            .boolean("audio_modulation", self.audio.modulation)
            .opt_fixed_array("camera_target", self.camera_target.as_ref(), 3)
            .opt_number("wasm_memory_bytes", self.wasm_memory_bytes)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct DebugOverlay {
    pub flags: DebugFlags,
    pub ring: FrameTimeRing,
    pub log_lines: Vec<String>,
}

impl DebugOverlay {
    pub fn new() -> Self {
        Self {
            flags: DebugFlags::default(),
            ring: FrameTimeRing::new(),
            log_lines: Vec::new(),
        }
    }

    pub fn handle_shortcut(&mut self, shortcut: F3Shortcut) -> F3Action {
        match shortcut {
            F3Shortcut::ToggleOverlay => {
                self.flags.visible = !self.flags.visible;
                F3Action::StateChanged
            }
            F3Shortcut::ToggleGraphs => {
                self.flags.show_graphs = !self.flags.show_graphs;
                F3Action::StateChanged
            }
            F3Shortcut::ToggleGrid => {
                self.flags.show_grid = !self.flags.show_grid;
                F3Action::StateChanged
            }
            F3Shortcut::ToggleHitboxes => {
                self.flags.show_hitboxes = !self.flags.show_hitboxes;
                F3Action::StateChanged
            }
            F3Shortcut::ToggleReplay => {
                self.flags.show_replay = !self.flags.show_replay;
                F3Action::StateChanged
            }
            F3Shortcut::CopySnapshotJson => F3Action::CopyJson,
            F3Shortcut::ClearLog => {
                self.log_lines.clear();
                F3Action::ClearedLog
            }
        }
    }

    pub fn push_log(&mut self, line: String) {
        if self.log_lines.len() >= 64 {
            self.log_lines.remove(0);
        }
        self.log_lines.push(line);
    }
}

impl Default for DebugOverlay {
    fn default() -> Self {
        Self::new()
    }
}
