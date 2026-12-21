mod display;
mod snapshot;

use playdqmj1_audio::{AudioQuality, DsSynth};
use playdqmj1_core::formats::audio::Sdat;
use playdqmj1_engine::{
    BUILD_VERSION, DisplayMode, DsClock, LoadedModel, ModelCatalog, Orbit, QualityPreset, RomStore,
    Settings, VsyncMode,
};
use playdqmj1_gfx::{DrawStats, FilterMode};
use playdqmj1_ui::report::{gpu_json, model_json, rom_summary_json, sha256_prefix_from_hex};
use playdqmj1_ui::{DebugOverlay, F3Action, F3Shortcut};
use wasm_bindgen::prelude::*;

use crate::display::Display;

const MIN_SEQUENCE_BYTES: usize = 64;
const MAX_AUDIO_FRAMES: usize = 8_192;
const NANOS_PER_MS: f64 = 1_000_000.0;

#[derive(Debug, Default)]
struct RomState {
    store: Option<RomStore>,
    catalog: ModelCatalog,
    generation: u32,
    region: String,
    game_code: String,
    sha256_prefix: String,
    sequences: Vec<(usize, String)>,
}

#[wasm_bindgen]
#[derive(Debug)]
pub struct PlayDqmj1Session {
    instance_id: u8,
    rom: RomState,
    model: Option<LoadedModel>,
    settings: Settings,
    width: u32,
    height: u32,
    dpi_scale: f32,
    clock: DsClock,
    orbit: Orbit,
    synth: DsSynth,
    overlay: DebugOverlay,
    display: Option<Display>,
    last_cpu_ms: f32,
    last_draw: Option<DrawStats>,
    frame_index: u64,
    audio_underruns: Option<u32>,
}

fn js_error(err: impl core::fmt::Display) -> JsValue {
    JsValue::from_str(&err.to_string())
}

#[wasm_bindgen]
impl PlayDqmj1Session {
    #[wasm_bindgen(constructor)]
    pub fn new(sample_rate: u32, instance_id: u8) -> Self {
        Self {
            instance_id,
            rom: RomState {
                region: String::from("unloaded"),
                ..RomState::default()
            },
            model: None,
            settings: Settings::default(),
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
            clock: DsClock::default(),
            orbit: Orbit::default(),
            synth: DsSynth::new(sample_rate),
            overlay: DebugOverlay::new(),
            display: None,
            last_cpu_ms: 0.0,
            last_draw: None,
            frame_index: 0,
            audio_underruns: None,
        }
    }

    pub fn version(&self) -> String {
        BUILD_VERSION.to_owned()
    }

    pub fn load_rom(&mut self, bytes: &[u8]) -> Result<String, JsValue> {
        let store = RomStore::load(bytes.to_vec()).map_err(js_error)?;
        let header = store.index().header();
        self.rom.region = format!("{:?}", store.index().profile().region).to_ascii_lowercase();
        header.game_code_str().clone_into(&mut self.rom.game_code);
        self.rom.generation = self.rom.generation.wrapping_add(1);
        self.rom.sha256_prefix = String::from("pending");
        self.rom.catalog = ModelCatalog::scan(&store);
        self.rom.sequences = playable_sequences(&store);
        self.rom.store = Some(store);
        if let Some(&(first, _)) = self.rom.sequences.first() {
            self.load_sequence(first);
        }
        self.model = None;
        if !self.rom.catalog.models().is_empty()
            && let Err(err) = self.select_model(0)
        {
            self.overlay.push_log(
                err.as_string()
                    .unwrap_or_else(|| String::from("model load failed")),
            );
        }
        Ok(rom_summary_json(
            &self.rom.region,
            &self.rom.game_code,
            self.rom.catalog.models().len(),
            self.rom.sequences.len(),
        ))
    }

    pub fn rom_generation(&self) -> u32 {
        self.rom.generation
    }

    pub fn set_rom_sha256(&mut self, generation: u32, hex: &str) -> bool {
        if generation != self.rom.generation {
            return false;
        }
        let Some(prefix) = sha256_prefix_from_hex(hex) else {
            return false;
        };
        self.rom.sha256_prefix = prefix;
        true
    }

    pub fn model_count(&self) -> usize {
        self.rom.catalog.models().len()
    }

    pub fn model_name(&self, index: usize) -> Option<String> {
        self.rom
            .catalog
            .models()
            .get(index)
            .map(|m| m.label.clone())
    }

    pub fn select_model(&mut self, index: usize) -> Result<String, JsValue> {
        let store = self
            .rom
            .store
            .as_ref()
            .ok_or_else(|| js_error("no rom loaded"))?;
        let loaded = self.rom.catalog.load(store, index).map_err(js_error)?;
        self.orbit.frame(&loaded);
        let filter = self.filter();
        if let Some(display) = self.display.as_mut() {
            display.renderer.set_model(Some(&loaded), filter);
        }
        let triangles = (loaded.mesh.indices.len() / 3) as u32;
        let textures = loaded.textures.images.iter().flatten().count() as u32;
        let json = model_json(&loaded.label, triangles, textures);
        self.model = Some(loaded);
        Ok(json)
    }

    pub fn sequence_count(&self) -> usize {
        self.rom.sequences.len()
    }

    pub fn sequence_name(&self, index: usize) -> Option<String> {
        self.rom
            .sequences
            .get(index)
            .map(|(id, name)| format!("{id}: {name}"))
    }

    pub fn select_sequence(&mut self, index: usize) -> bool {
        let Some(&(id, _)) = self.rom.sequences.get(index) else {
            return false;
        };
        self.load_sequence(id)
    }

