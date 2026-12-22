use crate::panel_grid::{GridSize, PanelGrid, ROWS_PER_SCALE};

pub const MARKER_COLUMNS: usize = 2;
pub const LABEL_COLUMNS: usize = 8;
pub const ARROW_COLUMNS: usize = 2;
pub const CPU_COLUMNS: usize = 7;
pub const GPU_COLUMNS: usize = 8;
pub const PICTURE_COLUMNS: usize = "  3840x2160x4 to 1920x1080".len();
pub const MIN_COLUMNS: usize = COST_FIXED_COLUMNS + SHORT_LABEL_COLUMNS;

pub const TITLE_LINE: usize = 0;
pub const SETTINGS_LINE: usize = 2;
pub const SETTINGS_LINES: usize = 7;
pub const COST_LINE: usize = SETTINGS_LINE + SETTINGS_LINES + 1;
pub const COST_LINES: usize = 4;
pub const NOTE_LINE: usize = COST_LINE + 1 + COST_LINES;
pub const HINT_LINE: usize = NOTE_LINE + 3;
pub const LINES: usize = HINT_LINE + 2;

const FIXED_COLUMNS: usize = MARKER_COLUMNS + LABEL_COLUMNS + ARROW_COLUMNS * 2;
const COST_FIXED_COLUMNS: usize = MARKER_COLUMNS + CPU_COLUMNS + GPU_COLUMNS;
const SHORT_LABEL_COLUMNS: usize = "Split Screen".len();
const COST_LABEL_COLUMNS: usize = "Classic DS 256x192 ".len();
const MAX_VALUE_COLUMNS: usize = 48;
const SIZE: GridSize = GridSize {
    min_columns: MIN_COLUMNS,
    columns: COST_FIXED_COLUMNS + COST_LABEL_COLUMNS,
    max_columns: FIXED_COLUMNS + MAX_VALUE_COLUMNS,
    lines: LINES,
    rows_per_scale: ROWS_PER_SCALE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuLayout {
    pub grid: PanelGrid,
    pub value_columns: usize,
    pub cost_label_columns: usize,
    pub shows_pictures: bool,
}

impl MenuLayout {
    pub fn for_surface(size: (u32, u32)) -> Self {
        let grid = PanelGrid::centered(size, SIZE);
        Self {
            grid,
            shows_pictures: grid.columns
                >= COST_FIXED_COLUMNS + COST_LABEL_COLUMNS + PICTURE_COLUMNS,
            value_columns: grid.columns - FIXED_COLUMNS,
            cost_label_columns: COST_LABEL_COLUMNS.min(grid.columns - COST_FIXED_COLUMNS),
        }
    }
}
