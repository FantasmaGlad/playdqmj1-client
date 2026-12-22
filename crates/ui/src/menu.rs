use core::fmt;

use playdqmj1_engine::diagnostics::{Costs, FramePeriods, OptionCost, Reading, Words};
use playdqmj1_engine::{
    DrawnPicture, Key, KeyPress, MasterVolume, SettingChange, SettingKind, Settings, ValueId,
    VsyncMode,
};

use crate::figures::Hundredths;
use crate::menu_layout::{
    ARROW_COLUMNS, COST_LINE, COST_LINES, CPU_COLUMNS, GPU_COLUMNS, HINT_LINE, LABEL_COLUMNS,
    MARKER_COLUMNS, MIN_COLUMNS, MenuLayout, NOTE_LINE, PICTURE_COLUMNS, SETTINGS_LINE,
    SETTINGS_LINES, TITLE_LINE,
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
const CPU_SCOPE: &str = "CPU: scene encoding";
const FORMAT_NOTE: &str = "Shift+arrows set any x:y";
const FORMAT_SCOPE: &str = "More of the scene is drawn";
const LIMIT_NOTE: &str = "Shift+arrows by 1 or 10";
const SCREEN_NOTE: &str = "VSync follows the screen";
const PERIOD_NOTE: &str = "VSync changes the period only";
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

const ROWS: [MenuRow; 9] = [
    MenuRow::Setting(SettingKind::Display),
    MenuRow::Setting(SettingKind::Format),
    MenuRow::Setting(SettingKind::Quality),
    MenuRow::Setting(SettingKind::Vsync),
    MenuRow::Setting(SettingKind::Limit),
    MenuRow::Setting(SettingKind::Volume),
    MenuRow::Rom,
    MenuRow::Model,
    MenuRow::Music,
];

const _: () = assert!(ROWS.len() <= SETTINGS_LINES);
const _: () = assert!(SELECT_HINT.len() <= MIN_COLUMNS);
const _: () = assert!(ROM_HINT.len() <= MIN_COLUMNS);
const _: () = assert!(CLOSE_HINT.len() <= MIN_COLUMNS);
const _: () = assert!(CPU_SCOPE.len() <= MIN_COLUMNS);
const _: () = assert!(FORMAT_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(FORMAT_SCOPE.len() <= MIN_COLUMNS);
const _: () = assert!(LIMIT_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(SCREEN_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(PERIOD_NOTE.len() <= MIN_COLUMNS);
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
    pub costs: &'a Costs,
    pub periods: &'a FramePeriods,
    pub picture: Option<DrawnPicture>,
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
        let mut page = Page { painter, layout };
        page.print(TITLE_LINE, 0, TEXT, format_args!("Settings"));
        for (index, row) in ROWS.into_iter().enumerate() {
            let selected = row == self.selected();
            page.setting(SETTINGS_LINE + index, row, view, selected);
        }
        match self.selected() {
            MenuRow::Setting(kind @ (SettingKind::Display | SettingKind::Quality)) => {
                page.costs(kind, view);
            }
            MenuRow::Setting(SettingKind::Format) => page.format(view),
            MenuRow::Setting(SettingKind::Vsync) => page.periods(view),
            MenuRow::Setting(SettingKind::Limit) => page.limit(view),
            _ => {}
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
        let (label, value) = row_text(row, view, self.layout.value_columns);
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
        } else {
            self.print(line, VALUE_COLUMN, color, format_args!("{value}"));
        }
        self.print(line, VALUE_COLUMN + width, color, format_args!(" {right}"));
    }

    fn unavailable(&mut self, line: usize, color: Rgba, value: RowValue<'_>, cause: Words<'_>) {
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

    fn option(&mut self, index: usize, change: SettingChange, view: MenuView<'_>) -> usize {
        let line = COST_LINE + 1 + index;
        let label = clipped(change.value_label(), self.layout.cost_label_columns);
        let selected = view.settings.with(change) == view.settings;
        let marker = if selected { '*' } else { ' ' };
        self.print(line, 0, MUTED, format_args!("{marker} {label}"));
        line
    }

    fn costs(&mut self, kind: SettingKind, view: MenuView<'_>) {
        let label = kind.label();
        let title = MARKER_COLUMNS + self.layout.cost_label_columns;
        let text = format_args!(
            "{label:<title$}{:>CPU_COLUMNS$}{:>GPU_COLUMNS$}",
            "CPU ms", "GPU ms"
        );
        self.print(COST_LINE, 0, MUTED, text);
        if self.layout.shows_pictures {
            let text = format_args!("{:>PICTURE_COLUMNS$}", "Drawn");
            self.print(COST_LINE, title + COST_COLUMNS, MUTED, text);
        }
        for (index, change) in kind.changes().iter().enumerate() {
            let line = self.option(index, *change, view);
            match view.costs.get(*change) {
                Some(Ok(cost)) => self.cost((line, title), cost),
                Some(Err(cause)) => {
                    let cause = Words(cause);
                    self.print(line, title, MUTED, format_args!("n/a ({cause})"));
                }
                None => self.not_measured((line, title)),
            }
        }
        self.notes(kind, view);
    }

    fn format(&mut self, view: MenuView<'_>) {
        self.print(COST_LINE, 0, MUTED, format_args!("{FORMAT_NOTE}"));
        self.print(NOTE_LINE, 0, MUTED, format_args!("{FORMAT_SCOPE}"));
        self.picture(view);
    }

    fn limit(&mut self, view: MenuView<'_>) {
        self.print(COST_LINE, 0, MUTED, format_args!("{LIMIT_NOTE}"));
        let line = COST_LINE + 1;
        match view.periods.get(view.settings.vsync) {
            Some(ms) if ms > 0.0 => {
                let rate = Hundredths(1_000.0 / ms);
                self.print(line, 0, MUTED, format_args!("Reached: {rate} FPS"));
            }
            _ => self.print(line, 0, MUTED, format_args!("Reached: {NOT_MEASURED}")),
        }
        if view.settings.vsync == VsyncMode::Auto {
            self.print(NOTE_LINE, 0, MUTED, format_args!("{SCREEN_NOTE}"));
        }
        self.picture(view);
    }

    fn periods(&mut self, view: MenuView<'_>) {
        let label = SettingKind::Vsync.label();
        let title = MARKER_COLUMNS + self.layout.cost_label_columns;
        let text = format_args!("{label:<title$}{:>COST_COLUMNS$}", "Frame ms");
        self.print(COST_LINE, 0, MUTED, text);
        for (index, vsync) in VsyncMode::ALL.into_iter().enumerate() {
            let change = SettingChange::Vsync(vsync);
            let line = self.option(index, change, view);
            if let Some(cause) = view.gap(change) {
                self.print(line, title, MUTED, format_args!("n/a ({cause})"));
            } else if let Some(ms) = view.periods.get(vsync) {
                self.time((line, title), COST_COLUMNS, Ok(ms));
            } else {
                self.not_measured((line, title));
            }
        }
        self.print(NOTE_LINE, 0, MUTED, format_args!("{PERIOD_NOTE}"));
        self.picture(view);
    }

    fn notes(&mut self, kind: SettingKind, view: MenuView<'_>) {
        let measured = || {
            let changes = kind.changes().iter();
            changes.filter_map(|change| view.costs.get(*change)?.ok())
        };
        match measured().find_map(|cost| cost.cpu_ms.err()) {
            Some(cause) => {
                let cpu = Words(cause);
                self.print(NOTE_LINE, 0, MUTED, format_args!("CPU: {cpu}"));
            }
            None => self.print(NOTE_LINE, 0, MUTED, format_args!("{CPU_SCOPE}")),
        }
        let line = view.costs.line(kind);
        if let Some(cause) = measured().find_map(|cost| cost.gpu_ms.err()) {
            let gpu = Words(cause);
            self.print(NOTE_LINE + 1, 0, MUTED, format_args!("GPU: {gpu}"));
        } else if let Some(cause) = line.and_then(|line| line.supersampling_gap) {
            let gap = Words(cause);
            self.print(NOTE_LINE + 1, 0, MUTED, format_args!("Ultra 2x: {gap}"));
        }
        self.picture(view);
    }

    fn picture(&mut self, view: MenuView<'_>) {
        if let Some(picture) = view.picture {
            self.print(NOTE_LINE + 2, 0, MUTED, format_args!("{picture}"));
        }
    }

    fn not_measured(&mut self, (line, column): (usize, usize)) {
        let text = format_args!("{NOT_MEASURED:>COST_COLUMNS$}");
        self.print(line, column, MUTED, text);
    }

    fn cost(&mut self, (line, column): (usize, usize), cost: OptionCost) {
        self.time((line, column), CPU_COLUMNS, cost.cpu_ms);
        self.time((line, column + CPU_COLUMNS), GPU_COLUMNS, cost.gpu_ms);
        if self.layout.shows_pictures {
            let picture = Scaled(cost.picture);
            let text = format_args!("{picture:>PICTURE_COLUMNS$}");
            self.print(line, column + COST_COLUMNS, MUTED, text);
        }
    }

    fn time(&mut self, (line, column): (usize, usize), width: usize, reading: Reading) {
        match reading.map(Hundredths) {
            Ok(ms) => self.print(line, column, MUTED, format_args!("{ms:>width$}")),
            Err(_) => self.print(line, column, MUTED, format_args!("{:>width$}", "n/a")),
        }
    }
}

struct Scaled(DrawnPicture);

impl fmt::Display for Scaled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(picture) = self;
        let (width, height) = picture.shown;
        if picture.drawn == picture.shown {
            return picture.size().fmt(f);
        }
        f.pad(&format!("{} to {width}x{height}", picture.size()))
    }
}

#[derive(Debug, Clone, Copy)]
enum RowValue<'a> {
    Setting(ValueId),
    Tail(&'static str, &'a str),
}

