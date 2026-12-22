use playdqmj1_engine::diagnostics::{CostConditions, FrameCost, Reading};
use playdqmj1_engine::{
    Display, DisplayFrame, FrameStats, Key, KeyPress, PlatformReport, Session, SettingChange,
    Window,
};
use playdqmj1_gfx::overlay::OverlayQuad;
use playdqmj1_gfx::{MaskImage, SurfaceError};

use crate::debug_f3::{DebugFlags, F3Chord, F3Shortcut};
use crate::home::HomeView;
use crate::menu::{EscMenu, MenuAction};
use crate::overlay::{Overlay, OverlayState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiEvent {
    OpenRom,
    CopySnapshot,
    SettingChanged(SettingChange),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTiming {
    pub dt_ms: f32,
    pub cpu_ms: f32,
}

#[derive(Debug)]
pub struct Frontend {
    pub session: Session,
    pub flags: DebugFlags,
    pub menu: EscMenu,
    chord: F3Chord,
    overlay: Overlay,
}

impl Frontend {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            flags: DebugFlags::default(),
            menu: EscMenu::default(),
            chord: F3Chord::default(),
            overlay: Overlay::new(),
        }
    }

    pub const fn atlas(&self) -> &MaskImage {
        self.overlay.atlas()
    }

    pub fn key_down(&mut self, press: impl Into<KeyPress>) -> Option<UiEvent> {
        let KeyPress {
            key,
            repeat,
            command,
        } = press.into();
        if repeat && !key.repeats() {
            return None;
        }
        self.overlay.invalidate();
        if command {
            return (key == Key::Letter(b'O')).then_some(UiEvent::OpenRom);
        }
        let event = self.route(key)?;
        (event != UiEvent::OpenRom || !repeat).then_some(event)
    }

    fn route(&mut self, key: Key) -> Option<UiEvent> {
        if key == Key::F3 {
            self.chord.press();
            return None;
        }
        if let Some(shortcut) = self.chord.combine(key) {
            return self.shortcut(shortcut);
        }
        if key == Key::Escape {
            if self.menu.open || !self.session.dismiss_refusal() {
                self.menu.open = !self.menu.open;
            }
            return None;
        }
        if !self.menu.open {
            return (key == Key::Enter).then(|| self.pointer_down()).flatten();
        }
        match self.menu.handle(key, *self.session.settings())? {
            MenuAction::Setting(change) => {
                self.session.apply(change);
                Some(UiEvent::SettingChanged(change))
            }
            MenuAction::OpenRom => Some(UiEvent::OpenRom),
            MenuAction::Model { forward } => {
                let count = self.session.models().len();
                let next = step(self.session.model_index(), count, forward)?;
                if let Err(err) = self.session.select_model(next) {
                    self.session.log.push(err.to_string());
                }
                None
            }
            MenuAction::Music { forward } => {
                let count = self.session.sequences().len();
                let next = step(self.session.sequence_index(), count, forward)?;
                self.session.select_sequence(next);
                None
            }
        }
    }

    pub fn key_up(&mut self, key: Key) {
        if key == Key::F3 && self.chord.release() {
            self.flags.visible = !self.flags.visible;
            self.overlay.invalidate();
        }
    }

    pub fn focus_lost(&mut self) {
        self.chord = F3Chord::default();
    }

    pub fn rom_reading(&mut self, done: u64, total: u64) {
        self.menu.open &= done > 0;
        self.session.rom_reading(done, total);
    }

    pub fn refuse_rom(&mut self, reason: impl Into<String>) {
        self.menu.open = false;
        self.session.refuse_rom(reason);
    }

    pub fn pointer_down(&self) -> Option<UiEvent> {
        HomeView::is_shown(&self.session, &self.menu).then_some(UiEvent::OpenRom)
    }

    fn shortcut(&mut self, shortcut: F3Shortcut) -> Option<UiEvent> {
        match shortcut {
            F3Shortcut::ToggleGraphs => {
                self.flags.show_graphs = !self.flags.show_graphs;
                None
            }
            F3Shortcut::CopySnapshotJson => Some(UiEvent::CopySnapshot),
            F3Shortcut::ClearLog => {
                self.session.log.clear();
                None
            }
        }
    }

    pub fn overlay(&self) -> &[OverlayQuad] {
        self.overlay.quads()
    }

    pub fn frame(
        &mut self,
        display: &mut Display,
        timing: FrameTiming,
        platform: impl FnOnce(&Display) -> PlatformReport,
    ) -> Result<DisplayFrame, SurfaceError> {
        let size = display.size(Window::Main).unwrap_or((1, 1));
        self.begin_frame(timing, size, || platform(display));
        let result = display.render(&self.session, self.overlay.quads());
        let stats = result.as_ref().map_or_default(|frame| frame.stats);
        let renderer = &display.renderer;
        let gpu_ms = renderer.gpu_ms().ok_or(renderer.timing_state().id());
        self.end_frame(timing, size, stats, gpu_ms);
        result
    }

    pub fn begin_frame(
        &mut self,
        timing: FrameTiming,
        size: (u32, u32),
        platform: impl FnOnce() -> PlatformReport,
    ) {
        self.session.advance(timing.dt_ms, timing.cpu_ms);
        let state = OverlayState {
            flags: self.flags,
            menu: &self.menu,
            size,
            elapsed_ms: timing.dt_ms,
        };
        self.overlay.prepare(&mut self.session, state, platform);
    }

    pub fn end_frame(
        &mut self,
        timing: FrameTiming,
        size: (u32, u32),
        stats: FrameStats,
        gpu_ms: Reading,
    ) {
        let session = &mut self.session;
        session.record_frame(stats, gpu_ms);
        if !self.menu.open || session.is_loading() {
            return;
        }
        let conditions = CostConditions {
            rom: session.rom_generation(),
            model: session.model_index(),
            surface: size,
            debug_text: self.flags.visible,
            debug_graphs: self.flags.show_graphs,
        };
        let settings = *session.settings();
        session.costs.record(
            settings,
            conditions,
            FrameCost {
                frame_index: session.frame_index,
                dt_ms: timing.dt_ms,
                cpu_ms: timing.cpu_ms,
                gpu_ms: gpu_ms.ok(),
            },
        );
    }
}

const fn step(current: Option<usize>, count: usize, forward: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match (current, forward) {
        (None, _) => 0,
        (Some(i), true) => (i + 1) % count,
        (Some(i), false) => (i + count - 1) % count,
    })
}
