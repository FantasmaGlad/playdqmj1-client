mod gpu;

use playdqmj1_audio::{AudioQuality, DsSynth};
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_core::formats::g3d::nsbmd::Nsbmd;
use playdqmj1_core::nds::Rom;
use playdqmj1_render::{
    AnimClock, Camera, DecodedMesh, DecodedTexture, FilterMode, FramePacing, Vec3,
    decode_model_mesh_with_tex_size, decode_texture,
};
use playdqmj1_ui::{
    BUILD_VERSION, DebugOverlay, DebugSnapshot, DisplayMode, F3Action, F3Shortcut, QualityPreset,
    VsyncMode,
    report::{gpu_json, model_json, rom_summary_json, sha256_prefix_from_hex},
};
use wasm_bindgen::prelude::*;

use crate::gpu::WasmGpuState;

#[wasm_bindgen]
#[derive(Debug)]
pub struct PlayDqmj1Session {
    instance_id: u8,
    rom_bytes: Vec<u8>,
    rom_region: String,
    game_code: String,
    rom_generation: u32,
    rom_sha256_prefix: String,
    model_paths: Vec<String>,
    selected_model: String,
    playable_sequences: Vec<(usize, String)>,
    current_mesh: Option<DecodedMesh>,
    current_tex: Option<DecodedTexture>,
    triangles: u32,
    active_textures: u32,
    vram_kb: u32,
    width: u32,
    height: u32,
    dpi_scale: f32,
    display_mode: DisplayMode,
    quality_preset: QualityPreset,
    vsync_mode: VsyncMode,
    clock: AnimClock,
    camera: Camera,
    orbit_center: Vec3,
    orbit_distance: f32,
    camera_angle: f32,
    synth: DsSynth,
    overlay: DebugOverlay,
    gpu: Option<WasmGpuState>,
    secondary_gpu: Option<WasmGpuState>,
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
            rom_generation: 0,
            rom_sha256_prefix: String::new(),
            model_paths: Vec::new(),
            selected_model: String::new(),
            playable_sequences: Vec::new(),
            current_mesh: None,
            current_tex: None,
            triangles: 0,
            active_textures: 0,
            vram_kb: 0,
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
            display_mode: DisplayMode::Adaptive,
            quality_preset: QualityPreset::Ultra,
            vsync_mode: VsyncMode::Auto,
            clock: AnimClock::new(60, FramePacing::SmoothInterpolated),
            camera: Camera::default_viewer(),
            orbit_center: Vec3::new(0.0, 1.0, 0.0),
            orbit_distance: 6.0,
            camera_angle: 0.0,
            synth: DsSynth::new(sample_rate),
            overlay: DebugOverlay::new(),
            gpu: None,
            secondary_gpu: None,
            gpu_backend: String::from("Uninitialized"),
            gpu_adapter: String::from("None"),
            last_cpu_ms: 0.0,
            last_gpu_ms: 0.0,
            logic_tick: 0,
            opfs_cached_assets: 0,
        }
    }

    pub fn version(&self) -> String {
        BUILD_VERSION.to_owned()
    }

    pub fn load_rom(&mut self, bytes: &[u8]) -> Result<String, JsValue> {
        let rom = Rom::parse(bytes).map_err(|err| JsValue::from_str(&err.to_string()))?;
        self.rom_region = format!("{:?}", rom.profile().region);
        rom.header().game_code_str().clone_into(&mut self.game_code);
        self.rom_generation = self.rom_generation.wrapping_add(1);
        self.rom_sha256_prefix = String::from("pending");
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
        self.playable_sequences.clear();
        if let Some(Ok(sdat_raw)) = rom.nitrofs().file_by_path(rom.profile().sdat_path)
            && let Ok(sdat) = Sdat::parse(sdat_raw)
        {
            self.playable_sequences = collect_playable_sequences(sdat_raw, &sdat);
            if let Some(&(first_seq, _)) = self.playable_sequences.first() {
                let _ = self.synth.load_sdat_sequence(&sdat, first_seq);
            }
        }
        let seq_count = self.playable_sequences.len();
        self.rom_bytes = bytes.to_vec();
        self.opfs_cached_assets = rom.nitrofs().entries().len() as u32;
        if !self.model_paths.is_empty() {
            let _ = self.select_model(0);
        }
        Ok(rom_summary_json(
            &self.rom_region,
            &self.game_code,
            self.model_paths.len(),
            seq_count,
        ))
    }

    pub fn rom_generation(&self) -> u32 {
        self.rom_generation
    }

    pub fn set_rom_sha256(&mut self, generation: u32, hex: &str) -> bool {
        if generation != self.rom_generation {
            return false;
        }
        let Some(prefix) = sha256_prefix_from_hex(hex) else {
            return false;
        };
        self.rom_sha256_prefix = prefix;
        true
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
        let mut tex_count = 0u32;
        let mut vram_bytes = 0usize;
        let mut first_tex: Option<DecodedTexture> = None;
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
        let (tex_w, tex_h) = first_tex.as_ref().map_or((64, 64), |t| (t.width, t.height));
        let mesh = bmd
            .models()
            .first()
            .map(|m| decode_model_mesh_with_tex_size(m, tex_w, tex_h));
        let tris = mesh.as_ref().map_or(0, |m| (m.indices.len() / 3) as u32);
        if let Some(m) = mesh.as_ref() {
            let (center, dist) = self.camera.fit_bounds(m.bounds_min, m.bounds_max);
            self.orbit_center = center;
            self.orbit_distance = dist;
        }
        let filter = self.active_filter();
        if let Some(m) = mesh.as_ref() {
            if let Some(gpu) = self.gpu.as_mut() {
                gpu.upload_mesh(m, first_tex.as_ref(), filter);
            }
            if let Some(sec) = self.secondary_gpu.as_mut() {
                sec.upload_mesh(m, first_tex.as_ref(), filter);
            }
        }
        self.current_mesh = mesh;
        self.current_tex = first_tex;
        self.selected_model.clone_from(&path);
        self.triangles = tris;
        self.active_textures = tex_count;
        self.vram_kb = (vram_bytes / 1024) as u32;
        Ok(model_json(&path, tris, tex_count))
    }

    pub fn sequence_count(&self) -> usize {
        self.playable_sequences.len()
    }

    pub fn sequence_name(&self, index: usize) -> Option<String> {
        self.playable_sequences
            .get(index)
            .map(|(seq_id, name)| format!("{seq_id}: {name}"))
    }

    pub fn select_sequence(&mut self, index: usize) -> bool {
        let seq_id = self
            .playable_sequences
            .get(index)
            .map_or(index, |&(id, _)| id);
        let Ok(rom) = Rom::parse(&self.rom_bytes) else {
            return false;
        };
        let Some(Ok(sdat_raw)) = rom.nitrofs().file_by_path(rom.profile().sdat_path) else {
            return false;
        };
        let Ok(sdat) = Sdat::parse(sdat_raw) else {
            return false;
        };
        self.synth.load_sdat_sequence(&sdat, seq_id)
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
        self.sync_pacing();
        true
    }

    pub fn set_quality(&mut self, preset: &str) -> bool {
        let Some(parsed) = QualityPreset::from_name(preset) else {
            return false;
        };
        self.quality_preset = parsed;
        self.synth.set_quality(match parsed {
            QualityPreset::Classic => AudioQuality::Classic,
            QualityPreset::High => AudioQuality::High,
            QualityPreset::Ultra => AudioQuality::Ultra,
        });
        self.sync_pacing();
        let filter = self.active_filter();
        if let Some(mesh) = self.current_mesh.as_ref() {
            if let Some(gpu) = self.gpu.as_mut() {
                gpu.upload_mesh(mesh, self.current_tex.as_ref(), filter);
            }
            if let Some(sec) = self.secondary_gpu.as_mut() {
                sec.upload_mesh(mesh, self.current_tex.as_ref(), filter);
            }
        }
        true
    }

    pub fn set_vsync(&mut self, unlocked: bool) -> bool {
        self.vsync_mode = VsyncMode::from_bool(unlocked);
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.set_vsync_unlocked(unlocked);
        }
        if let Some(sec) = self.secondary_gpu.as_mut() {
            sec.set_vsync_unlocked(unlocked);
        }
        true
    }

    pub fn resize(&mut self, width: u32, height: u32, dpi_scale: f32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.dpi_scale = dpi_scale.max(0.5);
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.resize(self.width, self.height);
        }
        if let Some(sec) = self.secondary_gpu.as_mut() {
            sec.resize(self.width, self.height);
        }
    }

    pub fn tick_frame(&mut self, dt_ms: f32, cpu_ms: f32, gpu_ms: f32) -> bool {
        self.logic_tick = self.logic_tick.saturating_add(1);
        self.last_cpu_ms = cpu_ms;
        self.last_gpu_ms = gpu_ms;
        let delta_sec = dt_ms.clamp(0.0, 250.0) / 1000.0;
        self.clock.advance(delta_sec);
        self.camera_angle = (self.camera_angle + delta_sec * 0.45) % core::f32::consts::TAU;
        let dist = self.orbit_distance;
        let c = self.orbit_center;
        self.camera.target = c;
        self.camera.eye = Vec3::new(
            c.x + self.camera_angle.sin() * dist,
            c.y + dist * 0.28,
            c.z + self.camera_angle.cos() * dist,
        );
        self.overlay.ring.push(dt_ms);
        let primary_ok = if let Some(gpu) = self.gpu.as_ref() {
            let mvp = self.camera.view_projection(self.width, self.height);
            gpu.render(mvp)
        } else {
            false
        };
        if let Some(sec) = self.secondary_gpu.as_ref()
            && matches!(
                self.display_mode,
                DisplayMode::ClassicDs | DisplayMode::SplitScreen | DisplayMode::DualWindow
            )
        {
            let mut top_cam = self.camera;
            top_cam.eye = Vec3::new(c.x, c.y + dist * 1.15, c.z + dist * 0.35);
            let mvp = top_cam.view_projection(self.width, self.height);
            let _ = sec.render(mvp);
        }
        primary_ok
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
            version: BUILD_VERSION.to_owned(),
            target: "wasm32",
            rom_region: self.rom_region.clone(),
            rom_sha256_prefix: self.rom_sha256_prefix.clone(),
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
            quality_preset: self.quality_preset,
            vsync_mode: self.vsync_mode,
            audio_sseq_id: audio_m.active_sseq_id,
            audio_sbnk_id: audio_m.active_sbnk_id,
            audio_active_channels: audio_m.active_channels,
            audio_sample_rate: audio_m.sample_rate,
            audio_underruns: audio_m.underruns,
            map_name: self.selected_model.clone(),
            world_pos: self.orbit_center.to_array(),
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
        let unlocked = self.vsync_mode == VsyncMode::Unlocked;
        let mut gpu = WasmGpuState::init(canvas, self.width, self.height, filter, unlocked).await?;
        if let Some(mesh) = self.current_mesh.as_ref() {
            gpu.upload_mesh(mesh, self.current_tex.as_ref(), filter);
        }
        let mvp = self.camera.view_projection(self.width, self.height);
        let _ = gpu.render(mvp);
        self.gpu_backend.clone_from(&gpu.backend);
        self.gpu_adapter.clone_from(&gpu.adapter_name);
        self.gpu = Some(gpu);
        Ok(gpu_json(&self.gpu_backend, &self.gpu_adapter))
    }

    pub async fn attach_secondary_canvas(
        &mut self,
        canvas: web_sys::HtmlCanvasElement,
    ) -> Result<bool, JsValue> {
        let filter = self.active_filter();
        let unlocked = self.vsync_mode == VsyncMode::Unlocked;
        let mut sec = WasmGpuState::init(canvas, self.width, self.height, filter, unlocked).await?;
        if let Some(mesh) = self.current_mesh.as_ref() {
            sec.upload_mesh(mesh, self.current_tex.as_ref(), filter);
        }
        self.secondary_gpu = Some(sec);
        Ok(true)
    }

    fn active_filter(&self) -> FilterMode {
        if self.display_mode == DisplayMode::ClassicDs
            || self.quality_preset == QualityPreset::Classic
        {
            FilterMode::NearestDs
        } else {
            FilterMode::LinearSmooth
        }
    }

    fn sync_pacing(&mut self) {
        self.clock.pacing = if self.display_mode == DisplayMode::ClassicDs
            || self.quality_preset == QualityPreset::Classic
        {
            FramePacing::ClassicDs30Fps
        } else {
            FramePacing::SmoothInterpolated
        };
    }
}

