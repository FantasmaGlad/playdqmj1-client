use crate::font::GLYPH_SIZE;
use crate::painter::{LINE_ADVANCE, Rect, pixels};

pub const PADDING: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSize {
    pub min_columns: usize,
    pub max_columns: usize,
    pub lines: usize,
    pub rows_per_scale: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelGrid {
    pub scale: i32,
    pub panel: Rect,
    pub columns: usize,
}

impl PanelGrid {
    pub fn centered(surface: (u32, u32), size: GridSize) -> Self {
        let (surface_width, surface_height) = (pixels(surface.0), pixels(surface.1));
        let glyph = pixels(GLYPH_SIZE);
        let width_of = |columns: usize| pixels(columns) * glyph + PADDING * 2;
        let height = pixels(size.lines) * LINE_ADVANCE + PADDING * 2;
        let scale = (surface_height / size.rows_per_scale)
            .min(surface_height / height)
            .min(surface_width / width_of(size.min_columns))
            .max(1);
        let columns = usize::try_from((surface_width / scale - PADDING * 2) / glyph)
            .unwrap_or(0)
            .clamp(size.min_columns, size.max_columns);
        let (width, height) = (width_of(columns) * scale, height * scale);
        Self {
            scale,
            panel: Rect {
                x: ((surface_width - width) / 2).max(0),
                y: ((surface_height - height) / 2).max(0),
                width,
                height,
            },
            columns,
        }
    }

    pub fn cell(&self, line: usize, column: usize) -> (i32, i32) {
        (
            self.panel.x + (PADDING + pixels(column) * pixels(GLYPH_SIZE)) * self.scale,
            self.panel.y + (PADDING + pixels(line) * LINE_ADVANCE) * self.scale,
        )
    }
}
