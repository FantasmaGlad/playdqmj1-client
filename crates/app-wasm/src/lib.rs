mod gpu;

use playdqmj1_audio::DsSynth;
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::nds::Rom;
use playdqmj1_render::{
    AnimClock, Camera, DecodedMesh, DecodedTexture, FilterMode, FramePacing, Vec3,
    decode_model_mesh, decode_texture,
};
use playdqmj1_ui::{DebugOverlay, DebugSnapshot, DisplayMode, F3Action, F3Shortcut};
use wasm_bindgen::prelude::*;

use crate::gpu::WasmGpuState;

#[wasm_bindgen]
#[derive(Debug)]
pub struct PlayDqmj1Session {
    instance_id: u8,
    rom_bytes: Vec<u8>,
    rom_region: String,
    game_code: String,
    model_paths: Vec<String>,
    selected_model: String,
    current_mesh: Option<DecodedMesh>,
    current_tex: Option<DecodedTexture>,
    triangles: u32,
    active_textures: u32,
    vram_kb: u32,
    width: u32,
    height: u32,
    dpi_scale: f32,
    display_mode: DisplayMode,
    clock: AnimClock,
    camera: Camera,
    camera_angle: f32,
    synth: DsSynth,
    overlay: DebugOverlay,
    gpu: Option<WasmGpuState>,
    gpu_backend: String,
    gpu_adapter: String,
    last_cpu_ms: f32,
    last_gpu_ms: f32,
    logic_tick: u64,
    opfs_cached_assets: u32,
}

#[wasm_bindgen]
impl PlayDqmj1Session {
    #[wasm_bindgen(constructor)]
    pub fn new(sample_rate: u32, instance_id: u8) -> Self {
        Self {
            instance_id,
            rom_bytes: Vec::new(),
            rom_region: String::from("UNLOADED"),
            game_code: String::new(),
            model_paths: Vec::new(),
            selected_model: String::new(),
            current_mesh: None,
            current_tex: None,
            triangles: 0,
            active_textures: 0,
            vram_kb: 0,
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
            display_mode: DisplayMode::Adaptive,
            clock: AnimClock::new(60, FramePacing::SmoothInterpolated),
            camera: Camera::default_viewer(),
            camera_angle: 0.0,
            synth: DsSynth::new(sample_rate),
            overlay: DebugOverlay::new(),
            gpu: None,
            gpu_backend: String::from("Uninitialized"),
            gpu_adapter: String::from("None"),
            last_cpu_ms: 0.0,
            last_gpu_ms: 0.0,
            logic_tick: 0,
            opfs_cached_assets: 0,
        }
    }

    pub fn load_rom(&mut self, bytes: &[u8]) -> Result<String, JsValue> {
        let rom = Rom::parse(bytes).map_err(|err| JsValue::from_str(&err.to_string()))?;
        self.rom_region = format!("{:?}", rom.profile().region);
        rom.header().game_code_str().clone_into(&mut self.game_code);
        self.model_paths.clear();
        for entry in rom.nitrofs().entries() {
            if std::path::Path::new(&entry.path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("nsbmd"))
            {
                self.model_paths.push(entry.path.clone());
            }
        }
        self.model_paths.sort();
        let mut seq_count = 0usize;
        if let Some(Ok(sdat_raw)) = rom.nitrofs().file_by_path(rom.profile().sdat_path)
            && let Ok(sdat) = Sdat::parse(sdat_raw)
        {
            seq_count = sdat.sequences().len();
            let _ = self.synth.load_sdat_sequence(&sdat, 1);
        }
        self.rom_bytes = bytes.to_vec();
        self.opfs_cached_assets = rom.nitrofs().entries().len() as u32;
        if !self.model_paths.is_empty() {
            let _ = self.select_model(0);
        }
        Ok(format!(
            "{{\"region\":\"{}\",\"game_code\":\"{}\",\"models\":{},\"sequences\":{}}}",
            self.rom_region,
            self.game_code,
            self.model_paths.len(),
            seq_count
        ))
    }

