use crate::panel_grid::{GridSize, PanelGrid};

pub const MARKER_COLUMNS: usize = 2;
pub const LABEL_COLUMNS: usize = 8;
pub const ARROW_COLUMNS: usize = 2;
pub const COST_LABEL_COLUMNS: usize = 19;
pub const COST_COLUMNS: usize = 8;

pub const TITLE_LINE: usize = 0;
pub const SETTINGS_LINE: usize = 2;
pub const SETTINGS_LINES: usize = 6;
pub const COST_LINE: usize = SETTINGS_LINE + SETTINGS_LINES + 1;
pub const COST_LINES: usize = 4;
pub const NOTE_LINE: usize = COST_LINE + 1 + COST_LINES;
pub const HINT_LINE: usize = NOTE_LINE + 3;
pub const LINES: usize = HINT_LINE + 2;

const FIXED_COLUMNS: usize = MARKER_COLUMNS + LABEL_COLUMNS + ARROW_COLUMNS * 2;
const COST_TABLE_COLUMNS: usize = MARKER_COLUMNS + COST_LABEL_COLUMNS + COST_COLUMNS * 2;
const MIN_VALUE_COLUMNS: usize = COST_TABLE_COLUMNS - FIXED_COLUMNS;
const MAX_VALUE_COLUMNS: usize = 44;
const SIZE: GridSize = GridSize {
    min_columns: FIXED_COLUMNS + MIN_VALUE_COLUMNS,
    max_columns: FIXED_COLUMNS + MAX_VALUE_COLUMNS,
    lines: LINES,
    rows_per_scale: 540,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuLayout {
    pub grid: PanelGrid,
    pub value_columns: usize,
}

impl MenuLayout {
    pub fn for_surface(size: (u32, u32)) -> Self {
        let grid = PanelGrid::centered(size, SIZE);
        Self {
            grid,
            value_columns: grid.columns - FIXED_COLUMNS,
        }
    }
}
