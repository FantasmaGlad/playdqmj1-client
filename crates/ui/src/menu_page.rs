use core::fmt;

use playdqmj1_engine::diagnostics::{OptionCost, Reading, Words, cause};
use playdqmj1_engine::{
    DisplayMode, DrawnPicture, FrameLimit, MasterVolume, Resolution, SettingChange, SettingKind,
    VsyncMode,
};

use crate::figures::Hundredths;
use crate::menu::{MenuRow, MenuView};
use crate::menu_layout::{
    ARROW_COLUMNS, COST_LINES, CPU_COLUMNS, GPU_COLUMNS, LABEL_COLUMNS, MARKER_COLUMNS,
    MIN_COLUMNS, MenuLayout, PICTURE_COLUMNS, ROW_COUNT, STEPS, TITLE_LINE,
};
use crate::menu_values::{RowValue, clipped, row_text};
use crate::painter::{Painter, Rgba, columns_of, pixels};
use crate::palette::{MUTED, TEXT};

const SELECTED: Rgba = [0xFF, 0xD8, 0x50, 0xFF];
pub const REFUSED: Rgba = [0x70, 0x74, 0x7C, 0xFF];
const UP: &str = "[^]";
const DOWN: &str = "[v]";
const NOT_MEASURED: &str = "not measured";
const CPU_SCOPE: &str = "CPU: scene encoding";
const FORMAT_NOTE: &str = "Shift+arrows set any x:y";
const FORMAT_SCOPE: &str = "More of the scene is drawn";
const LIMIT_NOTE: &str = "Shift+arrows by 1 or 10";
const SCREEN_NOTE: &str = "VSync follows the screen";
const STABLE_NOTE: &str = "Stable needs VSync off";
const CPU_ONLY_NOTE: &str = "GPU not timed: CPU time only";
const MENU_NOTE: &str = "Menus keep the screen size";
const CONSOLE_NOTE: &str = "Classic keeps console pixels";
const CONSOLE_LABEL: &str = "Classic";
const DISPLAY_NOTE: &str = "Another Display frees it";
const QUALITY_NOTE: &str = "Another Quality frees it";
const PERIOD_NOTE: &str = "VSync changes the period only";
const SCALE_COLUMNS: usize = "200% ".len();
const COST_COLUMNS: usize = CPU_COLUMNS + GPU_COLUMNS;
const VOLUME_TEXT_COLUMNS: usize = "[] 100%".len();
const VALUE_COLUMN: usize = MARKER_COLUMNS + LABEL_COLUMNS + ARROW_COLUMNS;
const _: () = assert!(CPU_SCOPE.len() <= MIN_COLUMNS);
const _: () = assert!(FORMAT_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(FORMAT_SCOPE.len() <= MIN_COLUMNS);
const _: () = assert!(LIMIT_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(SCREEN_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(STABLE_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(CPU_ONLY_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(MENU_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(CONSOLE_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(DISPLAY_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(QUALITY_NOTE.len() <= MIN_COLUMNS);
const _: () = assert!(PERIOD_NOTE.len() <= MIN_COLUMNS);
const REFUSED_COLUMNS: usize = MARKER_COLUMNS + SCALE_COLUMNS + "n/a (out of memory)".len();
const _: () = assert!(REFUSED_COLUMNS <= MIN_COLUMNS);
const _: () = assert!(NOT_MEASURED.len() < COST_COLUMNS);
const _: () = assert!(SettingKind::Display.changes().len() <= COST_LINES);
const _: () = assert!(SettingKind::Quality.changes().len() <= COST_LINES);
const _: () = assert!(SettingKind::Vsync.changes().len() <= COST_LINES);

#[derive(Debug)]
pub struct Page<'a> {
    painter: &'a mut Painter,
    layout: &'a MenuLayout,
}

impl<'a> Page<'a> {
    pub const fn new(painter: &'a mut Painter, layout: &'a MenuLayout) -> Self {
        Self { painter, layout }
    }
}

impl Page<'_> {
    pub fn print(&mut self, line: usize, column: usize, color: Rgba, text: fmt::Arguments<'_>) {
        let grid = &self.layout.grid;
        self.painter.print(
            self.layout.cell(line, column),
            grid.columns - column,
            color,
            text,
        );
    }

    pub fn setting(&mut self, line: usize, row: MenuRow, view: MenuView<'_>, selected: bool) {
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
            self.unavailable(line, value, cause);
        } else {
            self.print(line, VALUE_COLUMN, color, format_args!("{value}"));
        }
        self.print(line, VALUE_COLUMN + width, color, format_args!(" {right}"));
    }

    fn unavailable(&mut self, line: usize, value: RowValue<'_>, cause: Words<'_>) {
        let columns = columns_of(format_args!("{value} n/a ({cause})"));
        if columns <= self.layout.value_columns {
            let text = format_args!("{value} n/a ({cause})");
            self.print(line, VALUE_COLUMN, REFUSED, text);
        } else {
            self.print(line, VALUE_COLUMN, REFUSED, format_args!("{value} n/a"));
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
        let line = self.layout.cost_line() + 1 + index;
        let label = clipped(change.value_label(), self.layout.cost_label_columns);
        let selected = view.settings.with(change) == view.settings;
        let marker = if selected { '*' } else { ' ' };
        let color = view.gap(change).map_or(MUTED, |_| REFUSED);
        self.print(line, 0, color, format_args!("{marker} {label}"));
        line
    }

    pub fn steps(&mut self, labels: [&str; STEPS]) {
        let (_, y) = self.layout.cell(self.layout.step_line(), 0);
        for (label, zone) in labels.into_iter().zip(self.layout.steps()) {
            let columns = label.len() + 2;
            let width = pixels(columns) * self.painter.advance();
            let origin = (zone.x + (zone.width - width) / 2, y);
            self.painter
                .print(origin, columns, TEXT, format_args!("[{label}]"));
        }
    }

    pub fn scroll(&mut self, first: usize) {
        let (from, to) = (first + 1, first + self.layout.rows);
        let left = self.layout.scroll_column();
        let right = self.layout.grid.columns - DOWN.len();
        let columns = right - left - UP.len();
        let text = format!("{from}-{to} of {ROW_COUNT}");
        let color = |moves| if moves { TEXT } else { REFUSED };
        self.print(TITLE_LINE, left, color(first > 0), format_args!("{UP}"));
        let place = left + UP.len();
        self.print(TITLE_LINE, place, MUTED, format_args!("{text:^columns$}"));
        self.print(
            TITLE_LINE,
            right,
            color(to < ROW_COUNT),
            format_args!("{DOWN}"),
        );
    }

    fn resolution_title(&mut self) -> usize {
        let label = SettingKind::Resolution.label();
        let title = MARKER_COLUMNS + self.layout.cost_label_columns;
        let text = format_args!("{label:<title$}{:>COST_COLUMNS$}", "GPU ms");
        self.print(self.layout.cost_line(), 0, MUTED, text);
        title
    }

    pub fn console_picture(&mut self, view: MenuView<'_>) {
        let title = self.resolution_title();
        let line = self.layout.cost_line() + 1;
        self.print(line, 0, MUTED, format_args!("* {CONSOLE_LABEL}"));
        match view.resolution.console_gpu_ms {
            Some(ms) => self.time((line, title), COST_COLUMNS, Ok(ms)),
            None => self.not_measured((line, title)),
        }
        let note = self.layout.note_line();
        self.print(note, 0, MUTED, format_args!("{CONSOLE_NOTE}"));
        let way_out = if view.settings.display == DisplayMode::ClassicDs {
            DISPLAY_NOTE
        } else {
            QUALITY_NOTE
        };
        self.print(note + 1, 0, MUTED, format_args!("{way_out}"));
        self.picture(view);
    }

    pub fn resolutions(&mut self, choices: &[SettingChange], view: MenuView<'_>) {
        let title = self.resolution_title();
        let report = view.resolution;
        for (index, change) in choices.iter().copied().enumerate() {
            let SettingChange::Resolution(resolution) = change else {
                continue;
            };
            let line = self.option(index, change, view);
            let scale = match resolution {
                Resolution::Auto => report.scale.ok().filter(|_| report.target_ms.is_ok()),
                Resolution::Fixed(scale) => Some(scale),
            };
            if let Some(cause) = view.gap(change) {
                let column = MARKER_COLUMNS + SCALE_COLUMNS;
                self.print(line, column, REFUSED, format_args!("n/a ({cause})"));
            } else if let Some(ms) = scale.and_then(|scale| report.gpu_ms[scale.index()]) {
                self.time((line, title), COST_COLUMNS, Ok(ms));
            } else {
                self.not_measured((line, title));
            }
        }
        self.aim(view);
        self.print(
            self.layout.note_line() + 1,
            0,
            MUTED,
            format_args!("{MENU_NOTE}"),
        );
        self.picture(view);
    }

    fn aim(&mut self, view: MenuView<'_>) {
        let line = self.layout.note_line();
        match view.resolution.target_ms {
            Ok(ms) => {
                let rate = Hundredths(1_000.0 / ms);
                self.print(line, 0, MUTED, format_args!("Auto aims at {rate} FPS"));
            }
            Err(cause::FIXED_RESOLUTION | cause::CONSOLE_PICTURE) => {}
            Err(cause) => {
                let cause = Words(cause);
                self.print(line, 0, MUTED, format_args!("Auto at 100%: {cause}"));
            }
        }
    }

    pub fn costs(&mut self, kind: SettingKind, view: MenuView<'_>) {
        let label = kind.label();
        let title = MARKER_COLUMNS + self.layout.cost_label_columns;
        let text = format_args!(
            "{label:<title$}{:>CPU_COLUMNS$}{:>GPU_COLUMNS$}",
            "CPU ms", "GPU ms"
        );
        self.print(self.layout.cost_line(), 0, MUTED, text);
        if self.layout.shows_pictures {
            let text = format_args!("{:>PICTURE_COLUMNS$}", "Drawn");
            self.print(self.layout.cost_line(), title + COST_COLUMNS, MUTED, text);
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

    pub fn format(&mut self, view: MenuView<'_>) {
        self.print(
            self.layout.cost_line(),
            0,
            MUTED,
            format_args!("{FORMAT_NOTE}"),
        );
        self.print(
            self.layout.note_line(),
            0,
            MUTED,
            format_args!("{FORMAT_SCOPE}"),
        );
        self.picture(view);
    }

    pub fn limit(&mut self, view: MenuView<'_>) {
        let line = self.layout.cost_line();
        self.print(line, 0, MUTED, format_args!("{LIMIT_NOTE}"));
        match view.rate.map(Hundredths) {
            Ok(rate) => self.print(line + 1, 0, MUTED, format_args!("Reached: {rate} FPS")),
            Err(_) => self.print(line + 1, 0, MUTED, format_args!("Reached: {NOT_MEASURED}")),
        }
        let note = self.layout.note_line();
        if view.settings.vsync == VsyncMode::Auto {
            self.print(note, 0, MUTED, format_args!("{SCREEN_NOTE}"));
        }
        self.stable(note, view);
        self.picture(view);
    }

    fn stable(&mut self, line: usize, view: MenuView<'_>) {
        if view.gap(SettingChange::Limit(FrameLimit::Stable)).is_some() {
            self.print(line + 1, 0, REFUSED, format_args!("{STABLE_NOTE}"));
        } else if let Ok(rate) = view.resolution.stable {
            let rate = rate.per_second();
            self.print(line, 0, MUTED, format_args!("Stable holds {rate} FPS"));
            if !view.resolution.is_gpu_timed {
                self.print(line + 1, 0, MUTED, format_args!("{CPU_ONLY_NOTE}"));
            }
        }
    }

    pub fn periods(&mut self, view: MenuView<'_>) {
        let label = SettingKind::Vsync.label();
        let title = MARKER_COLUMNS + self.layout.cost_label_columns;
        let text = format_args!("{label:<title$}{:>COST_COLUMNS$}", "Frame ms");
        self.print(self.layout.cost_line(), 0, MUTED, text);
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
        self.print(
            self.layout.note_line(),
            0,
            MUTED,
            format_args!("{PERIOD_NOTE}"),
        );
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
                self.print(
                    self.layout.note_line(),
                    0,
                    MUTED,
                    format_args!("CPU: {cpu}"),
                );
            }
            None => self.print(
                self.layout.note_line(),
                0,
                MUTED,
                format_args!("{CPU_SCOPE}"),
            ),
        }
        if let Some(cause) = measured().find_map(|cost| cost.gpu_ms.err()) {
            let gpu = Words(cause);
            self.print(
                self.layout.note_line() + 1,
                0,
                MUTED,
                format_args!("GPU: {gpu}"),
            );
        }
        self.picture(view);
    }

    fn picture(&mut self, view: MenuView<'_>) {
        if let Some(picture) = view.picture {
            self.print(
                self.layout.note_line() + 2,
                0,
                MUTED,
                format_args!("{picture}"),
            );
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
