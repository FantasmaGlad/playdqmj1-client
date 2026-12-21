use playdqmj1_engine::BUILD_VERSION;
use playdqmj1_gfx::SurfaceCounters;
use playdqmj1_ui::{AudioStats, DebugSnapshot, GpuMemoryStats, SurfaceStats};

use crate::PlayDqmj1Session;

const NO_SURFACE: &str = "no_surface";

impl PlayDqmj1Session {
    pub(crate) fn debug_snapshot(&self) -> DebugSnapshot {
        let audio = self.synth.metrics();
        let display = self.display.as_ref();
        let summary = display.map(|d| &d.renderer.ctx.summary);
        let counters = display.map_or_else(SurfaceCounters::default, |d| {
            d.surfaces()
                .iter()
                .fold(SurfaceCounters::default(), |acc, s| SurfaceCounters {
                    skipped: acc.skipped + s.counters.skipped,
                    reconfigured: acc.reconfigured + s.counters.reconfigured,
                })
        });
        let model = self.model.as_ref();
        DebugSnapshot {
            version: BUILD_VERSION.to_owned(),
            target: "wasm32",
            rom_region: self.rom.region.clone(),
            rom_sha256_prefix: self.rom.sha256_prefix.clone(),
            rom_files: u32::try_from(
                self.rom
                    .store
                    .as_ref()
                    .map_or(0, |store| store.entries().len()),
            )
            .unwrap_or(u32::MAX),
            instance_id: self.instance_id,
            frame_index: self.frame_index,
            gpu_backend: summary.map_or_else(|| NO_SURFACE.to_owned(), |s| s.backend.clone()),
            gpu_adapter: summary.map_or_else(|| NO_SURFACE.to_owned(), |s| s.name.clone()),
            fps: self.overlay.ring.fps_stats(),
            cpu_ms: self.last_cpu_ms,
            cpu_scope: "tick_frame",
            gpu_ms: display.and_then(|d| d.renderer.gpu_ms()),
            gpu_timing: display.map_or(NO_SURFACE, |d| d.renderer.timing_state().id()),
            draw_calls: self.last_draw.map(|d| d.draw_calls),
            triangles: self.last_draw.map(|d| d.triangles),
            ds_frames: self.clock.frames,
            ds_frames_dropped: self.clock.dropped,
            surface_skipped: counters.skipped,
            surface_reconfigured: counters.reconfigured,
            gpu_memory: display.map(|d| {
                let (textures, allocated_bytes) = d.renderer.memory(&d.surfaces());
                GpuMemoryStats {
                    textures,
                    allocated_bytes,
                }
            }),
            model_path: model.map_or_else(String::new, |m| m.label.clone()),
            model_triangles: model.map_or(0, |m| (m.mesh.indices.len() / 3) as u32),
            model_textures: model.map_or(0, |m| m.textures.images.iter().flatten().count() as u32),
            surface: display.and(Some(SurfaceStats {
                width: self.width,
                height: self.height,
                dpi_scale: self.dpi_scale,
            })),
            display_mode: self.settings.display.id(),
            quality_preset: self.settings.quality.id(),
            vsync_mode: self.settings.vsync.id(),
            texture_filter: self.filter().as_str(),
            audio: AudioStats {
                sseq_id: audio.active_sseq_id,
                sbnk_id: audio.active_sbnk_id,
                active_channels: audio.active_channels,
                sample_rate: audio.sample_rate,
                output_underruns: self.audio_underruns,
                interpolation: audio.quality.interpolation(),
                pan_law: audio.quality.pan_law(),
                modulation: audio.quality.modulation(),
            },
            camera_target: Some(self.orbit.camera_target()),
            wasm_memory_bytes: wasm_memory_bytes(),
        }
    }
}

fn wasm_memory_bytes() -> Option<u64> {
    let pages = core::arch::wasm32::memory_size(0);
    Some(u64::try_from(pages).ok()? * 65_536)
}
