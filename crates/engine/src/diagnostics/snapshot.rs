use playdqmj1_gfx::SurfaceCounters;

use crate::diagnostics::frame_times::FpsStats;
use crate::diagnostics::report::JsonObject;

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
pub struct GpuReport {
    pub backend: String,
    pub adapter: String,
    pub gpu_ms: Option<f32>,
    pub timing: &'static str,
    pub memory: GpuMemoryStats,
    pub counters: SurfaceCounters,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugSnapshot {
    pub version: String,
    pub target: &'static str,
    pub rom_region: String,
    pub rom_sha256_prefix: String,
    pub rom_files: u32,
    pub rom_indexed_files: u32,
    pub instance_id: u8,
    pub frame_index: u64,
    pub gpu_backend: String,
    pub gpu_adapter: String,
    pub fps: Option<FpsStats>,
    pub cpu_ms: f32,
    pub cpu_scope: &'static str,
    pub gpu_ms: Option<f32>,
    pub gpu_timing: &'static str,
    pub draw_calls: Option<u32>,
    pub triangles: Option<u32>,
    pub overlay_triangles: Option<u32>,
    pub ds_frames: u64,
    pub ds_frames_dropped: u64,
    pub surface_skipped: u32,
    pub surface_reconfigured: u32,
    pub gpu_memory: Option<GpuMemoryStats>,
    pub model_path: String,
    pub model_triangles: u32,
    pub model_textures: u32,
    pub surface: Option<SurfaceStats>,
    pub display_mode: &'static str,
    pub quality_preset: &'static str,
    pub vsync_mode: &'static str,
    pub texture_filter: &'static str,
    pub audio: Option<AudioStats>,
    pub camera_target: Option<[f32; 3]>,
    pub wasm_memory_bytes: Option<u64>,
}

impl DebugSnapshot {
    pub fn to_json(&self) -> String {
        let fps = self.fps;
        let surface = self.surface;
        let audio = self.audio.as_ref();
        JsonObject::new()
            .string("version", &self.version)
            .string("target", self.target)
            .string("rom_region", &self.rom_region)
            .string("rom_sha256_prefix", &self.rom_sha256_prefix)
            .number("rom_files", self.rom_files)
            .number("rom_indexed_files", self.rom_indexed_files)
            .number("instance_id", self.instance_id)
            .number("frame_index", self.frame_index)
            .string("gpu_backend", &self.gpu_backend)
            .string("gpu_adapter", &self.gpu_adapter)
            .opt_fixed("fps_instant", fps.and_then(|f| f.instant), 2)
            .opt_fixed("fps_min", fps.map(|f| f.min), 2)
            .opt_fixed(
                "fps_one_percent_low",
                fps.and_then(|f| f.one_percent_low),
                2,
            )
            .opt_fixed(
                "fps_point_one_percent_low",
                fps.and_then(|f| f.point_one_percent_low),
                2,
            )
            .opt_fixed("frame_jitter_ms", fps.and_then(|f| f.jitter_ms), 3)
            .opt_number("frame_samples", fps.map(|f| f.samples))
            .fixed("cpu_ms", self.cpu_ms, 3)
            .string("cpu_scope", self.cpu_scope)
            .opt_fixed("gpu_ms", self.gpu_ms, 3)
            .string("gpu_timing", self.gpu_timing)
            .opt_number("draw_calls", self.draw_calls)
            .opt_number("triangles", self.triangles)
            .opt_number("overlay_triangles", self.overlay_triangles)
            .number("ds_frames", self.ds_frames)
            .number("ds_frames_dropped", self.ds_frames_dropped)
            .number("surface_skipped", self.surface_skipped)
            .number("surface_reconfigured", self.surface_reconfigured)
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
            .string("display_mode", self.display_mode)
            .string("quality_preset", self.quality_preset)
            .string("vsync_mode", self.vsync_mode)
            .string("texture_filter", self.texture_filter)
            .opt_number("audio_sseq_id", audio.and_then(|a| a.sseq_id))
            .opt_number("audio_sbnk_id", audio.and_then(|a| a.sbnk_id))
            .opt_number("audio_active_channels", audio.map(|a| a.active_channels))
            .opt_number("audio_sample_rate", audio.map(|a| a.sample_rate))
            .opt_number("audio_underruns", audio.and_then(|a| a.output_underruns))
            .opt_string("audio_interpolation", audio.map(|a| a.interpolation))
            .opt_string("audio_pan_law", audio.map(|a| a.pan_law))
            .opt_boolean("audio_modulation", audio.map(|a| a.modulation))
            .opt_fixed_array("camera_target", self.camera_target.as_ref(), 3)
            .opt_number("wasm_memory_bytes", self.wasm_memory_bytes)
            .finish()
    }
}
