use playdqmj1_engine::diagnostics::DebugSnapshot;
use playdqmj1_engine::{
    Display, DisplayFrame, Key, PlatformReport, Session, SettingChange, Window,
};
use playdqmj1_gfx::{MaskImage, OverlayVertex, SurfaceError};

use crate::debug_f3::{DebugFlags, F3Chord, F3Shortcut};
use crate::f3_panel::{draw_frame_graph, draw_panel, snapshot_lines};
use crate::font::FontAtlas;
use crate::menu::EscMenu;
use crate::painter::Painter;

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
}

impl Frontend {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            flags: DebugFlags::default(),
            menu: EscMenu::default(),
            chord: F3Chord::default(),
            painter: Painter::new(FontAtlas::embedded()),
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
        let change = self.menu.handle(key, *self.session.settings())?;
        self.session.apply(change);
        Some(UiEvent::SettingChanged(change))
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
        self.painter.scale = (size.1 / UI_SCALE_ROWS).max(1) as f32;
        if let Some(snapshot) = snapshot.filter(|_| self.flags.visible) {
            let lines = snapshot_lines(snapshot);
            let bottom = draw_panel(&mut self.painter, &lines, &self.session.log);
            if self.flags.show_graphs {
                draw_frame_graph(&mut self.painter, &self.session.ring, bottom);
            }
        }
        if self.menu.open {
            self.menu.draw(
                &mut self.painter,
                *self.session.settings(),
                &self.session.costs,
                size,
            );
        }
    }

    pub fn overlay(&self) -> &[OverlayVertex] {
        self.painter.vertices()
    }

    pub fn frame(
        &mut self,
        display: &mut Display,
        timing: FrameTiming,
        platform: impl FnOnce(&Display) -> PlatformReport,
    ) -> Result<DisplayFrame, SurfaceError> {
        self.session.advance(timing.dt_ms, timing.cpu_ms);
        let size = display.size(Window::Main).unwrap_or((1, 1));
        let snapshot = self
            .flags
            .visible
            .then(|| self.session.snapshot(platform(display)));
        self.build_overlay(snapshot.as_ref(), size);
        let frame = display.render(&self.session, self.painter.vertices())?;
        self.session
            .record_frame(frame.stats, display.renderer.gpu_ms());
        Ok(frame)
    }
}