    pub fn model_count(&self) -> usize {
        self.model_paths.len()
    }

    pub fn model_name(&self, index: usize) -> Option<String> {
        self.model_paths.get(index).cloned()
    }

    pub fn select_model(&mut self, index: usize) -> Result<String, JsValue> {
        let path = self
            .model_paths
            .get(index)
            .cloned()
            .ok_or_else(|| JsValue::from_str("model index out of range"))?;
        let rom = Rom::parse(&self.rom_bytes).map_err(|err| JsValue::from_str(&err.to_string()))?;
        let raw = rom
            .nitrofs()
            .file_by_path(&path)
            .ok_or_else(|| JsValue::from_str("model path missing"))?
            .map_err(|err| JsValue::from_str(&err.to_string()))?;
        let bmd = Nsbmd::parse(raw).map_err(|err| JsValue::from_str(&err.to_string()))?;
        let mesh = bmd.models().first().map(decode_model_mesh);
        let tris = mesh.as_ref().map_or(0, |m| (m.indices.len() / 3) as u32);
        let mut tex_count = 0u32;
        let mut vram_bytes = 0usize;
        let mut first_tex = None;
        if let Some(tex0) = bmd.textures() {
            let pal = tex0.palettes().first();
            for tex in tex0.textures() {
                if let Some(decoded) = decode_texture(tex0, tex, pal) {
                    tex_count += 1;
                    vram_bytes += decoded.rgba.len();
                    if first_tex.is_none() {
                        first_tex = Some(decoded);
                    }
                }
            }
        }
        let filter = self.active_filter();
        if let (Some(gpu), Some(m)) = (self.gpu.as_mut(), mesh.as_ref()) {
            gpu.upload_mesh(m, first_tex.as_ref(), filter);
        }
        self.current_mesh = mesh;
        self.current_tex = first_tex;
        self.selected_model.clone_from(&path);
        self.triangles = tris;
        self.active_textures = tex_count;
        self.vram_kb = (vram_bytes / 1024) as u32;
        Ok(format!(
            "{{\"model\":\"{path}\",\"triangles\":{tris},\"textures\":{tex_count}}}"
        ))
    }

    pub fn select_sequence(&mut self, seq_index: usize) -> bool {
        let Ok(rom) = Rom::parse(&self.rom_bytes) else {
            return false;
        };
        let Some(Ok(sdat_raw)) = rom.nitrofs().file_by_path(rom.profile().sdat_path) else {
            return false;
        };
        let Ok(sdat) = Sdat::parse(sdat_raw) else {
            return false;
        };
        self.synth.load_sdat_sequence(&sdat, seq_index)
    }

    pub fn render_audio_block(&mut self, frames: usize) -> Vec<f32> {
        let clamped = frames.min(8_192);
        let mut out = vec![0.0f32; clamped * 2];
        self.synth.render_interleaved(&mut out);
        out
    }

    pub fn set_display_mode(&mut self, mode: &str) -> bool {
        let Some(parsed) = DisplayMode::from_name(mode) else {
            return false;
        };
        self.display_mode = parsed;
        self.clock.pacing = match parsed {
            DisplayMode::ClassicDs => FramePacing::ClassicDs30Fps,
            DisplayMode::Adaptive | DisplayMode::SplitScreen => FramePacing::SmoothInterpolated,
        };
        true
    }

