use core::ops::Range;

use playdqmj1_engine::diagnostics::HISTORY_BUCKETS;

use crate::chart::plot::Y_LABEL_COLUMNS;
use crate::chart::{CHARTS, Chart};
use crate::painter::{GLYPH_ADVANCE, LINE_ADVANCE, Rect, pixels};

const MARGIN: i32 = 6;
const GUTTER: i32 = Y_LABEL_COLUMNS.cast_signed() as i32 * GLYPH_ADVANCE + 4;
const TIME_LABELS: i32 = LINE_ADVANCE + 4;
const LEAST_CHART_WIDTH: i32 = 224;
const TEXT_LINES: i32 = 31;

type Row = (Range<usize>, i32);

const ARRANGEMENTS: [&[Row]; 5] = [
    &[(0..1, 96), (1..3, 48), (3..5, 48)],
    &[(0..1, 96), (1..5, 48)],
    &[(0..1, 72), (1..5, 38)],
    &[(0..1, 96), (1..3, 48)],
    &[(0..1, 96)],
];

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
    charts: [ChartArea; CHARTS.len()],
    shown: usize,
}

#[derive(Debug, Clone, Copy)]
struct Space {
    scale: i32,
    width: i32,
    surface: (i32, i32),
}

#[derive(Debug)]
struct PlacedRow {
    charts: Range<usize>,
    legend_lines: usize,
    width: i32,
    height: i32,
}

impl Space {
    fn text_height(self) -> i32 {
        let lines = TEXT_LINES * PANEL_WIDTH * self.scale / self.width.max(1);
        (lines * LINE_ADVANCE + MARGIN * 2) * self.scale
    }

    fn row(self, (charts, plot): &Row) -> PlacedRow {
        let count = pixels(charts.len());
        let whole = (self.width * count / 2).clamp(self.width, self.surface.0);
        let narrow = self.width / self.scale < NARROW_WIDTH;
        let legend_lines = legend_lines(&CHARTS[charts.clone()], narrow);
        PlacedRow {
            charts: charts.clone(),
            legend_lines,
            width: whole / count,
            height: height_of(*plot, legend_lines) * self.scale,
        }
    }

    fn rows(self) -> Vec<PlacedRow> {
        let least_width = LEAST_CHART_WIDTH * self.scale;
        let room = self.surface.1 - self.text_height();
        let arrangements = ARRANGEMENTS.into_iter().map(|rows| {
            let rows = rows.iter().map(|row| self.row(row));
            rows.collect::<Vec<PlacedRow>>()
        });
        let mut fitting = arrangements.filter(|rows| {
            let height: i32 = rows.iter().map(|row| row.height).sum();
            height <= room && rows.iter().all(|row| row.width >= least_width)
        });
        fitting.next().unwrap_or_default()
    }
}

impl ChartsLayout {
    pub fn for_surface(size: (u32, u32), scale: i32) -> Self {
        let surface = (pixels(size.0), pixels(size.1));
        let space = Space {
            scale,
            width: (PANEL_WIDTH * scale).min(surface.0),
            surface,
        };
        let rows = space.rows();
        let height: i32 = rows.iter().map(|row| row.height).sum();
        let top = surface.1 - height;
        let shown = rows.last().map_or(0, |row| row.charts.end);
        let mut charts = [ChartArea::default(); CHARTS.len()];
        let mut y = top;
        for row in rows {
            for (column, chart) in charts[row.charts].iter_mut().enumerate() {
                let frame = Rect {
                    x: pixels(column) * row.width,
                    y,
                    width: row.width,
                    height: row.height,
                };
                *chart = area(frame, row.legend_lines, scale);
            }
            y += row.height;
        }
        Self {
            scale,
            width: space.width,
            top,
            charts,
            shown,
        }
    }

    pub fn charts(&self) -> &[ChartArea] {
        &self.charts[..self.shown]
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
