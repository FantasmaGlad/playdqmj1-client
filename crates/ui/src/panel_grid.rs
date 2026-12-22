use crate::painter::{GLYPH_ADVANCE, LINE_ADVANCE, Rect, pixels};

pub const ROWS_PER_SCALE: u32 = 540;
const PADDING: i32 = 10;
const LEAST_LEFT_PADDING: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSize {
    pub min_columns: usize,
    pub columns: usize,
    pub max_columns: usize,
    pub lines: usize,
    pub rows_per_scale: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelGrid {
    pub scale: i32,
    pub panel: Rect,
    pub columns: usize,
    padding: (i32, i32),
    line_advance: i32,
}

impl PanelGrid {
    pub fn centered(surface: (u32, u32), size: GridSize) -> Self {
        let (surface_width, surface_height) = (pixels(surface.0), pixels(surface.1));
        let (text_width, lines) = (pixels(size.columns) * GLYPH_ADVANCE, pixels(size.lines));
        let scale = pixels(surface.1 / size.rows_per_scale)
            .min(surface_height / (lines * LINE_ADVANCE + PADDING * 2))
            .min(surface_width / (text_width + PADDING * 2))
            .max(1);
        let (room_width, room_height) = (surface_width / scale, surface_height / scale);
        let left = ((room_width - text_width) / 2).clamp(LEAST_LEFT_PADDING, PADDING);
        let columns = usize::try_from((room_width - left * 2) / GLYPH_ADVANCE)
            .unwrap_or(0)
            .clamp(size.min_columns, size.max_columns);
        let line_advance = (room_height / lines).clamp(GLYPH_ADVANCE, LINE_ADVANCE);
        let top = ((room_height - lines * line_advance) / 2).clamp(0, PADDING);
        let width = (pixels(columns) * GLYPH_ADVANCE + left * 2) * scale;
        let height = (lines * line_advance + top * 2) * scale;
        Self {
            scale,
            panel: Rect {
                x: ((surface_width - width) / 2).max(0),
                y: ((surface_height - height) / 2).max(0),
                width,
                height,
            },
            columns,
            padding: (left, top),
            line_advance,
        }
    }

    pub fn cell(&self, line: usize, column: usize) -> (i32, i32) {
        let (left, top) = self.padding;
        (
            self.panel.x + (left + pixels(column) * GLYPH_ADVANCE) * self.scale,
            self.panel.y + (top + pixels(line) * self.line_advance) * self.scale,
        )
    }
}
