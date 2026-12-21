use playdqmj1_ui::{
    AudioStats, BUILD_VERSION, DebugSnapshot, GpuMemoryStats, GpuTimingState, SurfaceStats,
};

use crate::PlayDqmj1Session;
use crate::gpu::WasmGpuState;

impl PlayDqmj1Session {
    pub(crate) fn debug_snapshot(&self) -> DebugSnapshot {
        let audio_m = self.synth.metrics();
        let primary = self.gpu.as_ref();
        DebugSnapshot {
            version: BUILD_VERSION.to_owned(),
            target: "wasm32",
            rom_region: self.rom_region.clone(),
            rom_sha256_prefix: self.rom_sha256_prefix.clone(),
            rom_files: self.rom_files,
            instance_id: self.instance_id,
            frame_index: self.frame_index,
            gpu_backend: self.gpu_backend.clone(),
            gpu_adapter: self.gpu_adapter.clone(),
            fps: self.overlay.ring.fps_stats(),
            cpu_ms: self.last_cpu_ms,
            cpu_scope: "tick_frame call",
            gpu_ms: primary.and_then(WasmGpuState::gpu_ms),
            gpu_timing: primary.map_or(GpuTimingState::NoSurface, WasmGpuState::timing_state),
            draw: self.last_draw,
            gpu_memory: self.gpu_memory(),
            model_path: self.selected_model.clone(),
            model_triangles: self.model_triangles,
            model_textures: self.model_textures,
            surface: primary.map(|_| SurfaceStats {
                width: self.width,
                height: self.height,
                dpi_scale: self.dpi_scale,
            }),
            display_mode: self.display_mode,
            quality_preset: self.quality_preset,
            vsync_mode: self.vsync_mode,
            texture_filter: self.active_filter().as_str(),
            audio: AudioStats {
                sseq_id: audio_m.active_sseq_id,
                sbnk_id: audio_m.active_sbnk_id,
                active_channels: audio_m.active_channels,
                sample_rate: audio_m.sample_rate,
                output_underruns: self.audio_underruns,
                interpolation: audio_m.quality.interpolation(),
                pan_law: audio_m.quality.pan_law(),
                modulation: audio_m.quality.modulation(),
            },
            camera_target: Some(self.camera.target.to_array()),
            wasm_memory_bytes: wasm_memory_bytes(),
        }
    }

    fn gpu_memory(&self) -> Option<GpuMemoryStats> {
        let surfaces = [self.gpu.as_ref(), self.secondary_gpu.as_ref()];
        let mut total: Option<GpuMemoryStats> = None;
        for state in surfaces.into_iter().flatten() {
            let stats = state.memory();
            let sum = total.get_or_insert_with(GpuMemoryStats::default);
            sum.textures += stats.textures;
            sum.allocated_bytes += stats.allocated_bytes;
        }
        total
    }
}

fn wasm_memory_bytes() -> Option<u64> {
    let pages = core::arch::wasm32::memory_size(0);
    Some(u64::try_from(pages).ok()? * 65_536)
}
