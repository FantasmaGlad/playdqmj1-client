use playdqmj1_engine::diagnostics::{Bucket, HISTORY_SECONDS};

use crate::chart::axis::Axis;
use crate::painter::{GLYPH_ADVANCE, Painter, Rect, Rgba, pixels};
use crate::palette::{BASELINE, FILL_ALPHA, GRID, MUTED};

const DASH: i32 = 6;
const DASH_PERIOD: i32 = 10;
const LABEL_GAP: i32 = 4;
const OVER_LIMIT_WIDTH: i32 = 3;
pub const Y_LABEL_COLUMNS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    first: usize,
    top: i32,
    bottom: i32,
}

#[derive(Debug)]
pub struct Plot<'a> {
    pub painter: &'a mut Painter,
    pub area: Rect,
    pub axis: Axis,
}

impl Plot<'_> {
    pub fn grid(&mut self, tick_seconds: usize) {
        let area = self.area;
        let half_glyph = GLYPH_ADVANCE * self.painter.scale / 2;
        let label_width = pixels(Y_LABEL_COLUMNS) * self.painter.advance();
        let decimals = self.axis.decimals();
        for tick in self.axis.ticks() {
            let y = self.y(tick);
            let color = if tick > 0.0 { GRID } else { BASELINE };
            self.hairline(area.x, y, area.width, color);
            let left = area.x - LABEL_GAP * self.painter.scale - label_width;
            self.painter.print(
                (left, y - half_glyph),
                Y_LABEL_COLUMNS,
                MUTED,
                format_args!("{tick:>Y_LABEL_COLUMNS$.decimals$}"),
            );
        }
        for seconds in (0..=HISTORY_SECONDS as usize).step_by(tick_seconds) {
            let x = area.x + area.width - self.column_x(seconds, HISTORY_SECONDS as usize);
            self.painter.rect(
                Rect {
                    x: x.min(area.x + area.width - 1),
                    width: 1,
                    ..area
                },
                GRID,
            );
            self.time_label(x, seconds);
        }
    }

    fn time_label(&mut self, x: i32, seconds: usize) {
        let columns = if seconds == 0 {
            2
        } else if seconds < 10 {
            3
        } else {
            4
        };
        let sign = if seconds == 0 { "" } else { "-" };
        let width = pixels(columns) * self.painter.advance();
        let left = (x - width / 2).min(self.area.x + self.area.width - width);
        let y = self.area.y + self.area.height + LABEL_GAP * self.painter.scale;
        self.painter
            .print((left, y), columns, MUTED, format_args!("{sign}{seconds}s"));
    }

    pub fn reference(&mut self, value: f32) {
        if value > self.axis.top {
            return;
        }
        let (area, scale) = (self.area, self.painter.scale);
        let y = self.y(value);
        let mut x = 0;
        while x < area.width {
            let width = (DASH * scale).min(area.width - x);
            self.painter.rect(
                Rect {
                    x: area.x + x,
                    y,
                    width,
                    height: scale,
                },
                MUTED,
            );
            x += DASH_PERIOD * scale;
        }
    }

    pub fn fill(&mut self, columns: &[Bucket], value: impl Fn(&Bucket) -> f32, color: Rgba) {
        let [red, green, blue, _] = color;
        let bottom = self.area.y + self.area.height;
        let mut runs = Runs::new(self, columns.len(), [red, green, blue, FILL_ALPHA]);
        for (index, bucket) in columns.iter().enumerate() {
            let top = (bucket.count > 0).then(|| runs.plot.y(value(bucket)));
            runs.extend(index, top.map(|top| (top, bottom)));
        }
        runs.finish();
    }

    pub fn line(
        &mut self,
        columns: &[Bucket],
        value: impl Fn(&Bucket) -> f32,
        over: impl Fn(usize, f32) -> bool,
        color: Rgba,
    ) {
        let thin = self.painter.scale + 1;
        let bottom = self.area.y + self.area.height;
        let mut previous: Option<i32> = None;
        let mut runs = Runs::new(self, columns.len(), color);
        for (index, bucket) in columns.iter().enumerate() {
            let level = (bucket.count > 0).then(|| value(bucket));
            let y = level.map(|level| runs.plot.y(level));
            let marked = level.is_some_and(|level| over(index, level));
            let thickness = if marked {
                thin * OVER_LIMIT_WIDTH
            } else {
                thin
            };
            let stroke = y.map(|y| {
                let from = previous.unwrap_or(y);
                let below = (y + thickness).max(from + thin);
                (y.min(from), below.min(bottom))
            });
            runs.extend(index, stroke);
            previous = y;
        }
        runs.finish();
    }

    fn y(&self, value: f32) -> i32 {
        let height = self.area.height - self.painter.scale - 1;
        let share = (value / self.axis.top).clamp(0.0, 1.0);
        self.area.y + height - (share * height as f32 + 0.5) as i32
    }

    fn column_x(&self, column: usize, count: usize) -> i32 {
        pixels(column) * self.area.width / pixels(count.max(1))
    }

    fn hairline(&mut self, x: i32, y: i32, width: i32, color: Rgba) {
        self.painter.rect(
            Rect {
                x,
                y,
                width,
                height: 1,
            },
            color,
        );
    }
}

struct Runs<'a, 'b> {
    plot: &'a mut Plot<'b>,
    count: usize,
    color: Rgba,
    run: Option<Run>,
    end: usize,
}

impl<'a, 'b> Runs<'a, 'b> {
    const fn new(plot: &'a mut Plot<'b>, count: usize, color: Rgba) -> Self {
        Self {
            plot,
            count,
            color,
            run: None,
            end: 0,
        }
    }

    fn extend(&mut self, index: usize, span: Option<(i32, i32)>) {
        let same = self
            .run
            .zip(span)
            .is_some_and(|(run, span)| (run.top, run.bottom) == span);
        if !same {
            self.flush(index);
            self.run = span.map(|(top, bottom)| Run {
                first: index,
                top,
                bottom,
            });
        }
        self.end = index + 1;
    }

    fn flush(&mut self, end: usize) {
        let Some(run) = self.run.take() else {
            return;
        };
        let left = self.plot.column_x(run.first, self.count);
        let right = self.plot.column_x(end, self.count);
        self.plot.painter.rect(
            Rect {
                x: self.plot.area.x + left,
                y: run.top,
                width: right - left,
                height: run.bottom - run.top,
            },
            self.color,
        );
    }

    fn finish(mut self) {
        self.flush(self.end);
    }
}
