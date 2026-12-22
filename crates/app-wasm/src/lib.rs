mod rom_source;
mod surfaces;

use playdqmj1_audio::PlayerReport;
use playdqmj1_engine::contract;
use playdqmj1_engine::diagnostics::{SurfaceStats, report::gpu_json};
use playdqmj1_engine::rom_store::MAX_ROM_BYTES;
use playdqmj1_engine::{
    BUILD_VERSION, Display, Key, KeyPress, PlatformReport, Session, SettingChange, VsyncMode,
    Window,
};
use playdqmj1_gfx::GpuContext;
use playdqmj1_ui::{FrameTiming, Frontend, UiEvent};
use wasm_bindgen::prelude::*;

use crate::rom_source::JsRomSource;

const TARGET: &str = "wasm32";
const CPU_SCOPE: &str = "tick_frame";

#[wasm_bindgen]
#[derive(Debug)]
pub struct PlayDqmj1Session {
    frontend: Frontend,
    display: Option<Display>,
    canvas: Option<web_sys::HtmlCanvasElement>,
    width: u32,
    height: u32,
    dpi_scale: f32,
}

#[wasm_bindgen]
#[derive(Debug)]
pub struct AudioMessage {
    tag: u8,
    payload: Vec<u8>,
}

#[wasm_bindgen]
impl AudioMessage {
    pub fn tag(&self) -> u8 {
        self.tag
    }

    pub fn take_payload(&mut self) -> Vec<u8> {
        core::mem::take(&mut self.payload)
    }
}

fn js_error(err: impl core::fmt::Display) -> JsValue {
    JsValue::from_str(&err.to_string())
}

#[wasm_bindgen]
impl PlayDqmj1Session {
    #[wasm_bindgen(constructor)]
    pub fn new(instance_id: u8) -> Self {
        Self {
            frontend: Frontend::new(Session::new(instance_id)),
            display: None,
            canvas: None,
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
        }
    }

    pub fn version(&self) -> String {
        BUILD_VERSION.to_owned()
    }

    pub fn load_rom(&mut self, rom: js_sys::Uint8Array) -> Result<String, JsValue> {
        let source = Box::new(JsRomSource::new(rom));
        let summary = self.session().load_rom(source).map_err(js_error)?;
        Ok(summary.to_json())
    }

    pub fn max_rom_bytes() -> u32 {
        u32::try_from(MAX_ROM_BYTES).unwrap_or(u32::MAX)
    }

    pub fn rom_reading(&mut self, done: u32, total: u32) {
        self.frontend.rom_reading(u64::from(done), u64::from(total));
    }

    pub fn refuse_rom(&mut self, reason: &str) {
        self.frontend.refuse_rom(reason);
    }

    pub fn is_rom_ready(&self) -> bool {
        self.frontend.session.is_rom_ready()
    }

    pub fn rom_generation(&self) -> u32 {
        self.frontend.session.rom_generation()
    }

    pub fn set_rom_sha256(&mut self, generation: u32, hex: &str) -> bool {
        self.session().set_rom_sha256_hex(generation, hex)
    }

    pub fn model_count(&self) -> usize {
        self.frontend.session.models().len()
    }

    pub fn model_name(&self, index: usize) -> Option<String> {
        let models = self.frontend.session.models();
        models.get(index).map(|m| m.label.clone())
    }

    pub fn select_model(&mut self, index: usize) -> Result<String, JsValue> {
        let summary = self.session().select_model(index).map_err(js_error)?;
        Ok(summary.to_json())
    }

    pub fn sequence_count(&self) -> usize {
        self.frontend.session.sequences().len()
    }

    pub fn sequence_name(&self, index: usize) -> Option<String> {
        let sequences = self.frontend.session.sequences();
        sequences
            .get(index)
            .map(|(id, name)| format!("{id}: {name}"))
    }

    pub fn select_sequence(&mut self, index: usize) -> bool {
        self.session().select_sequence(index)
    }

    pub fn next_audio_command(&mut self) -> Option<AudioMessage> {
        let (tag, payload) = self.session().next_audio_command()?.into_parts();
        Some(AudioMessage { tag, payload })
    }

    pub fn report_audio(&mut self, words: &[u32]) -> bool {
        let Some(report) = PlayerReport::from_words(words) else {
            return false;
        };
        self.session().report_audio(report, None);
        true
    }

    pub fn clear_audio_report(&mut self) {
        self.session().report_audio(PlayerReport::default(), None);
    }

    pub fn set_setting(&mut self, setting: &str, value: &str) -> bool {
        let Some(change) = SettingChange::from_ids(setting, value) else {
            return false;
        };
        self.session().apply(change);
        true
    }

    pub fn settings_json(&self) -> String {
        contract::settings_json(self.frontend.session.settings())
    }

    pub fn preferences(&self) -> String {
        self.frontend.session.preferences()
    }

    pub fn restore_preferences(&mut self, text: &str) {
        self.session().restore_preferences(text);
    }

    pub fn resize(&mut self, width: u32, height: u32, dpi_scale: f32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.dpi_scale = dpi_scale.max(0.5);
        if let Some(display) = self.display.as_mut() {
            display.resize(Window::Main, self.width, self.height);
        }
    }