fn collect_playable_sequences(sdat_raw: &[u8], sdat: &Sdat<'_>) -> Vec<(usize, String)> {
    let sym_names = parse_sdat_seq_symbols(sdat_raw);
    let mut out = Vec::new();
    for (idx, entry) in sdat.sequences().iter().enumerate() {
        let Some(info) = entry else {
            continue;
        };
        let Ok(file) = sdat.file_data(info.file_id) else {
            continue;
        };
        if file.len() <= 64 {
            continue;
        }
        let label = sym_names
            .get(idx)
            .and_then(|s| (!s.is_empty()).then(|| s.clone()))
            .unwrap_or_else(|| format!("SEQ_{idx:03}"));
        out.push((idx, label));
    }
    out
}

fn parse_sdat_seq_symbols(sdat_raw: &[u8]) -> Vec<String> {
    let Some(sym_off) = read_u32_le(sdat_raw, 16).map(|v| v as usize) else {
        return Vec::new();
    };
    let Some(sym_block) = sdat_raw.get(sym_off..) else {
        return Vec::new();
    };
    if !sym_block.starts_with(b"SYMB") {
        return Vec::new();
    }
    let Some(seq_rec_off) = read_u32_le(sym_block, 8).map(|v| v as usize) else {
        return Vec::new();
    };
    let Some(count) = read_u32_le(sym_block, seq_rec_off).map(|v| (v as usize).min(4_096)) else {
        return Vec::new();
    };
    let mut names = Vec::with_capacity(count);
    for i in 0..count {
        let name = read_u32_le(sym_block, seq_rec_off + 4 + i * 4)
            .filter(|&off| off != 0)
            .and_then(|off| sym_block.get(off as usize..))
            .map_or_default(|slice| {
                let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
                String::from_utf8_lossy(&slice[..end]).into_owned()
            });
        names.push(name);
    }
    names
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
