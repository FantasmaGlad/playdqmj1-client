use crate::painter::{GLYPH_ADVANCE, Rect, pixels};
use crate::panel_grid::{GridSize, PanelGrid, ROWS_PER_SCALE, Targets};

pub const MARKER_COLUMNS: usize = 2;
pub const LABEL_COLUMNS: usize = 8;
pub const ARROW_COLUMNS: usize = 2;
pub const CPU_COLUMNS: usize = 7;
pub const GPU_COLUMNS: usize = 8;
pub const PICTURE_COLUMNS: usize = "  3840x2160x4 to 1920x1080".len();
pub const MIN_COLUMNS: usize = COST_FIXED_COLUMNS + SHORT_LABEL_COLUMNS;

pub const TITLE: &str = "Settings";
pub const TITLE_LINE: usize = 0;
pub const SETTINGS_LINE: usize = 1;
pub const ROW_COUNT: usize = 10;
pub const FEWEST_ROWS: usize = 9;
pub const COST_LINES: usize = 4;
const LINES_BELOW_ROWS: usize = 1 + COST_LINES + NOTE_LINES + HINT_LINES;
const NOTE_LINES: usize = 3;
const HINT_LINES: usize = 2;
const STEP_LINES: usize = 3;
pub const STEPS: usize = 4;
pub const LEAST_TARGET: i32 = 24;
const LARGEST_DPI_SCALE: f32 = 8.0;
const FEWEST_AIMED_ROWS: usize = 3;
pub const SCROLL_COLUMNS: usize = "[^] 2-10 of 10 [v]".len();
const _: () = assert!(TITLE.len() + SCROLL_COLUMNS <= MIN_COLUMNS);
const NARROWEST_ZONE: i32 = SCROLL_COLUMNS.cast_signed() as i32 * GLYPH_ADVANCE / 2;
const PREVIOUS_COLUMN: usize = MARKER_COLUMNS + LABEL_COLUMNS - 1;
const PREVIOUS_COLUMNS: usize = 1 + ARROW_COLUMNS;

const FIXED_COLUMNS: usize = MARKER_COLUMNS + LABEL_COLUMNS + ARROW_COLUMNS * 2;
const COST_FIXED_COLUMNS: usize = MARKER_COLUMNS + CPU_COLUMNS + GPU_COLUMNS;
const SHORT_LABEL_COLUMNS: usize = "Split Screen".len();
const COST_LABEL_COLUMNS: usize = "Classic DS 256x192 ".len();
const MAX_VALUE_COLUMNS: usize = 48;

pub fn least_target(dpi_scale: f32) -> i32 {
    let scale = if dpi_scale.is_finite() {
        dpi_scale.clamp(1.0, LARGEST_DPI_SCALE)
    } else {
        1.0
    };
    (LEAST_TARGET as f32 * scale).ceil() as i32
}

