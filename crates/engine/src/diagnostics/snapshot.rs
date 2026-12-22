use core::fmt::Display;

use playdqmj1_audio::{AudioRates, MeasureGap, OutputReport, SynthesisLoad};

use crate::cadence::FrameRate;
use crate::diagnostics::frame_times::FpsStats;
use crate::diagnostics::measure::{Measure, Reading, cause, finite, measured_ms, measured_percent};
use crate::diagnostics::platform::PlatformReport;
use crate::diagnostics::report::JsonObject;
use crate::diagnostics::units::kilobits;
use crate::output::DrawnPicture;
use crate::resolution::{ResolutionReport, Scale};
use crate::settings::Settings;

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
    pub lost_notes: u32,
    pub stolen_voices: u32,
    pub sequence_players: u32,
    pub stream_players: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomStats {
    pub sha256_prefix: Measure<String>,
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
    pub instance_id: u8,
    pub frame_index: u64,
    pub measured_frame: Measure<u64>,
    pub frame_pauses: u32,
    pub rom_region: &'static str,
    pub rom: Measure<RomStats>,
    pub fps: Measure<FpsStats>,
    pub cpu_ms: Reading,
    pub acquire_wait_ms: Reading,
    pub present_wait_ms: Reading,
    pub picture: Measure<DrawnPicture>,
    pub resolution: ResolutionReport,
    pub draw_calls: Measure<u32>,
    pub triangles: Measure<u32>,
    pub overlay_triangles: Measure<u32>,
    pub ds_frames: u64,
    pub ds_frames_dropped: u64,
    pub model: Measure<ModelStats>,
    pub settings: Settings,
    pub texture_filter: &'static str,
    pub audio: Measure<AudioStats>,
    pub audio_output: OutputReport,
    pub audio_volume_percent: Measure<u8>,
    pub audio_rates: Measure<AudioRates>,
    pub audio_rejected_commands: Measure<u32>,
    pub platform: PlatformReport,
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
        self.measure(key, value.and_then(finite), |json, value| {
            json.fixed(key, value, digits)
        })
    }

    fn picture(self, picture: Measure<DrawnPicture>) -> Self {
        self.number("drawn_width", picture.map(|p| p.drawn.0))
            .number("drawn_height", picture.map(|p| p.drawn.1))
            .number("drawn_samples", picture.map(|p| p.samples))
            .number("shown_width", picture.map(|p| p.shown.0))
            .number("shown_height", picture.map(|p| p.shown.1))
    }

    fn audio(self, s: &DebugSnapshot) -> Self {
        let (audio, rates) = (s.audio, s.audio_rates);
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
            .number("audio_lost_notes", audio.map(|a| a.lost_notes))
            .number("audio_stolen_voices", audio.map(|a| a.stolen_voices))
            .number("audio_sequence_players", audio.map(|a| a.sequence_players))
            .number("audio_stream_players", audio.map(|a| a.stream_players))
            .string("audio_output", Ok(s.audio_output.state.id()))
            .number("audio_volume_percent", s.audio_volume_percent)
            .fixed("audio_load_percent", s.mean_load_percent(), 4)
            .fixed("audio_load_max_percent", s.peak_load_percent(), 4)
            .fixed("audio_latency_ms", s.latency_ms(), 3)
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

fn enough(low: Option<f32>) -> Reading {
    low.ok_or(cause::NOT_ENOUGH_FRAMES)
}

fn borrowed<T>(value: &Measure<T>) -> Measure<&T> {
    value.as_ref().map_err(|cause| *cause)
}

impl DebugSnapshot {
    fn load(&self) -> Measure<SynthesisLoad> {
        self.audio_output.load.map_err(MeasureGap::id)
    }

    pub fn mean_load_percent(&self) -> Reading {
        self.load().and_then(|load| measured_percent(load.mean_ppm))
    }

    pub fn peak_load_percent(&self) -> Reading {
        self.load().and_then(|load| measured_percent(load.max_ppm))
    }

    pub fn latency_ms(&self) -> Reading {
        let latency = self.audio_output.latency_us.map_err(MeasureGap::id);
        latency.and_then(|us| measured_ms(us as f32 / 1_000.0))
    }

    pub fn to_json(&self) -> String {
        let rom = borrowed(&self.rom);
        let digest = rom.and_then(|rom| borrowed(&rom.sha256_prefix));
        let model = borrowed(&self.model);
        let platform = &self.platform;
        let (gpu, surface) = (platform.gpu(), platform.surface());
        let (fps, settings) = (self.fps, self.settings);
        Fields {
            json: JsonObject::new(),
            gaps: Vec::new(),
        }
        .string("version", Ok(self.version))
        .string("target", Ok(platform.target))
        .string("rom_region", Ok(self.rom_region))
        .string("rom_sha256_prefix", digest.map(String::as_str))
        .number("rom_files", rom.map(|r| r.files))
        .number("rom_indexed_files", rom.map(|r| r.indexed_files))
        .number("rom_rejected_blobs", rom.and_then(|r| r.rejected_blobs))
        .number("instance_id", Ok(self.instance_id))
        .number("frame_index", Ok(self.frame_index))
        .number("measured_frame", self.measured_frame)
        .number("frame_pauses", Ok(self.frame_pauses))
        .string("gpu_backend", gpu.map(|g| g.backend.as_str()))
        .string("gpu_adapter", gpu.and_then(|g| g.adapter()))
        .fixed("fps_mean", fps.and_then(|f| f.mean), 2)
        .fixed("fps_instant", fps.and_then(|f| f.instant), 2)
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
        .fixed("frame_jitter_ms", fps.and_then(|f| f.jitter_ms), 3)
        .number("frame_samples", fps.map(|f| f.samples))
        .fixed("cpu_ms", self.cpu_ms, 3)
        .string("cpu_scope", Ok(platform.cpu_scope))
        .fixed("acquire_wait_ms", self.acquire_wait_ms, 3)
        .fixed("present_wait_ms", self.present_wait_ms, 3)
        .fixed("gpu_ms", platform.gpu_ms(), 3)
        .string(
            "gpu_timing",
            Ok(gpu.map_or_else(|cause| cause, |g| g.timing)),
        )
        .picture(self.picture)
        .number("render_percent", self.resolution.scale.map(Scale::id))
        .fixed("auto_target_ms", self.resolution.target_ms, 3)
        .number(
            "stable_fps",
            self.resolution.stable.map(FrameRate::per_second),
        )
        .number("draw_calls", self.draw_calls)
        .number("triangles", self.triangles)
        .number("overlay_triangles", self.overlay_triangles)
        .number("ds_frames", Ok(self.ds_frames))
        .number("ds_frames_dropped", Ok(self.ds_frames_dropped))
        .string("present_mode", platform.present_mode)
        .fixed("refresh_hz", platform.refresh_hz(), 3)
        .number("surface_skipped", gpu.map(|g| g.counters.skipped))
        .number("surface_reconfigured", gpu.map(|g| g.counters.reconfigured))
        .number("gpu_textures", gpu.map(|g| g.memory.textures))
        .number("gpu_allocated_bytes", gpu.map(|g| g.memory.allocated_bytes))
        .string("model_path", model.map(|m| m.path.as_str()))
        .number("model_triangles", model.map(|m| m.triangles))
        .number("model_textures", model.map(|m| m.textures))
        .number("model_ignored_commands", model.map(|m| m.ignored_commands))
        .number("model_textures_missing", model.map(|m| m.textures_missing))
        .number("model_textures_failed", model.map(|m| m.textures_failed))
        .number("width", surface.map(|v| v.width))
        .number("height", surface.map(|v| v.height))
        .fixed("dpi_scale", surface.map(|v| v.dpi_scale), 2)
        .string("display_mode", Ok(settings.display.id()))
        .string(
            "picture_format",
            Ok(settings.format.id().to_string().as_str()),
        )
        .string("quality_preset", Ok(settings.quality.id()))
        .string(
            "render_resolution",
            Ok(settings.resolution.id().to_string().as_str()),
        )
        .string("vsync_mode", Ok(settings.vsync.id()))
        .string("frame_limit", Ok(settings.limit.id().to_string().as_str()))
        .string("texture_filter", Ok(self.texture_filter))
        .audio(self)
        .measure(
            "camera_target",
            model.map(|m| m.camera_target),
            |json, target| json.fixed_array("camera_target", &target, 3),
        )
        .number("wasm_memory_bytes", platform.module_memory())
        .finish()
    }
}
