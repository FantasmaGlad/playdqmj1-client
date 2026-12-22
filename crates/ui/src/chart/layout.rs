use core::ops::Range;

use playdqmj1_engine::diagnostics::HISTORY_BUCKETS;

use crate::chart::plot::Y_LABEL_COLUMNS;
use crate::chart::{CHARTS, Chart};
use crate::painter::{GLYPH_ADVANCE, LINE_ADVANCE, Rect, pixels};

const MARGIN: i32 = 6;
const GUTTER: i32 = Y_LABEL_COLUMNS.cast_signed() as i32 * GLYPH_ADVANCE + 4;
const TIME_LABELS: i32 = LINE_ADVANCE + 4;
const WIDE_PLOT_HEIGHT: i32 = 96;
const SMALL_PLOT_HEIGHT: i32 = 48;
const ROWS: [Range<usize>; 3] = [0..1, 1..3, 3..5];
const LEGEND_LINES: usize = 2;
const PANEL_WIDTH: i32 = HISTORY_BUCKETS.cast_signed() as i32 + GUTTER + MARGIN * 2;
const NARROW_WIDTH: i32 = 480;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChartArea {
    pub frame: Rect,
    pub text: (i32, i32),
    pub plot: Rect,
    pub legend_lines: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartsLayout {
    pub scale: i32,
    pub width: i32,
    pub top: i32,
    pub charts: [ChartArea; CHARTS.len()],
}

impl ChartsLayout {
    pub fn for_surface(size: (u32, u32), scale: i32) -> Self {
        let (surface_width, surface_height) = (pixels(size.0), pixels(size.1));
        let width = (PANEL_WIDTH * scale).min(surface_width);
        let narrow = width / scale < NARROW_WIDTH;
        let rows = ROWS.map(|row| {
            let lines = legend_lines(&CHARTS[row.clone()], narrow);
            let plot = if row.len() == 1 {
                WIDE_PLOT_HEIGHT
            } else {
                SMALL_PLOT_HEIGHT
            };
            (row, lines, height_of(plot, lines) * scale)
        });
        let height: i32 = rows.iter().map(|(.., height)| height).sum();
        let top = (surface_height - height).max(0);
        let mut charts = [ChartArea::default(); CHARTS.len()];
        let mut y = top;
        for (row, lines, height) in rows {
            let width = width / pixels(row.len());
            for (column, chart) in charts[row].iter_mut().enumerate() {
                let frame = Rect {
                    x: pixels(column) * width,
                    y,
                    width,
                    height,
                };
                *chart = area(frame, lines, scale);
            }
            y += height;
        }
        Self {
            scale,
            width,
            top,
            charts,
        }
    }
}

fn legend_lines(row: &[Chart], narrow: bool) -> usize {
    let series = row.iter().map(|chart| chart.series.len()).max();
    let lines = series.unwrap_or_default();
    if narrow {
        lines
    } else {
        lines.min(LEGEND_LINES)
    }
}

fn height_of(plot: i32, legend_lines: usize) -> i32 {
    MARGIN + text_height(legend_lines) + plot + TIME_LABELS
}

fn text_height(legend_lines: usize) -> i32 {
    LINE_ADVANCE * (pixels(legend_lines) + 1) + 4
}

fn area(frame: Rect, legend_lines: usize, scale: i32) -> ChartArea {
    let top = frame.y + (MARGIN + text_height(legend_lines)) * scale;
    let left = frame.x + (MARGIN + GUTTER) * scale;
    ChartArea {
        frame,
        text: (frame.x + MARGIN * scale, frame.y + MARGIN * scale),
        plot: Rect {
            x: left,
            y: top,
            width: (frame.x + frame.width - MARGIN * scale - left).max(1),
            height: frame.y + frame.height - TIME_LABELS * scale - top,
        },
        legend_lines,
    }
}
