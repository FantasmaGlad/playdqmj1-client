mod files;
mod keyboard;
mod music;
mod pacing;
mod pointer;
mod storage;
#[cfg(all(test, target_os = "linux"))]
mod window_tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use playdqmj1_engine::diagnostics::SurfaceStats;
use playdqmj1_engine::{
    Display, DisplayConfig, DisplayMode, PlatformReport, SequenceResult, Session, SettingChange,
    Stopwatch, SurfaceSource, VsyncMode, Window as Screen,
};
use playdqmj1_gfx::AdapterChoice;
use playdqmj1_ui::{FrameWaits, Frontend};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

use crate::audio_out::AudioOutput;
use crate::clipboard::Clipboard;
use crate::pacer::Pacer;
use crate::rom_file::{RomEvent, RomReader, Ticket};
use crate::screen_watch::ScreenWatch;
use crate::window::{
    is_wayland, main_attributes, remember_geometry, secondary_attributes, takes_drops,
};
use storage::Storage;

pub const TARGET: &str = "native";
pub const CPU_SCOPE: &str = "tick_frame";

#[derive(Debug)]
pub enum AppEvent {
    Rom(Ticket, RomEvent),
    Chosen(Option<PathBuf>),
    Music(SequenceResult),
}

#[derive(Debug)]
struct Windows {
    main: Arc<Window>,
    secondary: Option<Arc<Window>>,
    display: Display,
}

#[derive(Debug)]
pub struct NativeApp {
    frontend: Frontend,
    audio: Option<AudioOutput>,
    windows: Option<Windows>,
    fullscreen: bool,
    storage: Storage,
    clipboard: Clipboard,
    events: EventLoopProxy<AppEvent>,
    reader: RomReader,
    choosing: bool,
    modifiers: ModifiersState,
    focused: bool,
    pacer: Pacer,
    last_frame: Option<Instant>,
    last_work: Option<Instant>,
    last_acquire: Instant,
    acquire_ms: f32,
    screen: ScreenWatch,
    failed: Option<String>,
}

impl NativeApp {
    pub fn new(rom: Option<PathBuf>, fullscreen: bool, events: EventLoopProxy<AppEvent>) -> Self {
        let mut frontend = Frontend::new(Session::new(0));
        let storage = Storage::open(&mut frontend.session);
        let audio = match AudioOutput::open() {
            Ok(audio) => Some(audio),
            Err(err) => {
                frontend.session.log.push(err);
                None
            }
        };
        let last_rom = storage.preferences.rom().map(Path::to_owned);
        let mut app = Self {
            frontend,
            audio,
            windows: None,
            fullscreen: fullscreen || storage.preferences.fullscreen,
            storage,
            clipboard: Clipboard::default(),
            events,
            reader: RomReader::default(),
            choosing: false,
            modifiers: ModifiersState::empty(),
            focused: true,
            pacer: Pacer::new(Instant::now()),
            last_frame: None,
            last_work: None,
            last_acquire: Instant::now(),
            acquire_ms: 0.0,
            screen: ScreenWatch::default(),
            failed: None,
        };
        if let Some(path) = rom.or(last_rom) {
            app.open_rom(path);
        }
        app
    }

    pub fn into_failure(self) -> Option<String> {
        self.storage.finish(self.failed)
    }