    pub fn render_audio_block(&mut self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames.min(MAX_AUDIO_FRAMES) * 2];
        self.synth.render_interleaved(&mut out);
        out
    }

    pub fn set_display_mode(&mut self, mode: &str) -> bool {
        let Some(parsed) = DisplayMode::from_id(mode) else {
            return false;
        };
        self.settings.display = parsed;
        if parsed != DisplayMode::DualWindow
            && let Some(display) = self.display.as_mut()
        {
            display.secondary = None;
        }
        self.refresh_model();
        true
    }

    pub fn set_quality(&mut self, preset: &str) -> bool {
        let Some(parsed) = QualityPreset::from_id(preset) else {
            return false;
        };
        self.settings.quality = parsed;
        self.synth.set_quality(match parsed {
            QualityPreset::Classic => AudioQuality::Classic,
            QualityPreset::High => AudioQuality::High,
            QualityPreset::Ultra => AudioQuality::Ultra,
        });
        self.refresh_model();
        true
    }

    pub fn set_vsync(&mut self, unlocked: bool) -> bool {
        self.settings.vsync = VsyncMode::from_unlocked(unlocked);
        if let Some(display) = self.display.as_mut() {
            display.set_unlocked(unlocked);
        }
        true
    }

    pub fn resize(&mut self, width: u32, height: u32, dpi_scale: f32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.dpi_scale = dpi_scale.max(0.5);
        if let Some(display) = self.display.as_mut() {
            display.resize_main(self.width, self.height);
        }
    }

    pub fn resize_secondary(&mut self, width: u32, height: u32) {
        if let Some(display) = self.display.as_mut() {
            display.resize_secondary(width, height);
        }
    }

    pub fn tick_frame(&mut self, dt_ms: f32, cpu_ms: f32) -> bool {
        self.frame_index = self.frame_index.saturating_add(1);
        self.last_cpu_ms = cpu_ms;
        self.overlay.ring.push(dt_ms);
        let elapsed_ns = (f64::from(dt_ms.max(0.0)) * NANOS_PER_MS) as u64;
        let steps = self.clock.advance(elapsed_ns);
        self.orbit.step(steps.steps);
        let Some(display) = self.display.as_mut() else {
            return false;
        };
        match display.render(self.settings.display, &self.orbit, steps.alpha) {
            Ok(stats) => {
                self.last_draw = stats;
                stats.is_some()
            }
            Err(err) => {
                self.overlay.push_log(err.to_string());
                false
            }
        }
    }

    pub fn report_audio_underruns(&mut self, count: u32) {
        self.audio_underruns = Some(count);
    }

    pub fn clear_audio_output(&mut self) {
        self.audio_underruns = None;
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
        self.debug_snapshot().to_json()
    }

    pub async fn probe_gpu_for_canvas(
        &mut self,
        canvas: web_sys::HtmlCanvasElement,
    ) -> Result<String, JsValue> {
        let unlocked = self.settings.vsync == VsyncMode::Unlocked;
        let mut display = Display::create(canvas, self.width, self.height, unlocked)
            .await
            .map_err(js_error)?;
        display
            .renderer
            .set_model(self.model.as_ref(), self.filter());
        let summary = display.renderer.ctx.summary.clone();
        self.display = Some(display);
        Ok(gpu_json(&summary.backend, &summary.name))
    }

    pub fn attach_secondary_canvas(
        &mut self,
        canvas: &web_sys::HtmlCanvasElement,
    ) -> Result<bool, JsValue> {
        let unlocked = self.settings.vsync == VsyncMode::Unlocked;
        let display = self
            .display
            .as_mut()
            .ok_or_else(|| js_error("gpu not initialized"))?;
        display
            .attach_secondary(canvas, unlocked)
            .map_err(js_error)?;
        Ok(true)
    }

    pub fn detach_secondary_canvas(&mut self) {
        if let Some(display) = self.display.as_mut() {
            display.secondary = None;
        }
    }
}

impl PlayDqmj1Session {
    const fn filter(&self) -> FilterMode {
        if self.settings.ds_native() {
            FilterMode::NearestDs
        } else {
            FilterMode::LinearSmooth
        }
    }

    fn refresh_model(&mut self) {
        let filter = self.filter();
        if let Some(display) = self.display.as_mut() {
            display.renderer.set_model(self.model.as_ref(), filter);
        }
    }

    fn load_sequence(&mut self, id: usize) -> bool {
        let Some(store) = self.rom.store.as_ref() else {
            return false;
        };
        let path = store.index().profile().sdat_path;
        let loaded = match store.file_by_path(path) {
            Some(Ok(raw)) => {
                Sdat::parse(raw).is_ok_and(|sdat| self.synth.load_sdat_sequence(&sdat, id))
            }
            Some(Err(_)) | None => false,
        };
        if !loaded {
            self.overlay
                .push_log(format!("sequence {id} could not be loaded"));
        }
        loaded
    }
}

fn playable_sequences(store: &RomStore) -> Vec<(usize, String)> {
    let path = store.index().profile().sdat_path;
    let Some(Ok(raw)) = store.file_by_path(path) else {
        return Vec::new();
    };
    let Ok(sdat) = Sdat::parse(raw) else {
        return Vec::new();
    };
    let symbols = sdat.sequence_symbols();
    sdat.sequences()
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let info = entry.as_ref()?;
            let file = sdat.file_data(info.file_id).ok()?;
            (file.len() > MIN_SEQUENCE_BYTES).then(|| {
                let label = symbols
                    .get(index)
                    .and_then(Option::clone)
                    .unwrap_or_else(|| format!("SEQ_{index:03}"));
                (index, label)
            })
        })
        .collect()
}
