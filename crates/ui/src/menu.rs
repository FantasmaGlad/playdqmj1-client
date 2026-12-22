use core::fmt;

use playdqmj1_engine::diagnostics::{CostTable, OptionCost, Reading, Words};
use playdqmj1_engine::{Key, MasterVolume, SettingChange, SettingKind, Settings, VsyncMode};

use crate::figures::Hundredths;
use crate::menu_layout::{
    ARROW_COLUMNS, COST_LINE, COST_LINES, CPU_COLUMNS, GPU_COLUMNS, HINT_LINE, LABEL_COLUMNS,
    MARKER_COLUMNS, MIN_COLUMNS, MenuLayout, NOTE_LINE, SETTINGS_LINE, SETTINGS_LINES, TITLE_LINE,
};
use crate::painter::{Painter, Rgba, columns_of};
use crate::palette::{MUTED, TEXT};
use crate::text_flow::first_line;

const SELECTED: Rgba = [0xFF, 0xD8, 0x50, 0xFF];
const PANEL: Rgba = [0x08, 0x10, 0x20, 0xE0];
const SELECT_HINT: &str = "Up/Down row  Left/Right value";
const ROM_HINT: &str = "Up/Down row  Enter open a ROM";
const CLOSE_HINT: &str = "Esc close  Ctrl+O open a ROM";
const NONE: &str = "n/a (no rom)";
const NOT_MEASURED: &str = "not measured";
const COST_COLUMNS: usize = CPU_COLUMNS + GPU_COLUMNS;
const VOLUME_TEXT_COLUMNS: usize = "[] 100%".len();
const VALUE_COLUMN: usize = MARKER_COLUMNS + LABEL_COLUMNS + ARROW_COLUMNS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRow {
    Setting(SettingKind),
    Rom,
    Model,
    Music,
}

const ROWS: [MenuRow; 7] = [
    MenuRow::Setting(SettingKind::Display),
    MenuRow::Setting(SettingKind::Quality),
    MenuRow::Setting(SettingKind::Vsync),
    MenuRow::Setting(SettingKind::Volume),
    MenuRow::Rom,
    MenuRow::Model,
    MenuRow::Music,
];

const _: () = assert!(ROWS.len() <= SETTINGS_LINES);
const _: () = assert!(SELECT_HINT.len() <= MIN_COLUMNS);
const _: () = assert!(ROM_HINT.len() <= MIN_COLUMNS);
const _: () = assert!(CLOSE_HINT.len() <= MIN_COLUMNS);
const _: () = assert!(NOT_MEASURED.len() < COST_COLUMNS);
const _: () = assert!(SettingKind::Display.changes().len() <= COST_LINES);
const _: () = assert!(SettingKind::Quality.changes().len() <= COST_LINES);
const _: () = assert!(SettingKind::Vsync.changes().len() <= COST_LINES);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Setting(SettingChange),
    OpenRom,
    Model { forward: bool },
    Music { forward: bool },
}

#[derive(Debug, Clone, Copy)]
pub struct MenuView<'a> {
    pub settings: Settings,
    pub costs: &'a CostTable,
    pub cpu_scope: &'static str,
    pub unlocked_gap: Option<&'static str>,
    pub rom: Option<&'a str>,
    pub model: Option<&'a str>,
    pub music: Option<&'a str>,
}

impl MenuView<'_> {
    fn gap(&self, change: SettingChange) -> Option<Words<'static>> {
        let unlocked = change == SettingChange::Vsync(VsyncMode::Unlocked);
        self.unlocked_gap.filter(|_| unlocked).map(Words)
    }

    fn gap_of(&self, row: MenuRow) -> Option<Words<'static>> {
        let vsync = row == MenuRow::Setting(SettingKind::Vsync);
        self.gap(SettingChange::Vsync(self.settings.vsync))
            .filter(|_| vsync)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EscMenu {
    pub open: bool,
    selected: usize,
}

impl EscMenu {
    pub const fn selected(&self) -> MenuRow {
        ROWS[self.selected]
    }

    pub fn handle(&mut self, key: Key, settings: Settings) -> Option<MenuAction> {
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
        let mut page = Page { painter, layout };
        page.print(TITLE_LINE, 0, TEXT, format_args!("Settings"));
        for (index, row) in ROWS.into_iter().enumerate() {
            let selected = row == self.selected();
            page.setting(SETTINGS_LINE + index, row, view, selected);
        }
        if let MenuRow::Setting(kind) = self.selected()
            && SettingKind::RENDERING.contains(&kind)
        {
            page.costs(kind, view);
        }
        let hint = match self.selected() {
            MenuRow::Rom => ROM_HINT,
            _ => SELECT_HINT,
        };
        for (index, hint) in [hint, CLOSE_HINT].into_iter().enumerate() {
            page.print(HINT_LINE + index, 0, MUTED, format_args!("{hint}"));
        }
    }
}

struct Page<'a> {
    painter: &'a mut Painter,
    layout: &'a MenuLayout,
}