    pub fn resize(&mut self, width: u32, height: u32, dpi_scale: f32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.dpi_scale = dpi_scale.max(0.5);
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.resize(self.width, self.height);
        }
    }

    pub fn tick_frame(&mut self, dt_ms: f32, cpu_ms: f32, gpu_ms: f32) -> bool {
        self.logic_tick = self.logic_tick.saturating_add(1);
        self.last_cpu_ms = cpu_ms;
        self.last_gpu_ms = gpu_ms;
        let delta_sec = dt_ms.clamp(0.0, 250.0) / 1000.0;
        self.clock.advance(delta_sec);
        self.camera_angle = (self.camera_angle + delta_sec * 0.4) % core::f32::consts::TAU;
        self.camera.eye = Vec3::new(
            self.camera_angle.sin() * 6.0,
            2.5,
            self.camera_angle.cos() * 6.0,
        );
        self.overlay.ring.push(dt_ms);
        if let Some(gpu) = self.gpu.as_ref() {
            let mvp = self.camera.view_projection(self.width, self.height);
            return gpu.render(mvp);
        }
        false
    }

    pub fn handle_f3_shortcut(&mut self, combo: &str) -> Option<String> {
        let shortcut = F3Shortcut::from_combo(combo)?;
        match self.overlay.handle_shortcut(shortcut) {
            F3Action::CopyJson => Some(self.debug_snapshot_json()),
            F3Action::StateChanged | F3Action::ClearedLog => None,
        }
    }

    pub fn is_f3_visible(&self) -> bool {
        self.overlay.flags.visible
    }

    pub fn debug_snapshot_json(&self) -> String {
        let (fps_instant, fps_min, fps_1p) = self.overlay.ring.fps_stats();
        let audio_m = self.synth.metrics();
        let snapshot = DebugSnapshot {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            target: "wasm32",
            rom_region: self.rom_region.clone(),
            rom_sha256_prefix: self.game_code.clone(),
            instance_id: self.instance_id,
            logic_tick: self.logic_tick,
            rng_seed: 0,
            rng_calls: 0,
            gpu_backend: self.gpu_backend.clone(),
            gpu_adapter: self.gpu_adapter.clone(),
            fps_instant,
            fps_min,
            fps_one_percent_low: fps_1p,
            cpu_ms: self.last_cpu_ms,
            gpu_ms: self.last_gpu_ms,
            draw_calls: u32::from(self.triangles > 0),
            triangles: self.triangles,
            active_textures: self.active_textures,
            vram_kb: self.vram_kb,
            width: self.width,
            height: self.height,
            dpi_scale: self.dpi_scale,
            display_mode: self.display_mode,
            audio_sseq_id: audio_m.active_sseq_id,
            audio_sbnk_id: audio_m.active_sbnk_id,
            audio_active_channels: audio_m.active_channels,
            audio_sample_rate: audio_m.sample_rate,
            audio_underruns: audio_m.underruns,
            map_name: self.selected_model.clone(),
            world_pos: [0.0, 0.0, 0.0],
            battle_turn: 0,
            heap_mib: (self.rom_bytes.len() as f32) / (1024.0 * 1024.0),
            opfs_cached_assets: self.opfs_cached_assets,
            net_rtt_ms: None,
            league: "Solo",
            replay_active: false,
            control_bridge: "window.playdqmj1",
        };
        snapshot.to_json()
    }

    pub async fn probe_gpu_for_canvas(
        &mut self,
        canvas: web_sys::HtmlCanvasElement,
    ) -> Result<String, JsValue> {
        let filter = self.active_filter();
        let mut gpu = WasmGpuState::init(canvas, self.width, self.height, filter).await?;
        if let Some(mesh) = self.current_mesh.as_ref() {
            gpu.upload_mesh(mesh, self.current_tex.as_ref(), filter);
        }
        let mvp = self.camera.view_projection(self.width, self.height);
        let _ = gpu.render(mvp);
        self.gpu_backend.clone_from(&gpu.backend);
        self.gpu_adapter.clone_from(&gpu.adapter_name);
        self.gpu = Some(gpu);
        Ok(format!(
            "{{\"backend\":\"{}\",\"adapter\":\"{}\"}}",
            self.gpu_backend, self.gpu_adapter
        ))
    }

    fn active_filter(&self) -> FilterMode {
        match self.display_mode {
            DisplayMode::ClassicDs => FilterMode::NearestDs,
            DisplayMode::Adaptive | DisplayMode::SplitScreen => FilterMode::LinearSmooth,
        }
    }
}
