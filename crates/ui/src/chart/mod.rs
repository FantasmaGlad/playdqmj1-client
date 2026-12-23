pub mod axis;
pub mod layout;
pub mod plot;
pub mod reference;

use core::fmt;

use playdqmj1_engine::diagnostics::{Bucket, HISTORY_BUCKETS, History, Metric, Words, cause};

use crate::chart::axis::{Axis, AxisScale};
use crate::chart::layout::{ChartArea, ChartsLayout};
use crate::chart::plot::Plot;
use crate::chart::reference::FrameReference;
use crate::figures::Rounded;
use crate::painter::{Painter, Rect, Rgba, columns_of, pixels};
use crate::palette::{MUTED, PANEL, SERIES, TEXT};

pub const CPU_BUDGET_MS: f32 = 4.0;
const WIDE_TICK_SECONDS: usize = 2;
const SMALL_TICK_SECONDS: usize = 5;
const WIDE_PLOT: i32 = 400;
const SWATCH: i32 = 6;
const MAX_SERIES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Peak,
    Total,
}

#[derive(Debug, Clone, Copy)]
struct Series {
    metric: Metric,
    label: &'static str,
    color: Rgba,
    level: Level,
}

const OVER_LIMIT_KEY: &str = "  thick: over the limit";

#[derive(Debug, Clone, Copy)]
pub struct Chart {
    title: &'static str,
    floor: f32,
    series: &'static [Series],
}

impl Chart {
    fn has_frame_times(&self) -> bool {
        self.series[0].metric == Metric::FramePeriod
    }

    fn references<'a>(
        &self,
        period: Option<FrameReference>,
        missed: &'a [Bucket],
    ) -> References<'a> {
        if !self.has_frame_times() {
            return References::default();
        }
        References {
            budget_ms: Some(CPU_BUDGET_MS),
            period,
            missed,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct References<'a> {
    budget_ms: Option<f32>,
    period: Option<FrameReference>,
    missed: &'a [Bucket],
}

impl References<'_> {
    fn named(self) -> impl Iterator<Item = (&'static str, f32)> {
        let budget = self.budget_ms.map(|ms| ("budget", ms));
        let period = self.period.map(|period| (period.name, period.ms));
        [budget, period].into_iter().flatten()
    }

    fn is_over(self, metric: Metric, column: usize, level: f32) -> bool {
        let limit = match metric {
            Metric::Cpu | Metric::Gpu => self.budget_ms,
            Metric::FramePeriod => self.period.map(FrameReference::limit_ms),
            _ => None,
        };
        limit.is_some_and(|limit| level > limit)
            || metric == Metric::FramePeriod && self.has_missed_refresh(column)
    }

    fn has_missed_refresh(self, column: usize) -> bool {
        self.missed
            .get(column)
            .is_some_and(|column| column.sum > 0.0)
    }
}

const fn peak(metric: Metric, label: &'static str, color: Rgba) -> Series {
    Series {
        metric,
        label,
        color,
        level: Level::Peak,
    }
}

const DROPPED: Series = Series {
    metric: Metric::DroppedFrames,
    label: "Dropped",
    color: SERIES[0],
    level: Level::Total,
};

pub const CHARTS: [Chart; 5] = [
    Chart {
        title: "Frame time (ms)",
        floor: CPU_BUDGET_MS + 1.0,
        series: &[
            peak(Metric::FramePeriod, "Frame", SERIES[0]),
            peak(Metric::Cpu, "CPU", SERIES[1]),
            peak(Metric::Gpu, "GPU", SERIES[2]),
        ],
    },
    Chart {
        title: "Audio DSP load (%)",
        floor: 5.0,
        series: &[peak(Metric::AudioLoad, "Load", SERIES[0])],
    },
    Chart {
        title: "Audio rate (kbit/s)",
        floor: 100.0,
        series: &[peak(Metric::AudioRate, "Rate", SERIES[0])],
    },
    Chart {
        title: "Memory (MiB)",
        floor: 1.0,
        series: &[
            peak(Metric::ModuleMemory, "Module", SERIES[0]),
            peak(Metric::GpuMemory, "GPU", SERIES[2]),
        ],
    },
    Chart {
        title: "DS frames dropped (frames)",
        floor: 5.0,
        series: &[DROPPED],
    },
];

#[derive(Debug, Clone, Default)]
pub struct Charts {
    scales: [AxisScale; CHARTS.len()],
    columns: Vec<Bucket>,
    missed: Vec<Bucket>,
}

impl Charts {
    pub fn draw(
        &mut self,
        painter: &mut Painter,
        history: &History,
        period: Option<FrameReference>,
        layout: &ChartsLayout,
    ) {
        painter.scale = layout.scale;
        for (index, (chart, area)) in CHARTS.iter().zip(layout.charts()).enumerate() {
            let area = *area;
            let shown = usize::try_from(area.plot.width / layout.scale).unwrap_or(0);
            let group = HISTORY_BUCKETS.div_ceil(shown.max(1));
            self.columns.clear();
            let mut totals = [Bucket::default(); MAX_SERIES];
            for (series, total) in chart.series.iter().zip(&mut totals) {
                *total = history.columns(series.metric, group, &mut self.columns);
            }
            if chart.has_frame_times() {
                self.missed.clear();
                history.columns(Metric::MissedRefreshes, group, &mut self.missed);
            }
            let count = self.columns.len() / chart.series.len();
            let highest = chart
                .series
                .iter()
                .zip(self.columns.chunks(count))
                .flat_map(|(series, columns)| columns.iter().map(|b| series.level.of(b)))
                .fold(chart.floor, f32::max);
            let axis = self.scales[index].follow(highest, history.head());
            let mut view = ChartView {
                chart,
                painter,
                history,
                totals,
                area,
                axis,
            };
            let references = chart.references(period, &self.missed);
            view.header(references);
            view.plot(&self.columns, count, references);
        }
    }
}