fn size_of_rows(rows: usize, height: u32, least_scale: i32) -> GridSize {
    GridSize {
        min_columns: MIN_COLUMNS,
        columns: COST_FIXED_COLUMNS + COST_LABEL_COLUMNS,
        max_columns: FIXED_COLUMNS + MAX_VALUE_COLUMNS,
        lines: SETTINGS_LINE + rows + LINES_BELOW_ROWS,
        rows_per_scale: (height / least_scale.unsigned_abs()).clamp(1, ROWS_PER_SCALE),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Heights {
    title: i32,
    rows: usize,
    row: i32,
    option: i32,
    hint: i32,
}

impl Heights {
    fn whole(target: i32) -> Self {
        Self {
            title: 0,
            rows: ROW_COUNT,
            row: target,
            option: target,
            hint: part_of(target, HINT_LINES),
        }
    }

    fn dense(target: i32, rows: usize) -> Self {
        Self {
            title: if rows < ROW_COUNT { target } else { 0 },
            rows,
            option: part_of(target, STEP_LINES),
            ..Self::whole(target)
        }
    }

    fn aimed(target: i32) -> impl Iterator<Item = Self> {
        let dense = (FEWEST_AIMED_ROWS..=ROW_COUNT).rev();
        let dense = dense.map(move |rows| Self::dense(target, rows));
        [Self::whole(target)].into_iter().chain(dense)
    }

    fn unaimed(height: i32) -> Self {
        let whole = Self::whole(0);
        let rows = if whole.least() <= height {
            ROW_COUNT
        } else {
            FEWEST_ROWS
        };
        Self { rows, ..whole }
    }

    fn targets(self) -> [Targets; 4] {
        let targets = |lines, least| Targets { lines, least };
        [
            targets(1, self.title),
            targets(self.rows, self.row),
            targets(COST_LINES, self.option),
            targets(HINT_LINES, self.hint),
        ]
    }

    fn least(self) -> i32 {
        let plain = LINES_BELOW_ROWS - COST_LINES - HINT_LINES;
        let targets = self.targets();
        let targets = targets.map(|t| pixels(t.lines) * t.least.max(GLYPH_ADVANCE));
        pixels(plain) * GLYPH_ADVANCE + targets.into_iter().sum::<i32>()
    }
}

fn part_of(target: i32, lines: usize) -> i32 {
    let lines = pixels(lines);
    (target + lines - 1) / lines
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuLayout {
    pub grid: PanelGrid,
    pub rows: usize,
    pub value_columns: usize,
    pub cost_label_columns: usize,
    pub shows_pictures: bool,
    target: i32,
    heights: Heights,
}

impl MenuLayout {
    pub fn for_surface(size: (u32, u32)) -> Self {
        Self::with_targets(size, LEAST_TARGET)
    }

    pub fn with_targets(size: (u32, u32), target: i32) -> Self {
        let height = pixels(size.1);
        let least_scale = (target + NARROWEST_ZONE - 1) / NARROWEST_ZONE;
        let grid_of = |heights: Heights| {
            let grid = size_of_rows(heights.rows, size.1, least_scale.max(1));
            PanelGrid::with_targets(size, grid, heights.targets())
        };
        let aimed = || Heights::aimed(target).filter(|heights| heights.least() <= height);
        let wide = aimed().find(|heights| grid_of(*heights).scale >= least_scale);
        let heights = wide
            .or_else(|| aimed().next())
            .unwrap_or_else(|| Heights::unaimed(height));
        let rows = heights.rows;
        let grid = grid_of(heights);
        Self {
            grid,
            rows,
            shows_pictures: grid.columns
                >= COST_FIXED_COLUMNS + COST_LABEL_COLUMNS + PICTURE_COLUMNS,
            value_columns: grid.columns - FIXED_COLUMNS,
            cost_label_columns: COST_LABEL_COLUMNS.min(grid.columns - COST_FIXED_COLUMNS),
            target: heights.row,
            heights,
        }
    }

    pub const fn scroll_column(&self) -> usize {
        self.grid.columns - SCROLL_COLUMNS
    }

    pub fn scrolls(&self) -> Option<[Rect; 2]> {
        if self.rows == ROW_COUNT {
            return None;
        }
        let title = self.line(TITLE_LINE);
        let (left, _) = self.grid.cell(TITLE_LINE, self.scroll_column());
        let right = title.x + title.width;
        let middle = i32::midpoint(left, right);
        let part = |from, to| Rect {
            x: from,
            width: to - from,
            ..title
        };
        Some([part(left, middle), part(middle, right)])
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

    pub const fn step_line(&self) -> usize {
        self.note_line() - self.step_lines().div_ceil(2)
    }

    const fn step_lines(&self) -> usize {
        if self.picks_options() { 1 } else { STEP_LINES }
    }

    pub const fn picks_options(&self) -> bool {
        self.heights.option >= self.target
    }

    pub fn cell(&self, line: usize, column: usize) -> (i32, i32) {
        let (x, _) = self.grid.cell(line, column);
        let slot = self.line(line);
        (x, slot.y + (slot.height - self.grid.line_height()) / 2)
    }

    pub fn line(&self, line: usize) -> Rect {
        let (_, top) = self.grid.cell(line, 0);
        let plain = self.grid.line_height();
        let starts = [
            TITLE_LINE,
            SETTINGS_LINE,
            self.cost_line() + 1,
            self.hint_line(),
        ];
        let (mut y, mut height) = (top, plain);
        for (start, targets) in starts.into_iter().zip(self.heights.targets()) {
            let added = (targets.least - plain).max(0);
            let before = line.saturating_sub(start).min(targets.lines);
            y += pixels(before) * added;
            if line >= start && before < targets.lines {
                height += added;
            }
        }
        Rect {
            y,
            height,
            ..self.grid.panel
        }
    }

    fn lines(&self, first: usize, count: usize) -> Rect {
        let (top, bottom) = (self.line(first), self.line(first + count - 1));
        Rect {
            height: bottom.y + bottom.height - top.y,
            ..top
        }
    }

    pub fn closing(&self) -> Rect {
        self.lines(self.hint_line(), HINT_LINES)
    }

    pub fn steps(&self) -> [Rect; STEPS] {
        let count = self.step_lines();
        let whole = self.lines(self.note_line() - count, count);
        let edge = |index: usize| whole.width * pixels(index) / pixels(STEPS);
        core::array::from_fn(|index| Rect {
            x: whole.x + edge(index),
            width: edge(index + 1) - edge(index),
            ..whole
        })
    }

    pub fn row(&self, index: usize) -> Rect {
        self.line(SETTINGS_LINE + index)
    }

    pub fn row_parts(&self, index: usize) -> [Rect; 3] {
        let row = self.row(index);
        let (previous, _) = self.grid.cell(0, PREVIOUS_COLUMN);
        let width = pixels(PREVIOUS_COLUMNS) * GLYPH_ADVANCE * self.grid.scale;
        let next = previous + width.max(self.target);
        let part = |from: i32, to: i32| Rect {
            x: from,
            width: to - from,
            ..row
        };
        [
            part(row.x, previous),
            part(previous, next),
            part(next, row.x + row.width),
        ]
    }
}
