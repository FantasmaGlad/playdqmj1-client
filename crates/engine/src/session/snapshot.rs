use playdqmj1_audio::{MasterVolume, MeasureGap};

use crate::BUILD_VERSION;
use crate::diagnostics::{
    AudioStats, DebugSnapshot, GpuReport, Measure, ModelStats, Reading, SurfaceStats, cause,
};
use crate::session::Session;

const NO_REGION: &str = "unloaded";

#[derive(Debug, Clone, PartialEq)]
pub struct PlatformReport {
    pub target: &'static str,
    pub cpu_scope: &'static str,
    pub gpu: Option<GpuReport>,
    pub surface: Option<SurfaceStats>,
    pub memory_bytes: Option<u64>,
}

impl PlatformReport {
    pub fn module_memory(&self) -> Measure<u64> {
        self.memory_bytes.ok_or(if self.target == "native" {
            cause::NATIVE_TARGET
        } else {
            cause::NOT_REPORTED
        })
    }

    pub fn gpu_ms(&self) -> Reading {
        let gpu = self.gpu.as_ref().ok_or(cause::NO_SURFACE)?;
        gpu.gpu_ms.ok_or(gpu.timing)
    }
}

impl Session {
    pub fn snapshot(&self, platform: PlatformReport) -> DebugSnapshot {
        let wasm_memory_bytes = platform.module_memory();
        let gpu_ms = platform.gpu_ms();
        let gpu = platform.gpu.ok_or(cause::NO_SURFACE);
        let presented = self.presented();
        let settings = self.settings();
        DebugSnapshot {
            version: BUILD_VERSION,
            target: platform.target,
            instance_id: self.instance_id,
            frame_index: self.frame_index,
            measured_frame: self.measured_frame(),
            frame_pauses: self.pauses,
            rom_region: self.rom.region.unwrap_or(NO_REGION),
            rom: self.rom_stats().ok_or(cause::NO_ROM),
            fps: self.frame_times.fps_stats().ok_or(cause::NO_FRAME),
            cpu_ms: self.cpu_ms(),
            cpu_scope: platform.cpu_scope,
            gpu_ms,
            gpu_timing: gpu.as_ref().map_or(cause::NO_SURFACE, |g| g.timing),
            draw_calls: self.scene_count(|scene| scene.draw_calls),
            triangles: self.scene_count(|scene| scene.triangles),
            overlay_triangles: presented,
            ds_frames: self.clock.frames,
            ds_frames_dropped: self.clock.dropped,
            surface_counters: gpu.as_ref().map(|g| g.counters).map_err(|cause| *cause),
            gpu_memory: gpu.as_ref().map(|g| g.memory).map_err(|cause| *cause),
            gpu_adapter: gpu.as_ref().map_err(|cause| *cause).and_then(|g| {
                let exposed = !g.adapter.is_empty();
                exposed.then(|| g.adapter.clone()).ok_or(cause::NOT_EXPOSED)
            }),
            gpu_backend: gpu.map(|g| g.backend),
            model: self.model_stats().ok_or(cause::NO_MODEL),
            surface: platform.surface.ok_or(cause::NO_SURFACE),
            display_mode: settings.display.id(),
            quality_preset: settings.quality.id(),
            vsync_mode: settings.vsync.id(),
            texture_filter: self.filter().as_str(),
            audio: self.audio_stats(),
            audio_output: self.audio_output().state.id(),
            audio_volume_percent: self.audio_volume_percent(),
            audio_load: self.audio_output().load.map_err(MeasureGap::id),
            audio_latency_us: self.audio_output().latency_us.map_err(MeasureGap::id),
            audio_rates: self.audio_rates(),
            audio_rejected_commands: self
                .audio_report
                .map(|report| report.rejected_commands)
                .ok_or(cause::NO_AUDIO_REPORT),
            wasm_memory_bytes,
        }
    }

    fn measured_frame(&self) -> Measure<u64> {
        self.frame_index
            .checked_sub(1)
            .filter(|index| *index > 0)
            .ok_or(cause::NO_FRAME)
    }

    fn cpu_ms(&self) -> Reading {
        if self.last_cpu_ms > 0.0 {
            Ok(self.last_cpu_ms)
        } else {
            Err(self
                .measured_frame()
                .map_or_else(|cause| cause, |_| cause::BELOW_CLOCK_RESOLUTION))
        }
    }

    fn presented(&self) -> Measure<u32> {
        self.measured_frame()?;
        self.last_frame
            .overlay_triangles
            .ok_or(cause::NOT_PRESENTED)
    }

    fn scene_count(&self, count: impl FnOnce(playdqmj1_gfx::DrawStats) -> u32) -> Measure<u32> {
        self.presented()?;
        self.last_frame.scene.map(count).ok_or(cause::NO_MODEL)
    }

    fn model_stats(&self) -> Option<ModelStats> {
        let summary = self.model_summary()?;
        let model = self.model()?;
        Some(ModelStats {
            path: summary.label.clone(),
            triangles: summary.triangles,
            textures: summary.textures,
            camera_target: self.orbit.camera_target(),
            ignored_commands: model.mesh.ignored_commands,
            textures_missing: model.textures.missing,
            textures_failed: model.textures.failed,
        })
    }

    fn audio_stats(&self) -> Measure<AudioStats> {
        let audio = self.audio_metrics().ok_or(self.audio_gap())?;
        Ok(AudioStats {
            sseq_id: audio.active_sseq_id.ok_or(cause::NO_SEQUENCE),
            sbnk_id: audio.active_sbnk_id.ok_or(cause::NO_SEQUENCE),
            active_channels: audio.active_channels,
            sample_rate: audio.sample_rate,
            output_underruns: self.audio_underruns.ok_or(cause::NOT_REPORTED),
            interpolation: audio.quality.interpolation(),
            pan_law: audio.quality.pan_law(),
            modulation: audio.quality.modulation(),
            rejected_waves: audio.rejected_waves,
            rejected_instruments: audio.rejected_instruments,
            missed_notes: audio.missed_notes,
            missing_waves: audio.missing_waves,
        })
    }

    fn audio_volume_percent(&self) -> Measure<u8> {
        self.audio_report
            .and_then(|report| report.master_volume)
            .map(MasterVolume::percent)
            .ok_or(self.audio_gap())
    }
}
