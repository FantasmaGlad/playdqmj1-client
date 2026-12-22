use crate::painter::{GLYPH_ADVANCE, pixels};
use crate::panel_grid::{GridSize, PanelGrid, ROWS_PER_SCALE};

pub const MARKER_COLUMNS: usize = 2;
pub const LABEL_COLUMNS: usize = 8;
pub const ARROW_COLUMNS: usize = 2;
pub const CPU_COLUMNS: usize = 7;
pub const GPU_COLUMNS: usize = 8;
pub const PICTURE_COLUMNS: usize = "  3840x2160x4 to 1920x1080".len();
pub const MIN_COLUMNS: usize = COST_FIXED_COLUMNS + SHORT_LABEL_COLUMNS;

pub const TITLE_LINE: usize = 0;
pub const SETTINGS_LINE: usize = 1;
pub const ROW_COUNT: usize = 10;
pub const FEWEST_ROWS: usize = 9;
pub const COST_LINES: usize = 4;
const LINES_BELOW_ROWS: usize = 1 + COST_LINES + NOTE_LINES + HINT_LINES;
const NOTE_LINES: usize = 3;
const HINT_LINES: usize = 2;

const FIXED_COLUMNS: usize = MARKER_COLUMNS + LABEL_COLUMNS + ARROW_COLUMNS * 2;
const COST_FIXED_COLUMNS: usize = MARKER_COLUMNS + CPU_COLUMNS + GPU_COLUMNS;
const SHORT_LABEL_COLUMNS: usize = "Split Screen".len();
const COST_LABEL_COLUMNS: usize = "Classic DS 256x192 ".len();
const MAX_VALUE_COLUMNS: usize = 48;

const fn size_of_rows(rows: usize) -> GridSize {
    GridSize {
        min_columns: MIN_COLUMNS,
        columns: COST_FIXED_COLUMNS + COST_LABEL_COLUMNS,
        max_columns: FIXED_COLUMNS + MAX_VALUE_COLUMNS,
        lines: SETTINGS_LINE + rows + LINES_BELOW_ROWS,
        rows_per_scale: ROWS_PER_SCALE,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuLayout {
    pub grid: PanelGrid,
    pub rows: usize,
    pub value_columns: usize,
    pub cost_label_columns: usize,
    pub shows_pictures: bool,
}

impl MenuLayout {
    pub fn for_surface(size: (u32, u32)) -> Self {
        let whole = size_of_rows(ROW_COUNT);
        let has_room = pixels(size.1) >= pixels(whole.lines) * GLYPH_ADVANCE;
        let rows = if has_room { ROW_COUNT } else { FEWEST_ROWS };
        let grid = PanelGrid::centered(size, size_of_rows(rows));
        Self {
            grid,
            rows,
            shows_pictures: grid.columns
                >= COST_FIXED_COLUMNS + COST_LABEL_COLUMNS + PICTURE_COLUMNS,
            value_columns: grid.columns - FIXED_COLUMNS,
            cost_label_columns: COST_LABEL_COLUMNS.min(grid.columns - COST_FIXED_COLUMNS),
        }
    }

    pub const fn first_row(&self, selected: usize) -> usize {
        (selected + 1).saturating_sub(self.rows)
    }

    pub const fn cost_line(&self) -> usize {
        SETTINGS_LINE + self.rows
    }

    pub const fn note_line(&self) -> usize {
        self.cost_line() + 1 + COST_LINES
    }

    pub const fn hint_line(&self) -> usize {
        self.note_line() + NOTE_LINES
    }
}
