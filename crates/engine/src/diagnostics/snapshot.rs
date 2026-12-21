use core::fmt::Display;

use playdqmj1_audio::{AudioRates, SynthesisLoad};
use playdqmj1_gfx::SurfaceCounters;

use crate::diagnostics::frame_times::FpsStats;
use crate::diagnostics::measure::{Measure, Reading, cause};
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
    pub sseq_id: Measure<u16>,
    pub sbnk_id: Measure<u16>,
    pub active_channels: usize,
    pub sample_rate: u32,
    pub output_underruns: Measure<u32>,
    pub interpolation: &'static str,
    pub pan_law: &'static str,
    pub modulation: bool,
    pub rejected_waves: u32,
    pub rejected_instruments: u32,
    pub missed_notes: u32,
    pub missing_waves: u32,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomStats {
    pub sha256_prefix: String,
    pub files: u32,
    pub indexed_files: u32,
    pub rejected_blobs: Measure<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelStats {
    pub path: String,
    pub triangles: u32,
    pub textures: u32,
    pub camera_target: [f32; 3],
    pub ignored_commands: u32,
    pub textures_missing: u32,
    pub textures_failed: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DebugSnapshot {
    pub version: &'static str,
    pub target: &'static str,
    pub instance_id: u8,
    pub frame_index: u64,
    pub measured_frame: Measure<u64>,
    pub frame_pauses: u32,
    pub rom_region: &'static str,
    pub rom: Measure<RomStats>,
    pub gpu_backend: Measure<String>,
    pub gpu_adapter: Measure<String>,
    pub fps: Measure<FpsStats>,
    pub cpu_ms: Reading,
    pub cpu_scope: &'static str,
    pub gpu_ms: Reading,
    pub gpu_timing: &'static str,
    pub draw_calls: Measure<u32>,
    pub triangles: Measure<u32>,
    pub overlay_triangles: Measure<u32>,
    pub ds_frames: u64,
    pub ds_frames_dropped: u64,
    pub surface_counters: Measure<SurfaceCounters>,
    pub gpu_memory: Measure<GpuMemoryStats>,
    pub model: Measure<ModelStats>,
    pub surface: Measure<SurfaceStats>,
    pub display_mode: &'static str,
    pub quality_preset: &'static str,
    pub vsync_mode: &'static str,
    pub texture_filter: &'static str,
    pub audio: Measure<AudioStats>,
    pub audio_output: &'static str,
    pub audio_volume_percent: Measure<u8>,
    pub audio_load: Measure<SynthesisLoad>,
    pub audio_latency_us: Measure<u32>,
    pub audio_rates: Measure<AudioRates>,
    pub audio_rejected_commands: Measure<u32>,
    pub wasm_memory_bytes: Measure<u64>,
}

struct Fields {
    json: JsonObject,
    gaps: Vec<(&'static str, &'static str)>,
}

impl Fields {
    fn measure<T>(
        mut self,
        key: &'static str,
        value: Measure<T>,
        write: impl FnOnce(JsonObject, T) -> JsonObject,
    ) -> Self {
        self.json = match value {
            Ok(value) => write(self.json, value),
            Err(cause) => {
                self.gaps.push((key, cause));
                self.json.null(key)
            }
        };
        self
    }

    fn number(self, key: &'static str, value: Measure<impl Display>) -> Self {
        self.measure(key, value, |json, value| json.number(key, value))
    }

    fn string(self, key: &'static str, value: Measure<&str>) -> Self {
        self.measure(key, value, |json, value| json.string(key, value))
    }

    fn fixed(self, key: &'static str, value: Reading, digits: usize) -> Self {
        let value = value.and_then(|value| {
            if value.is_finite() {
                Ok(value)
            } else {
                Err(cause::NOT_FINITE)
            }
        });
        self.measure(key, value, |json, value| json.fixed(key, value, digits))
    }

    fn audio(self, s: &DebugSnapshot) -> Self {
        let (audio, load, rates) = (s.audio, s.audio_load, s.audio_rates);
        self.number("audio_sseq_id", audio.and_then(|a| a.sseq_id))
            .number("audio_sbnk_id", audio.and_then(|a| a.sbnk_id))
            .number("audio_active_channels", audio.map(|a| a.active_channels))
            .number("audio_sample_rate", audio.map(|a| a.sample_rate))
            .number("audio_underruns", audio.and_then(|a| a.output_underruns))
            .string("audio_interpolation", audio.map(|a| a.interpolation))
            .string("audio_pan_law", audio.map(|a| a.pan_law))
            .number("audio_modulation", audio.map(|a| a.modulation))
            .number("audio_rejected_commands", s.audio_rejected_commands)
            .number("audio_rejected_waves", audio.map(|a| a.rejected_waves))
            .number(
                "audio_rejected_instruments",
                audio.map(|a| a.rejected_instruments),
            )
            .number("audio_missed_notes", audio.map(|a| a.missed_notes))
            .number("audio_missing_waves", audio.map(|a| a.missing_waves))
            .string("audio_output", Ok(s.audio_output))
            .number("audio_volume_percent", s.audio_volume_percent)
            .fixed("audio_load_percent", load.map(|l| percent(l.mean_ppm)), 3)
            .fixed(
                "audio_load_max_percent",
                load.map(|l| percent(l.max_ppm)),
                3,
            )
            .fixed(
                "audio_latency_ms",
                s.audio_latency_us.map(|us| us as f32 / 1_000.0),
                2,
            )
            .fixed(
                "audio_source_kbit_s",
                rates.map(|r| kilobits(r.source_bits_per_second)),
                1,
            )
            .fixed(
                "audio_output_kbit_s",
                rates.map(|r| kilobits(r.output_bits_per_second)),
                1,
            )
    }

    fn finish(self) -> String {
        let gaps = self
            .gaps
            .iter()
            .map(|(field, cause)| {
                JsonObject::new()
                    .string("field", field)
                    .string("cause", cause)
                    .finish()
            })
            .collect::<Vec<String>>()
            .join(",");
        self.json.raw("unavailable", &format!("[{gaps}]")).finish()
    }
}

fn percent(ppm: u32) -> f32 {
    ppm as f32 / 10_000.0
}

fn kilobits(bits: u64) -> f32 {
    bits as f32 / 1_000.0
}

fn enough(low: Option<f32>) -> Reading {
    low.ok_or(cause::NOT_ENOUGH_FRAMES)
}

fn borrowed<T>(value: &Measure<T>) -> Measure<&T> {
    value.as_ref().map_err(|cause| *cause)
}

impl DebugSnapshot {
    pub fn to_json(&self) -> String {
        let rom = borrowed(&self.rom);
        let model = borrowed(&self.model);
        let backend = borrowed(&self.gpu_backend).map(String::as_str);
        let adapter = borrowed(&self.gpu_adapter).map(String::as_str);
        let (fps, surface) = (self.fps, self.surface);
        let (counters, memory) = (self.surface_counters, self.gpu_memory);
        Fields {
            json: JsonObject::new(),
            gaps: Vec::new(),
        }
        .string("version", Ok(self.version))
        .string("target", Ok(self.target))
        .string("rom_region", Ok(self.rom_region))
        .string("rom_sha256_prefix", rom.map(|r| r.sha256_prefix.as_str()))
        .number("rom_files", rom.map(|r| r.files))
        .number("rom_indexed_files", rom.map(|r| r.indexed_files))
        .number("rom_rejected_blobs", rom.and_then(|r| r.rejected_blobs))
        .number("instance_id", Ok(self.instance_id))
        .number("frame_index", Ok(self.frame_index))
        .number("measured_frame", self.measured_frame)
        .number("frame_pauses", Ok(self.frame_pauses))
        .string("gpu_backend", backend)
        .string("gpu_adapter", adapter)
        .fixed(
            "fps_instant",
            fps.and_then(|f| f.instant.ok_or(cause::AFTER_PAUSE)),
            2,
        )
        .fixed("fps_min", fps.map(|f| f.min), 2)
        .fixed(
            "fps_one_percent_low",
            fps.and_then(|f| enough(f.one_percent_low)),
            2,
        )
        .fixed(
            "fps_point_one_percent_low",
            fps.and_then(|f| enough(f.point_one_percent_low)),
            2,
        )
        .fixed("frame_jitter_ms", fps.and_then(|f| enough(f.jitter_ms)), 3)
        .number("frame_samples", fps.map(|f| f.samples))
        .fixed("cpu_ms", self.cpu_ms, 3)
        .string("cpu_scope", Ok(self.cpu_scope))
        .fixed("gpu_ms", self.gpu_ms, 3)
        .string("gpu_timing", Ok(self.gpu_timing))
        .number("draw_calls", self.draw_calls)
        .number("triangles", self.triangles)
        .number("overlay_triangles", self.overlay_triangles)
        .number("ds_frames", Ok(self.ds_frames))
        .number("ds_frames_dropped", Ok(self.ds_frames_dropped))
        .number("surface_skipped", counters.map(|c| c.skipped))
        .number("surface_reconfigured", counters.map(|c| c.reconfigured))
        .number("gpu_textures", memory.map(|m| m.textures))
        .number("gpu_allocated_bytes", memory.map(|m| m.allocated_bytes))
        .string("model_path", model.map(|m| m.path.as_str()))
        .number("model_triangles", model.map(|m| m.triangles))
        .number("model_textures", model.map(|m| m.textures))
        .number("model_ignored_commands", model.map(|m| m.ignored_commands))
        .number("model_textures_missing", model.map(|m| m.textures_missing))
        .number("model_textures_failed", model.map(|m| m.textures_failed))
        .number("width", surface.map(|v| v.width))
        .number("height", surface.map(|v| v.height))
        .fixed("dpi_scale", surface.map(|v| v.dpi_scale), 2)
        .string("display_mode", Ok(self.display_mode))
        .string("quality_preset", Ok(self.quality_preset))
        .string("vsync_mode", Ok(self.vsync_mode))
        .string("texture_filter", Ok(self.texture_filter))
        .audio(self)
        .measure(
            "camera_target",
            model.map(|m| m.camera_target),
            |json, target| json.fixed_array("camera_target", &target, 3),
        )
        .number("wasm_memory_bytes", self.wasm_memory_bytes)
        .finish()
    }
}
