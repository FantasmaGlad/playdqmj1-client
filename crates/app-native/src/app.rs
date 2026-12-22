mod files;
mod storage;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use playdqmj1_engine::diagnostics::SurfaceStats;
use playdqmj1_engine::{
    Display, DisplayMode, KeyPress, PlatformReport, Session, SettingChange, VsyncMode,
    Window as Screen,
};
use playdqmj1_gfx::{GpuContext, wgpu};
use playdqmj1_ui::{FrameTiming, Frontend, UiEvent};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

use crate::audio_out::AudioOutput;
use crate::clipboard::Clipboard;
use crate::keys::map_key;
use crate::rom_file::{RomEvent, RomReader, Ticket};
use crate::window::{main_attributes, remember_geometry};
use storage::Storage;

const SECONDARY_TITLE: &str = "PlayDQMJ1 bottom screen";
const SECONDARY_SIZE: LogicalSize<u32> = LogicalSize::new(512, 384);
const TARGET: &str = "native";
const CPU_SCOPE: &str = "frame_with_present_wait";

#[derive(Debug)]
pub enum AppEvent {
    Rom(Ticket, RomEvent),
    Chosen(Option<PathBuf>),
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
    pending_rom: Option<PathBuf>,
    fullscreen: bool,
    storage: Storage,
    clipboard: Clipboard,
    events: EventLoopProxy<AppEvent>,
    reader: RomReader,
    choosing: bool,
    modifiers: ModifiersState,
    last_frame: Option<Instant>,
    cpu_ms: f32,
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
        Self {
            frontend,
            audio,
            windows: None,
            pending_rom: rom.or(last_rom),
            fullscreen: fullscreen || storage.preferences.fullscreen,
            storage,
            clipboard: Clipboard::default(),
            events,
            reader: RomReader::default(),
            choosing: false,
            modifiers: ModifiersState::empty(),
            last_frame: None,
            cpu_ms: 0.0,
            failed: None,
        }
    }

    pub fn into_failure(self) -> Option<String> {
        self.failed
    }

    fn open_main(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let attributes = main_attributes(event_loop, &self.storage.preferences, self.fullscreen);
        let main = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|err| format!("window creation failed: {err}"))?,
        );
        let instance = GpuContext::new_instance();
        let surface = instance
            .create_surface(Arc::clone(&main))
            .map_err(|err| format!("surface creation failed: {err}"))?;
        let size = main.inner_size();
        let unlocked = self.frontend.session.settings().vsync == VsyncMode::Unlocked;
        let display = pollster::block_on(Display::create(
            instance,
            surface,
            (size.width, size.height),
            unlocked,
            self.frontend.atlas(),
        ))
        .map_err(|err| err.to_string())?;
        self.windows = Some(Windows {
            main,
            secondary: None,
            display,
        });
        Ok(())
    }

    fn pump_audio(&mut self) {
        let commands = self.frontend.session.drain_audio_commands();
        let Some(audio) = self.audio.as_ref() else {
            return;
        };
        for command in commands {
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
            windows.secondary = None;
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

    fn redraw(&mut self) {
        let start = Instant::now();
        let dt_ms = self.last_frame.map_or(0.0, |last| {
            start.duration_since(last).as_secs_f32() * 1000.0
        });
        self.last_frame = Some(start);
        self.pump_audio();
        let Some(windows) = self.windows.as_mut() else {
            return;
        };
        let surface = Some(surface_stats(&windows.main));
        let timing = FrameTiming {
            dt_ms,
            cpu_ms: self.cpu_ms,
        };
        let result = self.frontend.frame(&mut windows.display, timing, |d| {
            platform_report(d, surface)
        });
        match result {
            Ok(frame) if frame.lost == Some(Screen::Main) => {
                if let Err(err) = reattach_main(windows) {
                    self.frontend.session.log.push(err);
                }
            }
            Ok(_) => {}
            Err(err) => self.frontend.session.log.push(err.to_string()),
        }
        self.cpu_ms = start.elapsed().as_secs_f32() * 1000.0;
    }

    fn key(&mut self, event: &KeyEvent) {
        let Some(key) = map_key(event.physical_key) else {
            return;
        };
        if event.state == ElementState::Released {
            self.frontend.key_up(key);
            return;
        }
        if self.modifiers.alt_key() {
            return;
        }
        let event = self.frontend.key_down(KeyPress {
            key,
            repeat: event.repeat,
            command: self.modifiers.control_key() || self.modifiers.super_key(),
        });
        self.act(event);
    }

    fn act(&mut self, event: Option<UiEvent>) {
        match event {
            Some(UiEvent::OpenRom) => self.choose_rom(),
            Some(UiEvent::CopySnapshot) => {
                let snapshot = self.snapshot_json();
                let dir = self.storage.dir.as_ref();
                let line = self.clipboard.deliver(&snapshot, dir);
                self.frontend.session.log.push(line);
            }
            Some(UiEvent::SettingChanged(_)) | None => {}
        }
    }

    fn snapshot_json(&self) -> String {
        let report = self.windows.as_ref().map_or_else(
            || platform_report_without_display(None),
            |w| platform_report(&w.display, Some(surface_stats(&w.main))),
        );
        self.frontend.session.snapshot(report).to_json()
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
            return;
        }
        if let Some(path) = self.pending_rom.take() {
            self.open_rom(path);
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::Rom(ticket, event) => self.receive_rom(ticket, event),
            AppEvent::Chosen(path) => self.receive_choice(path),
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
            WindowEvent::Resized(size) => {
                if let Some(windows) = self.windows.as_mut() {
                    windows.display.resize(screen, size.width, size.height);
                }
                self.geometry_changed(screen);
            }
            WindowEvent::Moved(_) => self.geometry_changed(screen),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } if !is_synthetic || event.state == ElementState::Released => self.key(&event),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if screen == Screen::Main => self.act(self.frontend.pointer_down()),
            WindowEvent::DroppedFile(path) => self.open_rom(path),
            WindowEvent::RedrawRequested if screen == Screen::Main => self.redraw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.sync_secondary(event_loop);
        self.save_changes();
        if let Some(windows) = self.windows.as_ref() {
            windows.main.request_redraw();
        }
    }
}