    fn open_main(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let attributes = main_attributes(event_loop, &self.storage.preferences, self.fullscreen);
        let main = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|err| format!("window creation failed: {err}"))?,
        );
        self.frontend.takes_drops = takes_drops(is_wayland(event_loop));
        self.frontend.dpi_scale = main.scale_factor() as f32;
        let size = main.inner_size();
        let config = DisplayConfig {
            adapter: AdapterChoice::Fastest,
            unlocked: self.frontend.session.settings().vsync == VsyncMode::Unlocked,
        };
        let mut display = pollster::block_on(Display::create(
            window_source(&main).on_display(event_loop.owned_display_handle()),
            (size.width, size.height),
            config,
            self.frontend.atlas(),
        ))
        .map_err(|err| err.to_string())?;
        let start = Instant::now();
        display.set_stopwatch(Stopwatch::new(move || milliseconds(start.elapsed())));
        self.windows = Some(Windows {
            main,
            secondary: None,
            display,
        });
        Ok(())
    }

    fn pump_audio(&mut self) {
        self.prepare_music();
        let Some(audio) = self.audio.as_ref() else {
            while self.frontend.session.next_audio_command().is_some() {}
            return;
        };
        while let Some(command) = self.frontend.session.next_audio_command() {
            if !audio.send(command) {
                self.frontend.session.log.push("audio thread stopped");
            }
        }
        if let Some(report) = audio.report() {
            self.frontend
                .session
                .report_audio(report, Some(audio.xruns()));
        }
    }

    fn sync_secondary(&mut self, event_loop: &ActiveEventLoop) {
        let dual = self.frontend.session.settings().display == DisplayMode::DualWindow;
        let Some(windows) = self.windows.as_mut() else {
            return;
        };
        if !dual {
            if windows.secondary.take().is_some() {
                windows.display.detach(Screen::Secondary);
            }
            return;
        }
        if windows.secondary.is_some() {
            return;
        }
        if let Err(err) = open_secondary(windows, event_loop) {
            self.frontend.session.log.push(err);
            self.frontend
                .session
                .apply(SettingChange::Display(DisplayMode::Adaptive));
        }
    }

    fn acquire(&mut self) {
        let Some(windows) = self.windows.as_mut() else {
            return;
        };
        let start = Instant::now();
        let elapsed_ms = milliseconds(start.duration_since(self.last_acquire));
        self.last_acquire = start;
        windows
            .display
            .acquire_timed(elapsed_ms as f32, || milliseconds(start.elapsed()));
        self.acquire_ms += windows.display.acquire_wait_ms().unwrap_or_default();
    }

    fn waits(&mut self, start: Instant) -> FrameWaits {
        let acquire_ms = core::mem::take(&mut self.acquire_ms);
        let between_ms = |end| milliseconds(start.duration_since(end)) as f32;
        let idle_ms = self.last_work.map(between_ms);
        FrameWaits {
            acquire_ms: Some(acquire_ms),
            idle_ms: idle_ms.map(|ms| (ms - acquire_ms).max(0.0)),
        }
    }

    fn redraw(&mut self) {
        self.acquire();
        let start = Instant::now();
        let dt_ms = self.last_frame.map_or(0.0, |last| {
            start.duration_since(last).as_secs_f32() * 1000.0
        });
        self.last_frame = Some(start);
        let waits = self.waits(start);
        self.pump_audio();
        let Some(windows) = self.windows.as_mut() else {
            return;
        };
        let window = Arc::clone(&windows.main);
        let refresh_mhz = self.screen.refresh_mhz();
        self.frontend
            .frame(&mut windows.display, dt_ms, waits, |display| {
                platform_report(display, &window, refresh_mhz)
            });
        let start = Instant::now();
        windows
            .display
            .present_timed(|| milliseconds(start.elapsed()));
        self.last_work = Some(Instant::now());
    }

    fn snapshot_json(&self) -> String {
        let report = self.windows.as_ref().map_or_else(
            || PlatformReport::new(TARGET, CPU_SCOPE),
            |windows| {
                let refresh_mhz = self.screen.refresh_mhz();
                platform_report(&windows.display, &windows.main, refresh_mhz)
            },
        );
        self.frontend.session.snapshot(report).to_json()
    }

    fn resized(&mut self, screen: Screen, size: PhysicalSize<u32>) {
        if let Some(windows) = self.windows.as_mut() {
            windows.display.resize(screen, size.width, size.height);
        }
        self.geometry_changed(screen);
    }

    fn geometry_changed(&mut self, screen: Screen) {
        if let (Screen::Main, Some(windows)) = (screen, self.windows.as_ref()) {
            remember_geometry(&windows.main, &mut self.storage.preferences);
        }
    }

    fn screen_of(&self, id: WindowId) -> Option<Screen> {
        let windows = self.windows.as_ref()?;
        if windows.main.id() == id {
            Some(Screen::Main)
        } else if windows.secondary.as_ref().is_some_and(|w| w.id() == id) {
            Some(Screen::Secondary)
        } else {
            None
        }
    }
}

impl ApplicationHandler<AppEvent> for NativeApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.windows.is_some() {
            return;
        }
        if let Err(err) = self.open_main(event_loop) {
            self.failed = Some(err);
            event_loop.exit();
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::Rom(ticket, event) => self.receive_rom(ticket, event),
            AppEvent::Chosen(path) => self.receive_choice(path),
            AppEvent::Music(result) => self.frontend.session.finish_sequence(result),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(screen) = self.screen_of(id) else {
            return;
        };
        match event {
            WindowEvent::CloseRequested if screen == Screen::Main => event_loop.exit(),
            WindowEvent::CloseRequested => self
                .frontend
                .session
                .apply(SettingChange::Display(DisplayMode::Adaptive)),
            WindowEvent::Resized(size) => self.resized(screen, size),
            WindowEvent::Moved(_) => {
                self.screen.forget();
                self.geometry_changed(screen);
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if !is_synthetic || event.state == ElementState::Released => self.key(&event),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } if screen == Screen::Main => {
                self.frontend.dpi_scale = scale_factor as f32;
            }
            WindowEvent::DroppedFile(path) => self.open_rom(path),
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    self.frontend.focus_lost();
                }
            }
            WindowEvent::Occluded(occluded) if screen == Screen::Main => {
                self.pacer.set_occluded(occluded);
            }
            WindowEvent::RedrawRequested if screen == Screen::Main => {
                let unpaced = self.is_unpaced(event_loop);
                if self.pacer.redraw_signaled(Instant::now(), unpaced) {
                    self.draw_frame();
                }
            }
            event if screen == Screen::Main => {
                let event = pointer::point(&mut self.frontend, &event);
                self.act(event);
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.windows = None;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.sync_secondary(event_loop);
        self.storage.save_changes(&mut self.frontend.session);
        self.schedule_frame(event_loop);
        self.stop_without_picture(event_loop);
    }
}

fn open_secondary(windows: &mut Windows, event_loop: &ActiveEventLoop) -> Result<(), String> {
    let window = Arc::new(
        event_loop
            .create_window(secondary_attributes())
            .map_err(|err| format!("secondary window failed: {err}"))?,
    );
    let size = window.inner_size();
    let source = window_source(&window);
    windows
        .display
        .attach(Screen::Secondary, source, (size.width, size.height))
        .map_err(|err| err.to_string())?;
    windows.secondary = Some(window);
    Ok(())
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn window_source(window: &Arc<Window>) -> SurfaceSource {
    let window = Arc::clone(window);
    SurfaceSource::new(move |instance| {
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|err| err.to_string())?;
        Ok(Box::new(surface))
    })
}

fn surface_stats(window: &Window) -> SurfaceStats {
    let size = window.inner_size();
    SurfaceStats {
        width: size.width,
        height: size.height,
        dpi_scale: window.scale_factor() as f32,
    }
}

fn platform_report(display: &Display, window: &Window, refresh_mhz: Option<u32>) -> PlatformReport {
    PlatformReport {
        surface: Some(surface_stats(window)),
        refresh_mhz,
        ..PlatformReport::new(TARGET, CPU_SCOPE).with_display(display)
    }
}
