use playdqmj1_engine::diagnostics::{CostConditions, DebugSnapshot, FrameCost, Reading};
use playdqmj1_engine::{
    Display, DisplayFrame, FrameStats, Key, PlatformReport, Session, SettingChange, Window,
};
use playdqmj1_gfx::overlay::OverlayQuad;
use playdqmj1_gfx::{MaskImage, SurfaceError};

use crate::debug_f3::{DebugFlags, F3Chord, F3Shortcut};
use crate::f3_panel::{draw_frame_graph, draw_panel, snapshot_lines};
use crate::font::FontAtlas;
use crate::menu::{EscMenu, MenuAction, MenuView};
use crate::menu_layout::MenuLayout;
use crate::painter::{Painter, pixels};

const UI_SCALE_ROWS: u32 = 540;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiEvent {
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
    painter: Painter,
    menu_layout: Option<((u32, u32), MenuLayout)>,
}

impl Frontend {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            flags: DebugFlags::default(),
            menu: EscMenu::default(),
            chord: F3Chord::default(),
            painter: Painter::new(FontAtlas::embedded()),
            menu_layout: None,
        }
    }

    pub const fn atlas(&self) -> &MaskImage {
        self.painter.atlas().image()
    }

    pub fn key_down(&mut self, key: Key) -> Option<UiEvent> {
        if key == Key::F3 {
            self.chord.press();
            return None;
        }
        if let Some(shortcut) = self.chord.combine(key) {
            return self.shortcut(shortcut);
        }
        if key == Key::Escape {
            self.menu.open = !self.menu.open;
            return None;
        }
        if !self.menu.open {
            return None;
        }
        match self.menu.handle(key, *self.session.settings())? {
            MenuAction::Setting(change) => {
                self.session.apply(change);
                Some(UiEvent::SettingChanged(change))
            }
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
        }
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

    pub fn build_overlay(&mut self, snapshot: Option<&DebugSnapshot>, size: (u32, u32)) {
        self.painter.clear();
        self.painter.scale = pixels(size.1 / UI_SCALE_ROWS).max(1);
        if let Some(snapshot) = snapshot.filter(|_| self.flags.visible) {
            let lines = snapshot_lines(snapshot);
            let bottom = draw_panel(&mut self.painter, &lines, &self.session.log);
            if self.flags.show_graphs {
                draw_frame_graph(&mut self.painter, &self.session.history, bottom);
            }
        }
        if self.menu.open {
            let layout = self.menu_layout(size);
            let session = &self.session;
            let view = MenuView {
                settings: *session.settings(),
                costs: &session.costs,
                model: session.model_summary().map(|m| m.label.as_str()),
                music: session
                    .sequence_index()
                    .and_then(|i| session.sequences().get(i))
                    .map(|(_, name)| name.as_str()),
            };
            self.menu.draw(&mut self.painter, view, &layout);
        }
    }

    fn menu_layout(&mut self, size: (u32, u32)) -> MenuLayout {
        match self.menu_layout {
            Some((laid_out, layout)) if laid_out == size => layout,
            _ => {
                let layout = MenuLayout::for_surface(size);
                self.menu_layout = Some((size, layout));
                layout
            }
        }
    }

    pub fn overlay(&self) -> &[OverlayQuad] {
        self.painter.quads()
    }

    pub fn frame(
        &mut self,
        display: &mut Display,
        timing: FrameTiming,
        platform: impl FnOnce(&Display) -> PlatformReport,
    ) -> Result<DisplayFrame, SurfaceError> {
        let size = display.size(Window::Main).unwrap_or((1, 1));
        self.begin_frame(timing, size, || platform(display));
        let frame = display.render(&self.session, self.painter.quads())?;
        let renderer = &display.renderer;
        let gpu_ms = renderer.gpu_ms().ok_or(renderer.timing_state().id());
        self.end_frame(timing, size, frame.stats, gpu_ms);
        Ok(frame)
    }

    pub fn begin_frame(
        &mut self,
        timing: FrameTiming,
        size: (u32, u32),
        platform: impl FnOnce() -> PlatformReport,
    ) {
        self.session.advance(timing.dt_ms, timing.cpu_ms);
        let snapshot = self
            .flags
            .visible
            .then(|| self.session.snapshot(platform()));
        self.build_overlay(snapshot.as_ref(), size);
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