impl Page<'_> {
    fn print(&mut self, line: usize, column: usize, color: Rgba, text: fmt::Arguments<'_>) {
        let grid = &self.layout.grid;
        self.painter
            .print(grid.cell(line, column), grid.columns - column, color, text);
    }

    fn setting(&mut self, line: usize, row: MenuRow, view: MenuView<'_>, selected: bool) {
        let (label, value) = row_text(row, view);
        let marker = if selected { '>' } else { ' ' };
        let color = if selected { SELECTED } else { TEXT };
        let width = self.layout.value_columns;
        let (left, right) = if row == MenuRow::Rom {
            (' ', ' ')
        } else {
            ('<', '>')
        };
        self.print(
            line,
            0,
            color,
            format_args!("{marker:<MARKER_COLUMNS$}{label:<LABEL_COLUMNS$}{left}"),
        );
        if row == MenuRow::Setting(SettingKind::Volume) {
            self.volume(line, color, view.settings.volume);
        } else if let Some(cause) = view.gap_of(row) {
            self.unavailable(line, color, value, cause);
        } else if let MenuRow::Setting(_) = row {
            let value = first_line(value, width);
            self.print(line, VALUE_COLUMN, color, format_args!("{value}"));
        } else {
            let (gap, tail) = clipped_tail(value, width);
            self.print(line, VALUE_COLUMN, color, format_args!("{gap}{tail}"));
        }
        self.print(line, VALUE_COLUMN + width, color, format_args!(" {right}"));
    }

    fn unavailable(&mut self, line: usize, color: Rgba, value: &str, cause: Words<'_>) {
        let columns = columns_of(format_args!("{value} n/a ({cause})"));
        if columns <= self.layout.value_columns {
            let text = format_args!("{value} n/a ({cause})");
            self.print(line, VALUE_COLUMN, color, text);
        } else {
            self.print(line, VALUE_COLUMN, color, format_args!("{value} n/a"));
        }
    }

    fn volume(&mut self, line: usize, color: Rgba, volume: MasterVolume) {
        let steps = usize::from(MasterVolume::MAX_STEP);
        let cells = (self.layout.value_columns - VOLUME_TEXT_COLUMNS).min(steps);
        let filled = (usize::from(volume.step()) * cells).div_ceil(steps);
        let empty = cells - filled;
        self.print(
            line,
            VALUE_COLUMN,
            color,
            format_args!("[{:=<filled$}{:.<empty$}]{:>4}%", "", "", volume.id()),
        );
    }

    fn costs(&mut self, kind: SettingKind, view: MenuView<'_>) {
        let label = kind.label();
        let title = MARKER_COLUMNS + self.layout.cost_label_columns;
        self.print(
            COST_LINE,
            0,
            MUTED,
            format_args!(
                "{label:<title$}{:>CPU_COLUMNS$}{:>GPU_COLUMNS$}",
                "CPU ms", "GPU ms"
            ),
        );
        for (index, change) in kind.changes().iter().enumerate() {
            let line = COST_LINE + 1 + index;
            let label = first_line(change.value_label(), self.layout.cost_label_columns);
            let settings = view.settings.with(*change);
            let marker = if settings == view.settings { '*' } else { ' ' };
            self.print(line, 0, MUTED, format_args!("{marker} {label}"));
            match view.gap(*change) {
                Some(cause) => self.print(line, title, MUTED, format_args!("n/a ({cause})")),
                None => self.cost((line, title), view.costs.get(settings)),
            }
        }
        self.notes(kind, view);
    }

    fn notes(&mut self, kind: SettingKind, view: MenuView<'_>) {
        let measured = || {
            let changes = kind.changes().iter().copied();
            let offered = changes.filter(|change| view.gap(*change).is_none());
            offered.filter_map(|change| view.costs.get(view.settings.with(change)))
        };
        let cause = measured().find_map(|cost| cost.cpu_ms.err());
        let cpu = Words(cause.unwrap_or(view.cpu_scope));
        self.print(NOTE_LINE, 0, MUTED, format_args!("CPU: {cpu}"));
        if let Some(cause) = measured().find_map(|cost| cost.gpu_ms.err()) {
            let gpu = Words(cause);
            self.print(NOTE_LINE + 1, 0, MUTED, format_args!("GPU: {gpu}"));
        }
    }

    fn cost(&mut self, (line, column): (usize, usize), cost: Option<OptionCost>) {
        let Some(cost) = cost else {
            let text = format_args!("{NOT_MEASURED:>COST_COLUMNS$}");
            self.print(line, column, MUTED, text);
            return;
        };
        self.time((line, column), CPU_COLUMNS, cost.cpu_ms);
        self.time((line, column + CPU_COLUMNS), GPU_COLUMNS, cost.gpu_ms);
    }

    fn time(&mut self, (line, column): (usize, usize), width: usize, reading: Reading) {
        match reading.map(Hundredths) {
            Ok(ms) => self.print(line, column, MUTED, format_args!("{ms:>width$}")),
            Err(_) => self.print(line, column, MUTED, format_args!("{:>width$}", "n/a")),
        }
    }
}

fn row_text(row: MenuRow, view: MenuView<'_>) -> (&'static str, &str) {
    match row {
        MenuRow::Setting(kind) => (kind.label(), view.settings.value_label(kind)),
        MenuRow::Rom => ("ROM", view.rom.unwrap_or(NONE)),
        MenuRow::Model => ("Model", view.model.unwrap_or(NONE)),
        MenuRow::Music => ("Music", view.music.unwrap_or(NONE)),
    }
}

fn clipped_tail(text: &str, columns: usize) -> (&'static str, &str) {
    const GAP: &str = "..";
    let count = text.chars().count();
    if count <= columns {
        return ("", text);
    }
    let skipped = count - columns.saturating_sub(GAP.len());
    let start = text
        .char_indices()
        .nth(skipped)
        .map_or(text.len(), |(index, _)| index);
    (GAP, &text[start..])
}
