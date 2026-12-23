use playdqmj1_engine::diagnostics::{Costs, FramePeriods, Reading, Words, cause};
use playdqmj1_engine::{
    DrawnPicture, FrameLimit, Key, KeyPress, QualityPreset, Resolution, ResolutionReport,
    SettingChange, SettingKind, Settings, VsyncMode, effective_quality,
};

use crate::menu_layout::{MIN_COLUMNS, MenuLayout, ROW_COUNT, SETTINGS_LINE, TITLE, TITLE_LINE};
use crate::menu_page::Page;
use crate::menu_pointer::steps;
use crate::menu_values::{adjust, reshape};
use crate::painter::{Painter, Rgba};
use crate::palette::{HOVER, MUTED, TEXT};

const PANEL: Rgba = [0x08, 0x10, 0x20, 0xE0];
const SELECT_HINT: &str = "Up/Down row  Left/Right value";
const ROM_HINT: &str = "Up/Down row  Enter open a ROM";
const CLOSE_HINT: &str = "Esc close  Ctrl+O open a ROM";
const _: () = assert!(SELECT_HINT.len() <= MIN_COLUMNS);
const _: () = assert!(ROM_HINT.len() <= MIN_COLUMNS);
const _: () = assert!(CLOSE_HINT.len() <= MIN_COLUMNS);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRow {
    Setting(SettingKind),
    Rom,
    Model,
    Music,
}

pub const ROWS: [MenuRow; ROW_COUNT] = [
    MenuRow::Setting(SettingKind::Display),
    MenuRow::Setting(SettingKind::Format),
    MenuRow::Setting(SettingKind::Quality),
    MenuRow::Setting(SettingKind::Resolution),
    MenuRow::Setting(SettingKind::Vsync),
    MenuRow::Setting(SettingKind::Limit),
    MenuRow::Setting(SettingKind::Volume),
    MenuRow::Rom,
    MenuRow::Model,
    MenuRow::Music,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Setting(SettingChange),
    OpenRom,
    Model { forward: bool },
    Music { forward: bool },
}

pub(crate) const fn keeps_console_size(settings: Settings) -> bool {
    matches!(effective_quality(settings), QualityPreset::Classic)
}

pub(crate) const fn resolution_gap(
    settings: Settings,
    report: &ResolutionReport,
    resolution: Resolution,
) -> Option<&'static str> {
    if keeps_console_size(settings) {
        return Some(cause::CONSOLE_PICTURE);
    }
    report.gap(resolution)
}

#[derive(Debug, Clone, Copy)]
pub struct MenuView<'a> {
    pub settings: Settings,
    pub costs: &'a Costs,
    pub periods: &'a FramePeriods,
    pub resolution: &'a ResolutionReport,
    pub rate: Reading,
    pub picture: Option<DrawnPicture>,
    pub unlocked_gap: Option<&'static str>,
    pub rom: Option<&'a str>,
    pub model: Option<&'a str>,
    pub music: Option<&'a str>,
}

