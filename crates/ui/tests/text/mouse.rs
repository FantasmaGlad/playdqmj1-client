use playdqmj1_engine::diagnostics::{Costs, FramePeriods};
use playdqmj1_engine::{Key, PlatformReport, ResolutionReport, Session, Settings};
use playdqmj1_ui::painter::pixels;
use playdqmj1_ui::{FrameTiming, Frontend, MenuLayout, MenuTarget, MenuView, UiEvent, Zone};

use crate::reader::runs;

pub const WINDOW: (u32, u32) = (1_280, 720);
pub const SMALLEST: (u32, u32) = (320, 240);
pub const ROWS: usize = 10;

pub fn view<'a>(
    settings: Settings,
    resolution: &'a ResolutionReport,
    (costs, periods): &'a (Costs, FramePeriods),
) -> MenuView<'a> {
    MenuView {
        settings,
        costs,
        periods,
        resolution,
        rate: Ok(60.0),
        picture: None,
        unlocked_gap: None,
        rom: None,
        model: None,
        music: None,
    }
}

pub struct Mouse {
    pub ui: Frontend,
    pub size: (u32, u32),
}

impl Mouse {
    pub fn new(size: (u32, u32)) -> Self {
        let mut ui = Frontend::new(Session::new(0));
        ui.key_down(Key::Escape);
        let mut mouse = Self { ui, size };
        mouse.draw();
        mouse
    }

    pub fn draw(&mut self) {
        let timing = FrameTiming {
            dt_ms: 20.0,
            cpu_ms: 1.0,
            acquire_ms: None,
        };
        let report = || PlatformReport {
            unlocked_mode: Ok("mailbox"),
            ..PlatformReport::new("native", "tick_frame")
        };
        self.ui.begin_frame(timing, self.size, report);
    }

    pub fn zones(&self) -> Vec<Zone> {
        let measures = (Costs::default(), FramePeriods::default());
        let session = &self.ui.session;
        let view = view(*session.settings(), &session.resolution, &measures);
        self.ui
            .menu
            .zones(view, &MenuLayout::for_surface(self.size))
    }

    pub fn click(&mut self, wanted: MenuTarget) -> Option<UiEvent> {
        let mut zones = self.zones().into_iter();
        let zone = zones.find(|(target, _)| *target == wanted);
        let (_, zone) = zone.unwrap_or_else(|| unreachable!("{wanted:?} is not shown"));
        let corners = [
            (zone.x, zone.y),
            (zone.x + zone.width - 1, zone.y + zone.height - 1),
        ];
        let settings = *self.ui.session.settings();
        for corner in corners {
            self.ui.pointer_moved(Some(corner));
            self.draw();
            assert_eq!(*self.ui.session.settings(), settings);
        }
        let event = self.ui.pointer_down();
        self.draw();
        event
    }

    pub fn select(&mut self, index: usize) {
        for _ in 0..ROWS {
            let rows = self
                .zones()
                .into_iter()
                .filter_map(|(target, _)| match target {
                    MenuTarget::Row(row) => Some(row),
                    _ => None,
                });
            let last = rows.clone().max().unwrap_or(0);
            if rows.into_iter().any(|row| row == index) {
                assert_eq!(self.click(MenuTarget::Row(index)), None);
                assert_eq!(self.ui.menu.index(), index);
                return;
            }
            let down = index > last;
            assert_eq!(self.click(MenuTarget::Scroll { down }), None);
        }
        unreachable!("row {index} is never reached");
    }

    pub fn aimed(&self) -> Option<MenuTarget> {
        let pointer = self.ui.menu.pointer?;
        let mut zones = self.zones().into_iter();
        zones.find_map(|(target, zone)| zone.contains(pointer).then_some(target))
    }

    pub fn click_text(&mut self, wanted: &str) -> Option<UiEvent> {
        let runs = runs(self.ui.overlay());
        let found = runs
            .iter()
            .find_map(|run| Some((run, run.text.find(wanted)?)));
        let (run, column) = found.unwrap_or_else(|| unreachable!("{wanted} is not written"));
        let advance = (run.right - run.x) / pixels(run.text.len());
        let half = pixels(column * 2 + wanted.len()) * advance / 2;
        let middle = (run.x + half, run.y + 4);
        self.ui.pointer_moved(Some(middle));
        let event = self.ui.pointer_down();
        self.draw();
        event
    }
}
