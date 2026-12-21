use playdqmj1_engine::diagnostics::{
    CostConditions, DebugSnapshot, FrameCost, MEMORY_NOT_SAMPLED, ONE_PERCENT_SAMPLES, Reading,
    cause,
};
use playdqmj1_engine::{
    Display, DisplayFrame, FrameStats, Key, PlatformReport, Session, SettingChange, VsyncMode,
    Window,
};
use playdqmj1_gfx::overlay::OverlayQuad;
use playdqmj1_gfx::{MaskImage, SurfaceError};

use crate::chart::Charts;
use crate::chart::layout::ChartsLayout;
use crate::debug_f3::{DebugFlags, F3Chord, F3Shortcut};
use crate::f3_panel::draw_panel;
use crate::font::FontAtlas;
use crate::menu::{EscMenu, MenuAction, MenuView};
use crate::menu_layout::MenuLayout;
use crate::painter::{Painter, pixels};

const UI_SCALE_ROWS: u32 = 540;
const UI_SCALE_WIDTH: u32 = 500;
const MIB: f32 = 1_048_576.0;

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
    charts: Charts,
    painter: Painter,
    scratch: String,
    menu_layout: Option<((u32, u32), MenuLayout)>,
}

impl Frontend {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            flags: DebugFlags::default(),
            menu: EscMenu::default(),
            chord: F3Chord::default(),
            charts: Charts::default(),
            painter: Painter::new(FontAtlas::embedded()),
            scratch: String::new(),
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
        self.painter.scale = pixels((size.1 / UI_SCALE_ROWS).min(size.0 / UI_SCALE_WIDTH)).max(1);
        if let Some(snapshot) = snapshot.filter(|_| self.flags.visible) {
            let layout = ChartsLayout::for_surface(size, self.painter.scale);
            let height = if self.flags.show_graphs {
                layout.top
            } else {
                pixels(size.1)
            };
            draw_panel(
                &mut self.painter,
                &mut self.scratch,
                snapshot,
                &self.session.log,
                (layout.width, height),
            );
            if self.flags.show_graphs {
                let period = display_period(snapshot);
                self.charts
                    .draw(&mut self.painter, &self.session.history, period, &layout);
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
        let report = self.flags.visible.then(platform);
        self.sample_memory(report.as_ref());
        let snapshot = report.map(|report| self.session.snapshot(report));
        self.build_overlay(snapshot.as_ref(), size);
    }

    fn sample_memory(&mut self, report: Option<&PlatformReport>) {
        let readings = &mut self.session.readings;
        let Some(report) = report else {
            readings.module_memory_mib = MEMORY_NOT_SAMPLED;
            readings.gpu_memory_mib = MEMORY_NOT_SAMPLED;
            return;
        };
        let mebibytes = |bytes: u64| bytes as f32 / MIB;
        let gpu = report.gpu.as_ref().map(|gpu| gpu.memory.allocated_bytes);
        readings.module_memory_mib = report.module_memory().map(mebibytes);
        readings.gpu_memory_mib = gpu.map(mebibytes).ok_or(cause::NO_SURFACE);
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

fn display_period(snapshot: &DebugSnapshot) -> Option<f32> {
    let stats = snapshot.fps.ok()?;
    let locked = snapshot.vsync_mode == VsyncMode::Auto.id();
    (locked && stats.samples >= ONE_PERCENT_SAMPLES).then_some(stats.median_ms)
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