impl MenuView<'_> {
    pub(crate) fn gap(&self, change: SettingChange) -> Option<Words<'static>> {
        let cause = match change {
            SettingChange::Vsync(VsyncMode::Unlocked) => self.unlocked_gap,
            SettingChange::Resolution(resolution) => {
                resolution_gap(self.settings, self.resolution, resolution)
            }
            SettingChange::Limit(FrameLimit::Stable) => {
                let follows_screen = self.settings.vsync == VsyncMode::Auto;
                self.unlocked_gap.or(follows_screen.then_some("vsync_on"))
            }
            _ => None,
        };
        cause.map(Words)
    }

    pub(crate) fn gap_of(&self, row: MenuRow) -> Option<Words<'static>> {
        match row {
            MenuRow::Setting(SettingKind::Vsync) => {
                self.gap(SettingChange::Vsync(self.settings.vsync))
            }
            MenuRow::Setting(SettingKind::Resolution) => {
                self.gap(SettingChange::Resolution(self.settings.resolution))
            }
            MenuRow::Setting(SettingKind::Limit) => {
                self.gap(SettingChange::Limit(self.settings.limit))
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EscMenu {
    pub open: bool,
    pub pointer: Option<(i32, i32)>,
    pub(crate) first_row: Option<usize>,
    pub(crate) first_choice: Option<usize>,
    selected: usize,
}

impl EscMenu {
    pub const fn index(&self) -> usize {
        self.selected
    }

    pub const fn select(&mut self, index: usize) {
        if index < ROWS.len() {
            self.selected = index;
        }
    }

    pub const fn selected(&self) -> MenuRow {
        ROWS[self.selected]
    }

    pub const fn selected_setting(&self) -> Option<SettingKind> {
        match self.selected() {
            MenuRow::Setting(kind) if self.open => Some(kind),
            _ => None,
        }
    }

    pub fn handle(&mut self, press: impl Into<KeyPress>, settings: Settings) -> Option<MenuAction> {
        let KeyPress { key, shift, .. } = press.into();
        let fine = match self.selected() {
            MenuRow::Setting(SettingKind::Format) => Some(reshape(key, settings)),
            MenuRow::Setting(SettingKind::Limit) => Some(adjust(key, settings)),
            _ => None,
        };
        if let Some(change) = fine.filter(|_| shift) {
            return change.map(MenuAction::Setting);
        }
        let forward = match key {
            Key::Up => {
                self.selected = (self.selected + ROWS.len() - 1) % ROWS.len();
                return None;
            }
            Key::Down => {
                self.selected = (self.selected + 1) % ROWS.len();
                return None;
            }
            Key::Left => false,
            Key::Right | Key::Enter => true,
            Key::Escape | Key::F3 | Key::Letter(_) => return None,
        };
        Some(match self.selected() {
            MenuRow::Setting(kind) => MenuAction::Setting(settings.cycled(kind, forward)),
            MenuRow::Rom if key == Key::Enter => MenuAction::OpenRom,
            MenuRow::Rom => return None,
            MenuRow::Model => MenuAction::Model { forward },
            MenuRow::Music => MenuAction::Music { forward },
        })
    }

    pub fn draw(&self, painter: &mut Painter, view: MenuView<'_>, layout: &MenuLayout) {
        painter.scale = layout.grid.scale;
        painter.rect(layout.grid.panel, PANEL);
        if let Some((_, zone)) = self.aimed(view, layout).filter(|(_, zone)| zone.width > 0) {
            painter.rect(zone, HOVER);
        }
        let mut page = Page::new(painter, layout);
        page.print(TITLE_LINE, 0, TEXT, format_args!("{TITLE}"));
        let first = self.first_row(layout);
        if layout.rows < ROWS.len() {
            page.scroll(first);
        }
        for (index, row) in ROWS.into_iter().skip(first).take(layout.rows).enumerate() {
            let selected = row == self.selected();
            page.setting(SETTINGS_LINE + index, row, view, selected);
        }
        match self.selected() {
            MenuRow::Setting(kind @ (SettingKind::Display | SettingKind::Quality)) => {
                page.costs(kind, view);
            }
            MenuRow::Setting(SettingKind::Format) => page.format(view),
            MenuRow::Setting(SettingKind::Resolution) if keeps_console_size(view.settings) => {
                page.console_picture(view);
            }
            MenuRow::Setting(SettingKind::Resolution) => {
                page.resolutions(self.choices(view.settings), view);
            }
            MenuRow::Setting(SettingKind::Vsync) => page.periods(view),
            MenuRow::Setting(SettingKind::Limit) => page.limit(view),
            _ => {}
        }
        if let Some(steps) = steps(self.selected()) {
            page.steps(steps.map(|(_, label)| label));
        }
        let hint = match self.selected() {
            MenuRow::Rom => ROM_HINT,
            _ => SELECT_HINT,
        };
        for (index, hint) in [hint, CLOSE_HINT].into_iter().enumerate() {
            page.print(layout.hint_line() + index, 0, MUTED, format_args!("{hint}"));
        }
    }
}
