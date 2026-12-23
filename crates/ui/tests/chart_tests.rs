use playdqmj1_engine::diagnostics::{History, Metric};
use playdqmj1_gfx::overlay::OverlayQuad;
use playdqmj1_ui::palette::{MUTED, PANEL, SERIES, TEXT};
use playdqmj1_ui::{
    Axis, AxisScale, Charts, ChartsLayout, FontAtlas, FrameReference, Painter, Rect,
};

const FRAME_NS: u64 = 16_666_667;
const SURFACES: [((u32, u32), i32); 4] = [
    ((320, 480), 1),
    ((1280, 720), 1),
    ((1080, 2340), 2),
    ((1920, 1080), 2),
];

fn history(frames: usize, value: impl Fn(usize) -> f32) -> History {
    let mut history = History::default();
    for frame in 0..frames {
        history.advance(FRAME_NS);
        for metric in [Metric::FramePeriod, Metric::Cpu, Metric::Gpu] {
            history.record(metric, Ok(value(frame)));
        }
    }
    history
}

fn drawn(history: &History, layout: &ChartsLayout) -> Vec<OverlayQuad> {
    let mut painter = Painter::new(FontAtlas::embedded());
    let period = Some(FrameReference::vsync(60.0));
    Charts::default().draw(&mut painter, history, period, layout);
    painter.quads().to_vec()
}

fn inside(quad: &OverlayQuad, area: Rect) -> bool {
    let [x, y, width, height] = quad.rect.map(i32::from);
    x >= area.x
        && y >= area.y
        && x + width <= area.x + area.width
        && y + height <= area.y + area.height
}

fn strokes(quads: &[OverlayQuad], plot: Rect, color: [u8; 4]) -> Vec<[i32; 4]> {
    quads
        .iter()
        .filter(|quad| quad.color == color && inside(quad, plot))
        .map(|quad| quad.rect.map(i32::from))
        .collect()
}

#[test]
fn axes_use_round_steps_and_cover_the_value() {
    for exponent in -2i32..5 {
        for digit in 1u8..100 {
            let value = f32::from(digit) / 10.0 * 10f32.powi(exponent);
            let axis = Axis::covering(value);
            let mantissa = axis.step / 10f32.powf(axis.step.log10().floor());
            assert!(
                [1.0, 2.0, 5.0, 10.0]
                    .iter()
                    .any(|m: &f32| (m - mantissa).abs() < 0.01),
                "{value} {axis:?}"
            );
            assert!(axis.top >= value * 0.999, "{value} {axis:?}");
            assert!((3..=6).contains(&axis.ticks().count()), "{value} {axis:?}");
        }
    }
    assert_eq!(Axis::covering(17.0).ticks().last(), Some(20.0));
    assert_eq!(Axis::covering(0.8).decimals(), 1);
    assert_eq!(Axis::covering(300.0).decimals(), 0);
}

#[test]
fn an_axis_grows_at_once_and_shrinks_after_two_quiet_seconds() {
    let mut scale = AxisScale::default();
    assert_eq!(scale.follow(5.0, 0).top, 5.0);
    assert_eq!(scale.follow(40.0, 1).top, 40.0);
    assert_eq!(scale.follow(5.0, 2).top, 40.0);
    assert_eq!(scale.follow(5.0, 121).top, 40.0);
    assert_eq!(scale.follow(38.0, 121).top, 40.0);
    assert_eq!(scale.follow(5.0, 122).top, 40.0);
    assert_eq!(scale.follow(5.0, 241).top, 40.0);
    assert_eq!(scale.follow(5.0, 242).top, 5.0);
}

#[test]
fn charts_stay_inside_every_surface_and_have_a_bounded_cost() {
    let noise = history(900, |frame| ((frame * 7_919) % 101) as f32);
    for (size, scale) in SURFACES {
        let layout = ChartsLayout::for_surface(size, scale);
        let surface = Rect {
            x: 0,
            y: 0,
            width: size.0.cast_signed(),
            height: size.1.cast_signed(),
        };
        let quads = drawn(&noise, &layout);
        assert!(quads.iter().all(|quad| inside(quad, surface)), "{size:?}");
        assert!(quads.len() < 5_000, "{size:?} {}", quads.len());
        for chart in layout.charts() {
            assert!(chart.plot.width > 50 && chart.plot.height >= 40);
        }
    }
}