impl fmt::Display for RowValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setting(value) => value.fmt(f),
            Self::Tail(gap, tail) => write!(f, "{gap}{tail}"),
        }
    }
}

fn row_text(row: MenuRow, view: MenuView<'_>, columns: usize) -> (&'static str, RowValue<'_>) {
    match row {
        MenuRow::Setting(kind) => {
            let value = clipped(view.settings.value_label(kind), columns);
            (kind.label(), RowValue::Setting(value))
        }
        MenuRow::Rom => ("ROM", clipped_tail(view.rom.unwrap_or(NONE), columns)),
        MenuRow::Model => ("Model", clipped_tail(view.model.unwrap_or(NONE), columns)),
        MenuRow::Music => ("Music", clipped_tail(view.music.unwrap_or(NONE), columns)),
    }
}

fn clipped(value: ValueId, columns: usize) -> ValueId {
    match value {
        ValueId::Name(name) => ValueId::Name(first_line(name, columns)),
        ValueId::Ratio(_) | ValueId::Rate(_) => value,
    }
}

fn reshape(key: Key, settings: Settings) -> Option<SettingChange> {
    let (width, height) = match key {
        Key::Left => (-1, 0),
        Key::Right => (1, 0),
        Key::Up => (0, 1),
        Key::Down => (0, -1),
        _ => return None,
    };
    settings.reshaped(width, height)
}

fn adjust(key: Key, settings: Settings) -> Option<SettingChange> {
    let change = match key {
        Key::Left => -1,
        Key::Right => 1,
        Key::Up => 10,
        Key::Down => -10,
        _ => return None,
    };
    settings.limit.stepped(change).map(SettingChange::Limit)
}

fn clipped_tail(text: &str, columns: usize) -> RowValue<'_> {
    const GAP: &str = "..";
    let count = text.chars().count();
    if count <= columns {
        return RowValue::Tail("", text);
    }
    let skipped = count - columns.saturating_sub(GAP.len());
    let start = text
        .char_indices()
        .nth(skipped)
        .map_or(text.len(), |(index, _)| index);
    RowValue::Tail(GAP, &text[start..])
}
