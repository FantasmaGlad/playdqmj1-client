use playdqmj1_engine::diagnostics::{PeriodConditions, cause, measured_ms};
use playdqmj1_engine::session::PAUSE_MS;
use playdqmj1_engine::{
    Display, FrameStats, Key, KeyPress, Overlays, Pace, PlatformReport, RenderedFrame, Resolution,
    ResolutionReport, Session, SettingChange, SettingKind, ToolScene, Window,
};
use playdqmj1_gfx::MaskImage;
use playdqmj1_gfx::overlay::OverlayQuad;

use crate::debug_f3::{DebugFlags, F3Chord, F3Shortcut};
use crate::home::{HomeHost, HomeView};
use crate::menu::{EscMenu, MenuAction, resolution_gap};
use crate::menu_layout::LEAST_TARGET;
use crate::menu_pointer::MenuTarget;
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
    pub acquire_ms: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FrameWaits {
    pub acquire_ms: Option<f32>,
    pub idle_ms: Option<f32>,
}

impl FrameWaits {
    fn blocked_ms(self, display: &Display) -> f32 {
        let waits = [self.acquire_ms, display.present_wait_ms()];
        waits.into_iter().flatten().sum()
    }
}

#[derive(Debug)]
pub struct Frontend {
    pub session: Session,
    pub flags: DebugFlags,
    pub menu: EscMenu,
    pub takes_drops: bool,
    pub dpi_scale: f32,
    host: HomeHost,
    chord: F3Chord,
    overlay: Overlay,
    tool: ToolScene,
    cpu_ms: f32,
    closed_at: Option<(i32, i32)>,
}