impl Level {
    const fn of(self, bucket: &Bucket) -> f32 {
        match self {
            Self::Peak => bucket.max,
            Self::Total => bucket.sum,
        }
    }

    fn center(self, bucket: &Bucket) -> f32 {
        match self {
            Self::Peak => bucket.mean().unwrap_or(0.0),
            Self::Total => bucket.sum,
        }
    }
}

struct ChartView<'a> {
    chart: &'a Chart,
    painter: &'a mut Painter,
    history: &'a History,
    totals: [Bucket; MAX_SERIES],
    area: ChartArea,
    axis: Axis,
}

impl ChartView<'_> {
    fn header(&mut self, references: References<'_>) {
        self.painter.rect(self.area.frame, PANEL);
        let (left, top) = self.area.text;
        let advance = self.painter.advance();
        let right = self.area.frame.x + self.area.frame.width;
        let columns_from = |x: i32| usize::try_from((right - x) / advance).unwrap_or(0);
        let title = format_args!("{}", self.chart.title);
        let mut x = left;
        x += pixels(self.painter.print((x, top), columns_from(x), TEXT, title)) * advance;
        for (name, value) in references.named() {
            let text = format_args!("  -- {name} {}", Rounded(value));
            x += pixels(self.painter.print((x, top), columns_from(x), MUTED, text)) * advance;
        }
        if references.budget_ms.is_some() && columns_from(x) > OVER_LIMIT_KEY.len() {
            let text = format_args!("{OVER_LIMIT_KEY}");
            self.painter.print((x, top), columns_from(x), MUTED, text);
        }
        self.legends(columns_from);
    }

    fn legends(&mut self, columns_from: impl Fn(i32) -> usize) {
        let (left, top) = self.area.text;
        let (advance, line_height) = (self.painter.advance(), self.painter.line_height());
        let (mut x, mut line) = (left, 1);
        for (series, total) in self.chart.series.iter().zip(self.totals) {
            let legend = self.legend(series, total);
            let columns = columns_of(format_args!("{legend}"));
            if x > left && line < self.area.legend_lines && columns > columns_from(x + advance) {
                (x, line) = (left, line + 1);
            }
            let y = top + pixels(line) * line_height;
            let size = SWATCH * self.painter.scale;
            let swatch = Rect {
                x,
                y: y + self.painter.scale,
                width: size,
                height: size,
            };
            self.painter.rect(swatch, series.color);
            x += advance;
            let text = format_args!("{legend}");
            self.painter.print((x, y), columns_from(x), TEXT, text);
            x += pixels(columns + 1) * advance;
        }
    }

    fn cause(&self, metric: Metric) -> &'static str {
        self.history.cause(metric).unwrap_or(cause::NOT_REPORTED)
    }

    fn is_unavailable(&self) -> bool {
        self.totals.iter().all(|total| total.count == 0)
    }

    fn legend(&self, series: &Series, total: Bucket) -> Legend {
        let named = !self.is_unavailable();
        Legend {
            label: series.label,
            level: series.level,
            total,
            cause: named.then(|| self.cause(series.metric)),
        }
    }

    fn plot(&mut self, columns: &[Bucket], count: usize, references: References<'_>) {
        let metric = self.chart.series[0].metric;
        let missing = self.is_unavailable().then(|| self.cause(metric));
        let area = self.area.plot;
        let mut plot = Plot {
            painter: self.painter,
            area,
            axis: self.axis,
        };
        let wide = area.width / plot.painter.scale >= WIDE_PLOT;
        plot.grid(if wide {
            WIDE_TICK_SECONDS
        } else {
            SMALL_TICK_SECONDS
        });
        if let Some(cause) = missing {
            unavailable(plot.painter, area, cause);
            return;
        }
        let drawn = || self.chart.series.iter().zip(columns.chunks(count));
        for (series, columns) in drawn() {
            plot.fill(columns, |b| series.level.center(b), series.color);
        }
        for (_, value) in references.named() {
            plot.reference(value);
        }
        for (series, columns) in drawn() {
            let over = |column, level| references.is_over(series.metric, column, level);
            plot.line(columns, |b| series.level.of(b), over, series.color);
        }
    }
}

struct Legend {
    label: &'static str,
    level: Level,
    total: Bucket,
    cause: Option<&'static str>,
}

impl fmt::Display for Legend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { label, total, .. } = self;
        let highest = Rounded(total.max);
        match (total.mean(), self.level, self.cause) {
            (Some(mean), Level::Peak, _) => {
                write!(f, "{label} {} max {highest}", Rounded(mean))
            }
            (Some(_), Level::Total, _) => {
                write!(f, "{label} {} worst frame {highest}", Rounded(total.sum))
            }
            (None, _, Some(cause)) => write!(f, "{label} n/a ({})", Words(cause)),
            (None, _, None) => write!(f, "{label} n/a"),
        }
    }
}

fn unavailable(painter: &mut Painter, area: Rect, cause: &str) {
    let columns = usize::try_from(area.width / painter.advance()).unwrap_or(0);
    let (mut column, mut line) = (0, 0);
    let left = area.x + painter.scale * SWATCH;
    let top = area.y + area.height / 3;
    for word in ["n/a:"].into_iter().chain(cause.split('_')) {
        let length = word.chars().count();
        if column > 0 && column + length + 1 > columns {
            column = 0;
            line += 1;
        }
        let origin = (
            left + pixels(column) * painter.advance(),
            top + line * painter.line_height(),
        );
        painter.print(origin, columns, MUTED, format_args!("{word}"));
        column += length + 1;
    }
}