#[test]
fn surfaces_too_small_for_the_charts_are_drawn_without_a_panic() {
    let flat = history(30, |_| 1.0);
    for size in [(1, 1), (16, 9), (90, 2_000), (4_000, 40)] {
        for scale in [1, 3] {
            let layout = ChartsLayout::for_surface(size, scale);
            let quads = drawn(&flat, &layout);
            assert_eq!(quads.is_empty(), layout.charts().is_empty(), "{size:?}");
        }
    }
}

#[test]
fn one_slow_frame_reaches_its_height_and_a_pause_leaves_a_hole() {
    let layout = ChartsLayout::for_surface((1280, 720), 1);
    let plot = layout.charts()[0].plot;
    let spike = history(600, |frame| if frame == 300 { 40.0 } else { 1.0 });
    let highest = strokes(&drawn(&spike, &layout), plot, SERIES[1])
        .iter()
        .map(|[_, y, ..]| *y)
        .min();
    assert_eq!(highest, Some(plot.y));

    let mut paused = history(300, |_| 1.0);
    paused.advance(2 * 1_000_000_000);
    for _ in 0..120 {
        paused.advance(FRAME_NS);
        paused.record(Metric::Cpu, Ok(1.0));
    }
    let mut lines = strokes(&drawn(&paused, &layout), plot, SERIES[1]);
    lines.sort_unstable();
    let hole = lines
        .windows(2)
        .map(|pair| pair[1][0] - (pair[0][0] + pair[0][2]))
        .max();
    assert!(
        hole.is_some_and(|width| (118..=121).contains(&width)),
        "{hole:?}"
    );
}

fn luminance([red, green, blue]: [f32; 3]) -> f32 {
    let linear = |channel: f32| {
        let share = channel / 255.0;
        if share <= 0.04045 {
            share / 12.92
        } else {
            ((share + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
}

#[test]
fn chart_inks_keep_their_contrast_over_any_scene() {
    let opacity = f32::from(PANEL[3]) / 255.0;
    for scene in [0.0, 128.0, 255.0] {
        let surface = luminance([scene * (1.0 - opacity); 3]);
        let contrast = |[red, green, blue, _]: [u8; 4]| {
            let ink = luminance([red, green, blue].map(f32::from));
            (ink + 0.05) / (surface + 0.05)
        };
        for color in SERIES {
            assert!(contrast(color) >= 3.0, "{color:?} over {scene}");
        }
        assert!(contrast(TEXT) >= 7.0 && contrast(MUTED) >= 4.5);
    }
}

#[test]
fn a_value_over_its_limit_is_drawn_thicker() {
    let layout = ChartsLayout::for_surface((1280, 720), 1);
    let plot = layout.charts()[0].plot;
    let height = |value: f32| {
        let lines = strokes(&drawn(&history(600, |_| value), &layout), plot, SERIES[1]);
        lines.iter().map(|[.., height]| *height).max()
    };
    assert_eq!(height(3.9), Some(2));
    assert_eq!(height(4.1), Some(6));
}

#[test]
fn a_series_without_a_source_draws_its_frame_and_no_curve() {
    let layout = ChartsLayout::for_surface((1280, 720), 1);
    let mut silent = history(600, |_| 1.0);
    silent.record(Metric::AudioLoad, Err("no audio report"));
    let quads = drawn(&silent, &layout);
    let plot = layout.charts()[1].plot;
    assert_eq!(strokes(&quads, plot, SERIES[0]).len(), 0);
    let glyphs = quads
        .iter()
        .filter(|quad| quad.texels[2] > 0 && inside(quad, plot))
        .count();
    assert!(glyphs >= "n/a:noaudioreport".len());
    silent.record(Metric::AudioLoad, Ok(3.0));
    let measured = drawn(&silent, &layout);
    assert_ne!(strokes(&measured, plot, SERIES[0]).len(), 0);
}