fn open_secondary(windows: &mut Windows, event_loop: &ActiveEventLoop) -> Result<(), String> {
    let attributes = Window::default_attributes()
        .with_title(SECONDARY_TITLE)
        .with_inner_size(SECONDARY_SIZE);
    let window = Arc::new(
        event_loop
            .create_window(attributes)
            .map_err(|err| format!("secondary window failed: {err}"))?,
    );
    let surface = create_surface(&windows.display, &window)?;
    let size = window.inner_size();
    windows
        .display
        .attach(Screen::Secondary, surface, (size.width, size.height))
        .map_err(|err| err.to_string())?;
    windows.secondary = Some(window);
    Ok(())
}

fn reattach_main(windows: &mut Windows) -> Result<(), String> {
    let surface = create_surface(&windows.display, &windows.main)?;
    let size = windows.main.inner_size();
    windows
        .display
        .attach(Screen::Main, surface, (size.width, size.height))
        .map_err(|err| err.to_string())
}

fn create_surface(
    display: &Display,
    window: &Arc<Window>,
) -> Result<wgpu::Surface<'static>, String> {
    display
        .renderer
        .ctx
        .instance
        .create_surface(Arc::clone(window))
        .map_err(|err| format!("surface creation failed: {err}"))
}

fn surface_stats(window: &Window) -> SurfaceStats {
    let size = window.inner_size();
    SurfaceStats {
        width: size.width,
        height: size.height,
        dpi_scale: window.scale_factor() as f32,
    }
}

fn platform_report(display: &Display, surface: Option<SurfaceStats>) -> PlatformReport {
    PlatformReport {
        gpu: Some(display.report()),
        ..platform_report_without_display(surface)
    }
}

const fn platform_report_without_display(surface: Option<SurfaceStats>) -> PlatformReport {
    PlatformReport {
        target: TARGET,
        cpu_scope: CPU_SCOPE,
        gpu: None,
        surface,
        memory_bytes: None,
    }
}
