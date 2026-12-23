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
pub struct Targets {
    pub lines: usize,
    pub least: i32,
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
        Self::with_targets(surface, size, [])
    }

    pub fn with_targets<const N: usize>(
        surface: (u32, u32),
        size: GridSize,
        targets: [Targets; N],
    ) -> Self {
        let (surface_width, surface_height) = (pixels(surface.0), pixels(surface.1));
        let text_width = pixels(size.columns) * GLYPH_ADVANCE;
        let text_height = |scale: i32, advance: i32| {
            let line = advance * scale;
            let added = targets.map(|t| pixels(t.lines) * (t.least - line).max(0));
            pixels(size.lines) * line + added.into_iter().sum::<i32>()
        };
        let most =
            pixels(surface.1 / size.rows_per_scale).min(surface_width / (text_width + PADDING * 2));
        let scale = (2..=most).rev().find(|scale| {
            text_height(*scale, LINE_ADVANCE) + PADDING * 2 * scale <= surface_height
        });
        let scale = scale.unwrap_or(1);
        let mut advances = (GLYPH_ADVANCE..=LINE_ADVANCE).rev();
        let line_advance = advances.find(|advance| text_height(scale, *advance) <= surface_height);
        let line_advance = line_advance.unwrap_or(GLYPH_ADVANCE);
        let height = text_height(scale, line_advance);
        let room_width = surface_width / scale;
        let left = ((room_width - text_width) / 2).clamp(LEAST_LEFT_PADDING, PADDING);
        let columns = usize::try_from((room_width - left * 2) / GLYPH_ADVANCE)
            .unwrap_or(0)
            .clamp(size.min_columns, size.max_columns);
        let top = ((surface_height - height) / scale / 2).clamp(0, PADDING);
        let width = (pixels(columns) * GLYPH_ADVANCE + left * 2) * scale;
        let height = height + top * 2 * scale;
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

    pub const fn line_height(&self) -> i32 {
        self.line_advance * self.scale
    }

    pub fn cell(&self, line: usize, column: usize) -> (i32, i32) {
        let (left, top) = self.padding;
        (
            self.panel.x + (left + pixels(column) * GLYPH_ADVANCE) * self.scale,
            self.panel.y + (top + pixels(line) * self.line_advance) * self.scale,
        )
    }
}