    pub fn resize_secondary(&mut self, width: u32, height: u32) {
        if let Some(display) = self.display.as_mut() {
            display.resize(Window::Secondary, width.max(1), height.max(1));
        }
    }

    pub fn tick_frame(&mut self, dt_ms: f32, cpu_ms: f32) -> bool {
        let surface = self.surface_stats();
        let Some(display) = self.display.as_mut() else {
            self.frontend.session.advance(dt_ms, cpu_ms);
            return false;
        };
        let timing = FrameTiming { dt_ms, cpu_ms };
        let result = self
            .frontend
            .frame(display, timing, |d| platform_report(d, surface));
        match result {
            Ok(frame) => {
                if frame.lost == Some(Window::Main) {
                    self.recreate_main();
                }
                frame.stats.scene.is_some()
            }
            Err(err) => {
                self.frontend.session.log.push(err.to_string());
                false
            }
        }
    }

    pub fn key_down(&mut self, code: &str, repeat: bool, command: bool) -> Option<String> {
        let event = self.frontend.key_down(KeyPress {
            key: Key::from_code(code)?,
            repeat,
            command,
        })?;
        Some(self.event_json(event))
    }

    pub fn pointer_down(&self) -> Option<String> {
        let event = self.frontend.pointer_down()?;
        Some(self.event_json(event))
    }

    pub fn key_up(&mut self, code: &str) {
        if let Some(key) = Key::from_code(code) {
            self.frontend.key_up(key);
        }
    }

    pub fn is_f3_visible(&self) -> bool {
        self.frontend.flags.visible
    }

    pub fn is_menu_open(&self) -> bool {
        self.frontend.menu.open
    }

    pub fn debug_snapshot_json(&self) -> String {
        let surface = self.surface_stats();
        let report = self.display.as_ref().map_or_else(
            || platform_report_without_display(surface),
            |d| platform_report(d, surface),
        );
        self.frontend.session.snapshot(report).to_json()
    }

    pub async fn probe_gpu_for_canvas(
        &mut self,
        canvas: web_sys::HtmlCanvasElement,
    ) -> Result<String, JsValue> {
        let instance = GpuContext::new_instance();
        let surface = surfaces::canvas_surface(&instance, &canvas).map_err(js_error)?;
        let unlocked = self.frontend.session.settings().vsync == VsyncMode::Unlocked;
        let display = Display::create(
            instance,
            surface,
            (self.width, self.height),
            unlocked,
            self.frontend.atlas(),
        )
        .await
        .map_err(js_error)?;
        let summary = &display.renderer.ctx.summary;
        let json = gpu_json(&summary.backend, &summary.name);
        self.display = Some(display);
        self.canvas = Some(canvas);
        Ok(json)
    }

    pub fn attach_secondary_canvas(
        &mut self,
        canvas: &web_sys::HtmlCanvasElement,
    ) -> Result<bool, JsValue> {
        let display = self
            .display
            .as_mut()
            .ok_or_else(|| js_error("gpu not initialized"))?;
        let surface =
            surfaces::canvas_surface(&display.renderer.ctx.instance, canvas).map_err(js_error)?;
        display
            .attach(
                Window::Secondary,
                surface,
                (canvas.width(), canvas.height()),
            )
            .map_err(js_error)?;
        Ok(true)
    }

    pub fn detach_secondary_canvas(&mut self) {
        if let Some(display) = self.display.as_mut() {
            display.detach(Window::Secondary);
        }
    }
}

impl PlayDqmj1Session {
    const fn session(&mut self) -> &mut Session {
        &mut self.frontend.session
    }

    fn event_json(&self, event: UiEvent) -> String {
        match event {
            UiEvent::OpenRom => contract::open_rom_json(),
            UiEvent::CopySnapshot => contract::copy_snapshot_json(&self.debug_snapshot_json()),
            UiEvent::SettingChanged(change) => contract::setting_changed_json(change),
        }
    }

    const fn surface_stats(&self) -> Option<SurfaceStats> {
        if self.display.is_none() {
            return None;
        }
        Some(SurfaceStats {
            width: self.width,
            height: self.height,
            dpi_scale: self.dpi_scale,
        })
    }

    fn recreate_main(&mut self) {
        let (Some(display), Some(canvas)) = (self.display.as_mut(), self.canvas.as_ref()) else {
            return;
        };
        let attached = surfaces::canvas_surface(&display.renderer.ctx.instance, canvas)
            .map_err(|err| err.to_string())
            .and_then(|surface| {
                display
                    .attach(Window::Main, surface, (self.width, self.height))
                    .map_err(|err| err.to_string())
            });
        if let Err(err) = attached {
            self.frontend.session.log.push(err);
        }
    }
}

fn platform_report(display: &Display, surface: Option<SurfaceStats>) -> PlatformReport {
    PlatformReport {
        gpu: Some(display.report()),
        ..platform_report_without_display(surface)
    }
}

fn platform_report_without_display(surface: Option<SurfaceStats>) -> PlatformReport {
    PlatformReport {
        target: TARGET,
        cpu_scope: CPU_SCOPE,
        gpu: None,
        surface,
        memory_bytes: surfaces::module_memory_bytes(),
    }
}
