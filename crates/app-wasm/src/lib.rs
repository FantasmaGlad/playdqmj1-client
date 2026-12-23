mod picture;
mod report;
mod rom_source;
mod surfaces;

use core::time::Duration;
use std::collections::VecDeque;

use playdqmj1_audio::{AudioCommand, CommandMemory, PlayerReport};
use playdqmj1_engine::contract;
use playdqmj1_engine::diagnostics::{SurfaceStats, cause, report::gpu_json};
use playdqmj1_engine::rom_store::MAX_ROM_BYTES;
use playdqmj1_engine::{
    BUILD_VERSION, Display, DisplayConfig, Key, KeyPress, Redraws, SequenceJob, SequenceStep,
    Session, SettingChange, Stopwatch, VsyncMode, Window, longest_work_ms,
};
use playdqmj1_gfx::AdapterChoice;
use playdqmj1_ui::{FrameWaits, Frontend, UiEvent};
use wasm_bindgen::prelude::*;

use crate::report::{platform_report, platform_report_without_display};
use crate::rom_source::JsRomSource;
use crate::surfaces::{CONTEXT_LOST, WatchedCanvas};

#[wasm_bindgen]
#[derive(Debug)]
pub struct PlayDqmj1Session {
    frontend: Frontend,
    sounds: CommandMemory,
    replayed: VecDeque<AudioCommand>,
    music: Option<SequenceJob>,
    display: Option<Display>,
    canvas: Option<WatchedCanvas>,
    width: u32,
    height: u32,
    dpi_scale: f32,
    redraws: Redraws,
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
        let mut session = Session::new(instance_id);
        session.apply(SettingChange::Vsync(VsyncMode::Auto));
        Self {
            frontend: Frontend::in_page(session),
            sounds: CommandMemory::default(),
            replayed: VecDeque::new(),
            music: None,
            display: None,
            canvas: None,
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
            redraws: Redraws::default(),
        }
    }

    pub fn version(&self) -> String {
        BUILD_VERSION.to_owned()
    }

    pub fn load_rom(&mut self, rom: js_sys::Uint8Array) -> Result<String, JsValue> {
        let source = Box::new(JsRomSource::new(rom));
        let summary = self.session().load_rom(source).map_err(js_error)?;
        self.frontend.menu.open = false;
        Ok(summary.to_json())
    }

    pub fn max_rom_bytes() -> u32 {
        u32::try_from(MAX_ROM_BYTES).unwrap_or(u32::MAX)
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
        let command = self.replayed.pop_front().or_else(|| self.new_command())?;
        let (tag, payload) = command.into_parts();
        Some(AudioMessage { tag, payload })
    }

    pub fn replay_audio(&mut self) {
        self.replayed = self.sounds.replay().collect();
    }

    pub fn report_audio(&mut self, words: &[u32], latency_seconds: Option<f64>) -> bool {
        let Some(mut report) = PlayerReport::from_words(words) else {
            return false;
        };
        let latency = latency_seconds.map(Duration::try_from_secs_f64);
        report.output.set_latency(latency.and_then(Result::ok));
        self.sounds.forget_ended(&report);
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
        self.width = width;
        self.height = height;
        let dpi_scale = dpi_scale.max(0.5);
        if dpi_scale.to_bits() != self.dpi_scale.to_bits() {
            self.redraws.forget_screen();
        }
        self.dpi_scale = dpi_scale;
        self.frontend.dpi_scale = dpi_scale;
        if let Some(display) = self.display.as_mut() {
            display.resize(Window::Main, self.width, self.height);
        }
    }

    pub fn resize_secondary(&mut self, width: u32, height: u32) {
        if let Some(display) = self.display.as_mut() {
            display.resize(Window::Secondary, width, height);
        }
    }

    pub fn tick_frame(&mut self, dt_ms: f32) -> bool {
        let limit = self.frontend.session.settings().limit;
        let gpu_ms = self
            .display
            .as_ref()
            .map_or(Err(cause::PENDING), Display::gpu_ms);
        let work_ms = longest_work_ms(self.frontend.session.cpu_ms, gpu_ms);
        let Some(dt_ms) = self.redraws.due_after(dt_ms, limit, work_ms) else {
            return false;
        };
        let surface = self.surface_stats();
        let Some(display) = self.display.as_mut() else {
            self.frontend.session.advance(dt_ms, f32::NAN);
            return false;
        };
        if self.canvas.as_ref().is_some_and(WatchedCanvas::is_lost) {
            display.lose_device(CONTEXT_LOST);
        }
        display.set_refresh_hz(self.redraws.screen_hz());
        let clock = web_sys::window().and_then(|window| window.performance());
        match clock.as_ref() {
            Some(clock) => display.acquire_timed(dt_ms, || clock.now()),
            None => display.acquire(dt_ms),
        }
        let waits = FrameWaits {
            acquire_ms: display.acquire_wait_ms(),
            idle_ms: None,
        };
        let stats = self
            .frontend
            .frame(display, dt_ms, waits, |d| platform_report(d, surface));
        match clock.as_ref() {
            Some(clock) => display.present_timed(|| clock.now()),
            None => display.present(),
        }
        stats.scene.is_some()
    }

    pub fn key_down(
        &mut self,
        code: &str,
        repeat: bool,
        command: bool,
        shift: bool,
    ) -> Option<String> {
        let event = self.frontend.key_down(KeyPress {
            key: Key::from_code(code)?,
            repeat,
            command,
            shift,
        })?;
        Some(self.event_json(event))
    }

    pub fn key_up(&mut self, code: &str) {
        if let Some(key) = Key::from_code(code) {
            self.frontend.key_up(key);
        }
    }

    pub fn pointer_move(&mut self, x: i32, y: i32) {
        self.frontend.pointer_moved(Some((x, y)));
    }

    pub fn pointer_leave(&mut self) {
        self.frontend.pointer_moved(None);
    }

    pub fn pointer_target(&self) -> String {
        self.frontend.pointer_target().id().to_owned()
    }

    pub fn pointer_down(&mut self) -> Option<String> {
        let event = self.frontend.pointer_down()?;
        Some(self.event_json(event))
    }

    pub fn focus_lost(&mut self) {
        self.frontend.focus_lost();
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
        let config = DisplayConfig {
            adapter: AdapterChoice::Fastest,
            unlocked: self.frontend.session.settings().vsync == VsyncMode::Unlocked,
        };
        let canvas = WatchedCanvas::new(canvas)?;
        let mut display = Display::create(
            canvas.source().replaceable(),
            (self.width, self.height),
            config,
            self.frontend.atlas(),
        )
        .await
        .map_err(js_error)?;
        let json = display
            .adapter()
            .map(|summary| gpu_json(&summary.backend, &summary.name))
            .ok_or_else(|| js_error("gpu not initialized"))?;
        if let Some(clock) = web_sys::window().and_then(|window| window.performance()) {
            display.set_stopwatch(Stopwatch::new(move || clock.now()));
        }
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
        display
            .attach(
                Window::Secondary,
                surfaces::canvas_source(canvas.clone()),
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

    fn new_command(&mut self) -> Option<AudioCommand> {
        let command = self.session().next_audio_command().or_else(|| {
            self.prepare_music();
            self.session().next_audio_command()
        })?;
        self.sounds.remember(&command);
        Some(command)
    }

    fn prepare_music(&mut self) {
        let job = self.music.take();
        let session = &mut self.frontend.session;
        match job.filter(|job| session.is_awaited(job.ticket())) {
            Some(job) => match job.step() {
                SequenceStep::Working(job) => self.music = Some(job),
                SequenceStep::Ready(result) => session.finish_sequence(result),
            },
            None => self.music = session.progress_sequence(),
        }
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
}
