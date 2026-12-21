use crate::font::GLYPH_SIZE;
use crate::painter::{LINE_ADVANCE, Rect, pixels};

pub const PADDING: i32 = 10;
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
const SCALE_ROWS: i32 = 540;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuLayout {
    pub scale: i32,
    pub panel: Rect,
    pub value_columns: usize,
}

impl MenuLayout {
    pub fn for_surface(size: (u32, u32)) -> Self {
        let (surface_width, surface_height) = (pixels(size.0), pixels(size.1));
        let glyph = pixels(GLYPH_SIZE);
        let width_of = |columns: usize| pixels(columns) * glyph + PADDING * 2;
        let height = pixels(LINES) * LINE_ADVANCE + PADDING * 2;
        let scale = (surface_height / SCALE_ROWS)
            .min(surface_height / height)
            .min(surface_width / width_of(FIXED_COLUMNS + MIN_VALUE_COLUMNS))
            .max(1);
        let columns = (surface_width / scale - PADDING * 2) / glyph;
        let value_columns = usize::try_from(columns)
            .unwrap_or(0)
            .saturating_sub(FIXED_COLUMNS)
            .clamp(MIN_VALUE_COLUMNS, MAX_VALUE_COLUMNS);
        let (width, height) = (
            width_of(FIXED_COLUMNS + value_columns) * scale,
            height * scale,
        );
        Self {
            scale,
            panel: Rect {
                x: ((surface_width - width) / 2).max(0),
                y: ((surface_height - height) / 2).max(0),
                width,
                height,
            },
            value_columns,
        }
    }

    pub const fn columns(&self) -> usize {
        FIXED_COLUMNS + self.value_columns
    }

    pub fn cell(&self, line: usize, column: usize) -> (i32, i32) {
        (
            self.panel.x + (PADDING + pixels(column) * pixels(GLYPH_SIZE)) * self.scale,
            self.panel.y + (PADDING + pixels(line) * LINE_ADVANCE) * self.scale,
        )
    }
}
