use playdqmj1_engine::diagnostics::{History, Metric, Words, cause};
use playdqmj1_gfx::OverlayQuad;
use playdqmj1_ui::palette::SERIES;
use playdqmj1_ui::{Charts, ChartsLayout, FontAtlas, Painter, Rect};

use crate::reader::{Run, line, runs};

const FRAME_NS: u64 = 16_666_667;
const HALF_GLYPH: i32 = 4;

struct Drawn {
    quads: Vec<OverlayQuad>,
    plot: Rect,
}

fn drawn(series: &[(Metric, &dyn Fn(usize) -> f32)]) -> Drawn {
    let mut history = History::default();
    for frame in 0..600 {
        history.advance(FRAME_NS);
        for (metric, value) in series {
            history.record(*metric, Ok(value(frame)));
        }
    }
    let mut painter = Painter::new(FontAtlas::embedded());
    let layout = ChartsLayout::for_surface((1_280, 720), 1);
    Charts::default().draw(&mut painter, &history, None, &layout);
    Drawn {
        quads: painter.quads().to_vec(),
        plot: layout.charts()[0].plot,
    }
}

impl Drawn {
    fn cpu_strokes(&self) -> impl Iterator<Item = [i32; 4]> {
        let (top, bottom) = (self.plot.y, self.plot.y + self.plot.height);
        let strokes = self.quads.iter().filter(|quad| quad.color == SERIES[1]);
        strokes
            .map(|quad| quad.rect.map(i32::from))
            .filter(move |[_, y, ..]| (top..bottom).contains(y))
    }

    fn labels(&self, wanted: impl Fn(&Run) -> bool) -> Vec<Run> {
        runs(&self.quads).into_iter().filter(wanted).collect()
    }
}

#[test]
fn a_value_is_drawn_level_with_its_graduation() {
    let ticks = ["0", "2", "4", "6", "8", "10"];
    for (index, tick) in ticks.into_iter().enumerate().skip(1) {
        let value = 2.0 * index as f32;
        let drawn = drawn(&[
            (Metric::FramePeriod, &|_| 10.0),
            (Metric::Cpu, &move |_| value),
        ]);
        let (plot, left) = (drawn.plot, drawn.plot.x);
        let beside = |run: &Run| run.right <= left && run.y > plot.y - 8;
        let labels = drawn.labels(|run| beside(run) && run.y < plot.y + plot.height);
        let texts: Vec<&str> = labels.iter().rev().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ticks);
        let label = labels.iter().find(|run| run.text == tick);
        let level = label.map(|run| run.y + HALF_GLYPH);
        let strokes: Vec<i32> = drawn.cpu_strokes().map(|[_, y, ..]| y).collect();
        assert_eq!(strokes, level.into_iter().collect::<Vec<i32>>(), "{tick}");
    }
}

#[test]
fn a_spike_is_drawn_above_the_second_it_happened() {
    for seconds in [2, 4, 6, 8] {
        let at = 599 - seconds * 60;
        let drawn = drawn(&[(Metric::Cpu, &move |frame| {
            if frame == at { 5.0 } else { 1.0 }
        })]);
        let plot = drawn.plot;
        let bottom = plot.y + plot.height;
        let name = format!("-{seconds}s");
        let labels = drawn.labels(|run| run.text == name && (bottom..bottom + 16).contains(&run.y));
        let [label] = labels.as_slice() else {
            unreachable!("one label {name}: {labels:?}");
        };
        let middle = i32::midpoint(label.x, label.right);
        let spike = drawn.cpu_strokes().filter(|[_, y, ..]| *y == plot.y);
        let columns: Vec<i32> = spike.map(|[x, ..]| x).collect();
        assert!(!columns.is_empty(), "{name}");
        assert!(
            columns.iter().all(|x| (x - middle).abs() <= 2),
            "{name} at {middle}, spike at {columns:?}"
        );
    }
}

#[test]
fn no_legend_is_cut_at_1280_by_720() {
    let layout = ChartsLayout::for_surface((1_280, 720), 1);
    let mut painter = Painter::new(FontAtlas::embedded());
    for cause in cause::snapshot() {
        let mut history = History::default();
        for _ in 0..600 {
            history.advance(FRAME_NS);
            history.record(Metric::FramePeriod, Ok(133.7));
            history.record(Metric::Cpu, Err(cause));
            history.record(Metric::Gpu, Err(cause));
            history.record(Metric::ModuleMemory, Err(cause));
            history.record(Metric::GpuMemory, Ok(4_096.0));
            history.record(Metric::AudioLoad, Err(cause));
            history.count(Metric::DroppedFrames, 1_000);
        }
        painter.truncate(0);
        Charts::default().draw(&mut painter, &history, None, &layout);
        let runs = runs(painter.quads());
        let missing = format!("n/a ({})", Words(cause));
        for expected in [
            "Frame 134 max 134".to_owned(),
            format!("CPU {missing}"),
            format!("GPU {missing}"),
            format!("Module {missing}"),
            "GPU 4096 max 4096".to_owned(),
            "Load n/a".to_owned(),
            "Dropped 600000 worst frame 1000".to_owned(),
        ] {
            let whole = runs.iter().any(|run| run.text == expected);
            assert!(whole, "{expected} missing from {runs:#?}");
        }
        for chart in layout.charts() {
            let left = chart.text.0;
            let above = |run: &&Run| run.x >= left && run.x < left + chart.frame.width;
            let legend = runs.iter().filter(above);
            let legend = legend.filter(|run| (chart.text.1..chart.plot.y - 8).contains(&run.y));
            for run in legend {
                assert!(run.right <= chart.frame.x + chart.frame.width, "{run:?}");
            }
        }
    }
}

#[test]
fn a_legend_gives_the_mean_and_the_highest_value() {
    let drawn = drawn(&[
        (Metric::FramePeriod, &|frame| {
            if frame % 2 == 0 { 15.0 } else { 20.0 }
        }),
        (Metric::Cpu, &|_| 1.25),
        (Metric::Gpu, &|frame| if frame == 300 { 128.0 } else { 0.5 }),
    ]);
    assert_eq!(
        line(&drawn.quads, "Frame 17"),
        "Frame 17.5 max 20  CPU 1.25 max 1.25  GPU 0.71 max 128"
    );
}
