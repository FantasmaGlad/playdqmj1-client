use crate::BUILD_VERSION;
use crate::diagnostics::{AudioStats, DebugSnapshot, GpuReport, SurfaceStats};
use crate::session::Session;

const NO_SURFACE: &str = "no_surface";

#[derive(Debug, Clone, PartialEq)]
pub struct PlatformReport {
    pub target: &'static str,
    pub cpu_scope: &'static str,
    pub gpu: Option<GpuReport>,
    pub surface: Option<SurfaceStats>,
    pub memory_bytes: Option<u64>,
}

impl Session {
    pub fn snapshot(&self, platform: PlatformReport) -> DebugSnapshot {
        let PlatformReport {
            target,
            cpu_scope,
            gpu,
            surface,
            memory_bytes,
        } = platform;
        let (region, sha256_prefix, files, indexed) = self.rom_state();
        let gpu = gpu.as_ref();
        let model = self.model_summary();
        let settings = self.settings();
        DebugSnapshot {
            version: BUILD_VERSION.to_owned(),
            target,
            rom_region: region.to_owned(),
            rom_sha256_prefix: sha256_prefix.to_owned(),
            rom_files: u32::try_from(files).unwrap_or(u32::MAX),
            rom_indexed_files: u32::try_from(indexed).unwrap_or(u32::MAX),
            instance_id: self.instance_id,
            frame_index: self.frame_index,
            gpu_backend: gpu.map_or_else(|| NO_SURFACE.to_owned(), |g| g.backend.clone()),
            gpu_adapter: gpu.map_or_else(|| NO_SURFACE.to_owned(), |g| g.adapter.clone()),
            fps: self.frame_times.fps_stats(),
            cpu_ms: self.last_cpu_ms,
            cpu_scope,
            gpu_ms: gpu.and_then(|g| g.gpu_ms),
            gpu_timing: gpu.map_or(NO_SURFACE, |g| g.timing),
            draw_calls: self.last_frame.scene.map(|d| d.draw_calls),
            triangles: self.last_frame.scene.map(|d| d.triangles),
            overlay_triangles: self.last_frame.overlay_triangles,
            ds_frames: self.clock.frames,
            ds_frames_dropped: self.clock.dropped,
            surface_skipped: gpu.map_or(0, |g| g.counters.skipped),
            surface_reconfigured: gpu.map_or(0, |g| g.counters.reconfigured),
            gpu_memory: gpu.map(|g| g.memory),
            model_path: model.map_or_else(String::new, |m| m.label.clone()),
            model_triangles: model.map_or(0, |m| m.triangles),
            model_textures: model.map_or(0, |m| m.textures),
            surface,
            display_mode: settings.display.id(),
            quality_preset: settings.quality.id(),
            vsync_mode: settings.vsync.id(),
            texture_filter: self.filter().as_str(),
            audio: self.audio_stats(),
            camera_target: Some(self.orbit.camera_target()),
            wasm_memory_bytes: memory_bytes,
        }
    }

    fn audio_stats(&self) -> Option<AudioStats> {
        let audio = self.audio_metrics()?;
        Some(AudioStats {
            sseq_id: audio.active_sseq_id,
            sbnk_id: audio.active_sbnk_id,
            active_channels: audio.active_channels,
            sample_rate: audio.sample_rate,
            output_underruns: self.audio_underruns,
            interpolation: audio.quality.interpolation(),
            pan_law: audio.quality.pan_law(),
            modulation: audio.quality.modulation(),
        })
    }
}