impl Frontend {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            flags: DebugFlags::default(),
            menu: EscMenu::default(),
            takes_drops: true,
            dpi_scale: 1.0,
            host: HomeHost::Client,
            chord: F3Chord::default(),
            overlay: Overlay::new(),
            tool: ToolScene::default(),
            cpu_ms: f32::NAN,
            closed_at: None,
        }
    }

    pub fn in_page(session: Session) -> Self {
        Self {
            host: HomeHost::Page,
            ..Self::new(session)
        }
    }

    pub const fn atlas(&self) -> &MaskImage {
        self.overlay.atlas()
    }

    pub fn key_down(&mut self, press: impl Into<KeyPress>) -> Option<UiEvent> {
        let press = press.into();
        let KeyPress {
            key,
            repeat,
            command,
            ..
        } = press;
        if repeat && !key.repeats() {
            return None;
        }
        self.overlay.invalidate();
        if command {
            return (key == Key::Letter(b'O')).then_some(UiEvent::OpenRom);
        }
        self.closed_at = None;
        let event = self.route(press);
        if let Some(layout) = self.overlay.menu_layout() {
            self.menu.hold(*self.session.settings(), layout);
        }
        let event = event?;
        (event != UiEvent::OpenRom || !repeat).then_some(event)
    }

    fn route(&mut self, press: KeyPress) -> Option<UiEvent> {
        let key = press.key;
        if key == Key::F3 {
            self.chord.press();
            return None;
        }
        if let Some(shortcut) = self.chord.combine(key) {
            return self.shortcut(shortcut);
        }
        if key == Key::Escape {
            if self.menu.open || !self.dismiss_refusal() {
                self.menu.open = !self.menu.open;
            }
            return None;
        }
        if !self.menu.open {
            return (key == Key::Enter).then(|| self.ask_rom()).flatten();
        }
        self.choose(press)
    }

    fn choose(&mut self, press: KeyPress) -> Option<UiEvent> {
        match self.accepted(press)? {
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

    fn accepted(&mut self, press: KeyPress) -> Option<MenuAction> {
        let settings = *self.session.settings();
        let mut action = self.menu.handle(press, settings)?;
        for _ in Resolution::LISTED {
            let MenuAction::Setting(change @ SettingChange::Resolution(resolution)) = action else {
                return Some(action);
            };
            if resolution_gap(settings, &self.session.resolution, resolution).is_none() {
                return Some(action);
            }
            action = self.menu.handle(press, settings.with(change))?;
        }
        None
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

    pub fn pointer_moved(&mut self, at: Option<(i32, i32)>) {
        let before = self.menu_target();
        self.menu.pointer = at;
        let is_far = |(x, y): (i32, i32), (closed_x, closed_y): (i32, i32)| {
            x.abs_diff(closed_x).max(y.abs_diff(closed_y)) >= LEAST_TARGET.unsigned_abs()
        };
        self.closed_at
            .take_if(|closed| at.is_some_and(|at| is_far(at, *closed)));
        if self.menu_target() != before {
            self.overlay.invalidate();
        }
    }

    pub fn pointer_down(&mut self) -> Option<UiEvent> {
        if !self.menu.open {
            return self.ask_rom().filter(|_| self.closed_at.is_none());
        }
        let target = self.menu_target()?;
        let layout = *self.overlay.menu_layout()?;
        self.overlay.invalidate();
        self.menu.hold(*self.session.settings(), &layout);
        match target {
            MenuTarget::Close => {
                self.menu.open = false;
                self.closed_at = self.menu.pointer;
            }
            MenuTarget::Scroll { down } => self.menu.scroll(down, &layout),
            MenuTarget::Row(index) => self.menu.select(index),
            MenuTarget::Press(index, key) => {
                self.menu.select(index);
                return self.choose(KeyPress::from(key));
            }
            MenuTarget::Step(key) => {
                return self.choose(KeyPress {
                    shift: true,
                    ..KeyPress::from(key)
                });
            }
            MenuTarget::Choice(change) => {
                let settings = *self.session.settings();
                self.session.apply(change);
                let is_new = *self.session.settings() != settings;
                return is_new.then_some(UiEvent::SettingChanged(change));
            }
        }
        None
    }

    fn menu_target(&self) -> Option<MenuTarget> {
        self.overlay.menu_target(&self.session, &self.menu)
    }

    fn ask_rom(&self) -> Option<UiEvent> {
        HomeView::is_shown(&self.session, &self.menu, self.host).then_some(UiEvent::OpenRom)
    }

    fn dismiss_refusal(&mut self) -> bool {
        self.host == HomeHost::Client && self.session.dismiss_refusal()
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
        dt_ms: f32,
        waits: FrameWaits,
        platform: impl FnOnce(&Display) -> PlatformReport,
    ) -> FrameStats {
        let start = display.now_ms();
        let timing = FrameTiming {
            dt_ms,
            cpu_ms: self.cpu_ms,
            acquire_ms: waits.acquire_ms,
        };
        let presented = display.present_wait_ms().ok_or(cause::NO_FRAME);
        self.session.present_wait_ms = presented.and_then(measured_ms);
        let size = display.size(Window::Main).unwrap_or_default();
        self.begin_frame(timing, size, || platform(display));
        display.measure_gpu(self.flags.visible || self.menu.open);
        display.pace(Pace {
            period_ms: self.session.elapsed_ms(),
            cpu_ms: self.session.cpu_ms,
            idle_ms: waits.idle_ms.unwrap_or_default(),
            blocked_ms: waits.blocked_ms(display),
        });
        let loading = self.session.is_loading();
        display.compare(self.menu.selected_setting().filter(|_| !loading));
        let overlays = Overlays {
            main: self.overlay.quads(),
            secondary: &[],
        };
        let stats = self.tool.render(display, &self.session, overlays);
        if self.session.costs != *display.costs() {
            self.session.costs = *display.costs();
            self.overlay.invalidate();
        }
        self.follow_resolution(display.resolution(), display.take_reverted());
        for event in display.take_events() {
            self.session.log.push(event);
        }
        let frame = RenderedFrame {
            stats,
            gpu_ms: display.gpu_ms(),
            acquire_ms: timing.acquire_ms.ok_or(cause::NOT_REPORTED),
        };
        self.end_frame(size, frame);
        let elapsed = display.now_ms().zip(start);
        self.cpu_ms = elapsed.map_or(f32::NAN, |(end, start)| (end - start) as f32);
        stats
    }

    pub fn follow_resolution(&mut self, report: ResolutionReport, reverted: Option<Resolution>) {
        self.session.resolution = report;
        if let Some(previous) = reverted {
            self.session.apply(SettingChange::Resolution(previous));
            self.overlay.invalidate();
        }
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
            host: self.host,
            takes_drops: self.takes_drops,
            size,
            dpi_scale: self.dpi_scale,
            elapsed_ms: self.session.elapsed_ms(),
        };
        self.overlay.prepare(&mut self.session, state, platform);
    }

    pub fn end_frame(&mut self, size: (u32, u32), frame: RenderedFrame) {
        let session = &mut self.session;
        session.record_frame(frame);
        let is_shown = self.menu.selected_setting() == Some(SettingKind::Vsync);
        if !is_shown || session.is_loading() {
            return;
        }
        let settings = *session.settings();
        let conditions = PeriodConditions {
            rom: session.rom_generation(),
            model: session.model_index(),
            surface: size,
            display: settings.display,
            format: settings.format,
            quality: settings.quality,
            resolution: settings.resolution,
            limit: settings.limit,
            debug_text: self.flags.visible,
            debug_graphs: self.flags.show_graphs,
        };
        let period_ms = match session.elapsed_ms() {
            ms if ms >= PAUSE_MS => Err(cause::AFTER_PAUSE),
            ms => measured_ms(ms),
        };
        session
            .periods
            .record(settings, conditions, session.frame_index, period_ms);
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
