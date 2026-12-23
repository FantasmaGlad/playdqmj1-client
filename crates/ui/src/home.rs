use core::fmt;

use playdqmj1_engine::{RomProgress, RomStage, Session};

use crate::font::GLYPH_SIZE;
use crate::menu::EscMenu;
use crate::painter::{Painter, Rect, Rgba, pixels};
use crate::palette::{MUTED, SERIES, TEXT};
use crate::panel_grid::{GridSize, PanelGrid, ROWS_PER_SCALE};
use crate::text_flow::wrapped;

const TITLE: Rgba = [0xFF, 0xD8, 0x50, 0xFF];
const REFUSAL: Rgba = [0xFF, 0x90, 0x80, 0xFF];
const PANEL: Rgba = [0x08, 0x10, 0x20, 0xF0];
const TRACK: Rgba = [0x28, 0x34, 0x48, 0xFF];
const GUIDE: &str = "Open a Dragon Quest Monsters: Joker ROM file (.nds) to start";
const WAYS: &str = "Press Enter or Ctrl+O, or click";
const WAYS_WITH_DROP: &str = "Press Enter or Ctrl+O, or click, or drop the file on this window";
const GUIDE_COLUMNS: usize = "Open a Dragon Quest Monsters: Joker".len();
const GUIDE_LINES: usize = 5;
const REFUSED: &str = "The file was not opened";

const TITLE_LINE: usize = 0;
const GUIDE_LINE: usize = TITLE_LINE + 2;
const STATUS_LINE: usize = GUIDE_LINE + GUIDE_LINES + 1;
const REASON_LINE: usize = STATUS_LINE + 1;
const REASON_LINES: usize = 4;
const HINT_LINE: usize = REASON_LINE + REASON_LINES + 1;
const SIZE: GridSize = GridSize {
    min_columns: 29,
    columns: GUIDE_COLUMNS,
    max_columns: 48,
    lines: HINT_LINE + 1,
    rows_per_scale: ROWS_PER_SCALE / 2,
};

pub fn layout(surface: (u32, u32)) -> PanelGrid {
    PanelGrid::centered(surface, SIZE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeHost {
    Client,
    Page,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomeView<'a> {
    pub stage: RomStage<'a>,
    pub loaded: bool,
    pub takes_drops: bool,
}

impl<'a> HomeView<'a> {
    pub fn of(session: &'a Session, takes_drops: bool) -> Self {
        Self {
            stage: session.rom_stage(),
            loaded: session.is_rom_ready(),
            takes_drops,
        }
    }

    pub(crate) fn is_shown(session: &Session, menu: &EscMenu, host: HomeHost) -> bool {
        host == HomeHost::Client && !menu.open && session.rom_stage() != RomStage::Ready
    }

    pub fn draw(self, painter: &mut Painter, grid: &PanelGrid) {
        painter.scale = grid.scale;
        painter.rect(grid.panel, PANEL);
        let mut page = Page { painter, grid };
        page.print(TITLE_LINE, TITLE, format_args!("PlayDQMJ1"));
        page.guide(if self.takes_drops {
            WAYS_WITH_DROP
        } else {
            WAYS
        });
        match self.stage {
            RomStage::Empty | RomStage::Ready => {}
            RomStage::Reading(progress) => page.progress("Reading the file", progress),
            RomStage::Indexing(progress) => page.progress("Indexing the ROM", progress),
            RomStage::Refused(reason) => page.refusal(reason),
        }
        let hint = match self.stage {
            RomStage::Refused(_) if self.loaded => "Esc back to the loaded ROM",
            _ => "Esc settings   F3 diagnostics",
        };
        page.print(HINT_LINE, MUTED, format_args!("{hint}"));
    }
}

struct Page<'a> {
    painter: &'a mut Painter,
    grid: &'a PanelGrid,
}

impl Page<'_> {
    fn print(&mut self, line: usize, color: Rgba, text: fmt::Arguments<'_>) {
        self.painter
            .print(self.grid.cell(line, 0), self.grid.columns, color, text);
    }

    fn guide(&mut self, ways: &str) {
        let columns = self.grid.columns.min(GUIDE_COLUMNS);
        let between = usize::from(columns == GUIDE_COLUMNS);
        let mut line = GUIDE_LINE;
        for paragraph in [GUIDE, ways] {
            for text in wrapped(paragraph, columns) {
                self.print(line, TEXT, format_args!("{text}"));
                line += 1;
            }
            line += between;
        }
    }

    fn progress(&mut self, label: &str, progress: RomProgress) {
        let percent = progress.percent();
        self.print(STATUS_LINE, TEXT, format_args!("{label} {percent}%"));
        let (x, y) = self.grid.cell(REASON_LINE, 0);
        let glyph = pixels(GLYPH_SIZE) * self.grid.scale;
        let track = Rect {
            x,
            y,
            width: pixels(self.grid.columns) * glyph,
            height: glyph,
        };
        self.painter.rect(track, TRACK);
        let done = Rect {
            width: track.width * i32::from(percent) / 100,
            ..track
        };
        self.painter.rect(done, SERIES[0]);
    }

    fn refusal(&mut self, reason: &str) {
        self.print(STATUS_LINE, REFUSAL, format_args!("{REFUSED}"));
        let lines = wrapped(reason, self.grid.columns).take(REASON_LINES);
        for (index, line) in lines.enumerate() {
            self.print(REASON_LINE + index, TEXT, format_args!("{line}"));
        }
    }
}
