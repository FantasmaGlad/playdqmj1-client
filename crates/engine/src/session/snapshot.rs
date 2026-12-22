use playdqmj1_audio::MasterVolume;

use crate::BUILD_VERSION;
use crate::diagnostics::{AudioStats, DebugSnapshot, Measure, ModelStats, PlatformReport, cause};
use crate::output::{DrawnPicture, effective_quality, filter_of};
use crate::session::Session;

const NO_REGION: &str = "unloaded";

impl Session {
    pub fn snapshot(&self, platform: PlatformReport) -> DebugSnapshot {
        let commands = self.audio_report.map(|report| report.rejected_commands);
        DebugSnapshot {
            version: BUILD_VERSION,
            instance_id: self.instance_id,
            frame_index: self.frame_index,
            measured_frame: self.measured_frame(),
            frame_pauses: self.pauses,
            rom_region: self.rom.region.unwrap_or(NO_REGION),
            rom: self.rom_stats().ok_or(cause::NO_ROM),
            fps: self.frame_times.fps_stats().ok_or(cause::NO_FRAME),
            cpu_ms: self.cpu_ms,
            acquire_wait_ms: self.last_frame.acquire_ms,
            present_wait_ms: self.present_wait_ms,
            picture: self.drawn_picture(),
            resolution: self.resolution,
            draw_calls: self.scene_count(|scene| scene.draw_calls),
            triangles: self.scene_count(|scene| scene.triangles),
            overlay_triangles: self.presented(),
            ds_frames: self.clock.frames,
            ds_frames_dropped: self.clock.dropped,
            model: self.model_stats().ok_or(cause::NO_MODEL),
            settings: *self.settings(),
            texture_filter: filter_of(effective_quality(self.settings)).as_str(),
            audio: self.audio_stats(),
            audio_output: self.audio_output(),
            audio_volume_percent: self.audio_volume_percent(),
            audio_rates: self.audio_rates(),
            audio_rejected_commands: commands.ok_or(cause::NO_AUDIO_REPORT),
            platform,
        }
    }

    fn measured_frame(&self) -> Measure<u64> {
        self.frame_index
            .checked_sub(1)
            .filter(|index| *index > 0)
            .ok_or(cause::NO_FRAME)
    }

    fn presented(&self) -> Measure<u32> {
        self.measured_frame()?;
        let presented = self.last_frame.stats.overlay_triangles;
        presented.ok_or(cause::NOT_PRESENTED)
    }

    pub fn drawn_picture(&self) -> Measure<DrawnPicture> {
        self.presented()?;
        self.last_frame.stats.picture.ok_or(cause::NOT_PRESENTED)
    }

    fn scene_count(&self, count: impl FnOnce(playdqmj1_gfx::DrawStats) -> u32) -> Measure<u32> {
        self.presented()?;
        let scene = self.last_frame.stats.scene;
        scene.map(count).ok_or(cause::NO_MODEL)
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
            lost_notes: audio.lost_notes,
            stolen_voices: audio.stolen_voices,
            sequence_players: audio.sequence_players.count_ones(),
            stream_players: audio.stream_players.count_ones(),
        })
    }

    fn audio_volume_percent(&self) -> Measure<u8> {
        self.audio_report
            .and_then(|report| report.master_volume)
            .map(MasterVolume::percent)
            .ok_or(self.audio_gap())
    }
}
