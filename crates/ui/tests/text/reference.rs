use playdqmj1_engine::{Key, PlatformReport, RenderedFrame, Session};
use playdqmj1_ui::palette::SERIES;
use playdqmj1_ui::{ChartsLayout, FrameTiming, Frontend};

use crate::reader::line;

const SURFACE: (u32, u32) = (1_280, 720);
const ON_TIME_MS: f32 = 1_000.0 / 60.0;
const LATE_MS: f32 = 2_000.0 / 60.0;

fn report(present_mode: &'static str, refresh_mhz: Option<u32>) -> PlatformReport {
    PlatformReport {
        present_mode: Ok(present_mode),
        refresh_mhz,
        ..PlatformReport::new("native", "tick_frame")
    }
}

fn graphs(platform: &PlatformReport, periods: impl IntoIterator<Item = f32>) -> Frontend {
    let mut ui = Frontend::new(Session::new(0));
    ui.key_down(Key::F3);
    ui.key_down(Key::Letter(b'P'));
    ui.key_up(Key::F3);
    ui.key_down(Key::F3);
    ui.key_up(Key::F3);
    for dt_ms in periods {
        let timing = FrameTiming {
            dt_ms,
            cpu_ms: 1.0,
            acquire_ms: None,
        };
        ui.begin_frame(timing, SURFACE, || platform.clone());
        ui.end_frame(SURFACE, RenderedFrame::default());
    }
    ui
}

fn title(ui: &Frontend) -> String {
    line(ui.overlay(), "Frame time")
}

fn stroke_heights(ui: &Frontend) -> Vec<i32> {
    let plot = ChartsLayout::for_surface(SURFACE, 1).charts[0].plot;
    let inside = |y: i32| (plot.y..plot.y + plot.height).contains(&y);
    let quads = ui.overlay().iter().filter(|quad| quad.color == SERIES[0]);
    quads
        .map(|quad| quad.rect.map(i32::from))
        .filter(|[_, y, ..]| inside(*y))
        .map(|[.., height]| height)
        .collect()
}

const THIN: i32 = 2;
const THICK: i32 = 6;

#[test]
fn every_frame_that_misses_a_refresh_is_marked_even_when_all_do() {
    for present_mode in ["fifo", "mailbox"] {
        let display = report(present_mode, Some(60_000));
        let late = graphs(&display, [LATE_MS; 400]);
        assert_eq!(
            title(&late),
            "Frame time (ms)  -- budget 4  -- vsync 16.7  thick: over the limit"
        );
        assert_eq!(stroke_heights(&late), [THICK]);
        let on_time = graphs(&display, [ON_TIME_MS; 700]);
        assert_eq!(stroke_heights(&on_time), [THIN]);
    }
}

#[test]
fn slow_frames_mark_each_refresh_they_miss_together() {
    for (frame_ms, hz, marks) in [
        (20.0, 60_000, 100),
        (10.0, 75_000, 0),
        (1_000.0 / 59.94, 60_000, 0),
    ] {
        let frames = (10_000.0 / frame_ms) as usize;
        let ui = graphs(&report("fifo", Some(hz)), (0..frames).map(|_| frame_ms));
        let thick = stroke_heights(&ui).into_iter().filter(|h| *h == THICK);
        assert!(thick.count().abs_diff(marks) <= 2, "{frame_ms} ms at {hz}");
    }
    let unknown = graphs(&report("fifo", None), [20.0; 500]);
    assert!(
        title(&unknown).contains("  -- median 20  "),
        "{}",
        title(&unknown)
    );
    assert_eq!(stroke_heights(&unknown), [THIN]);
}

#[test]
fn without_a_known_display_the_reference_is_the_median_and_says_so() {
    let unknown = report("fifo", None);
    let one_late = (0..400).map(|frame| if frame == 300 { LATE_MS } else { ON_TIME_MS });
    let ui = graphs(&unknown, one_late);
    assert!(title(&ui).contains("  -- median 16.7  "), "{}", title(&ui));
    let thick = stroke_heights(&ui).into_iter().filter(|h| *h == THICK);
    assert_eq!(thick.count(), 1);
    let all_late = graphs(&unknown, [LATE_MS; 400]);
    assert!(title(&all_late).contains("  -- median 33.3  "));
    assert!(!title(&all_late).contains("vsync"));
}

#[test]
fn a_median_needs_a_hundred_frames_and_a_paced_surface() {
    let unknown = report("fifo", None);
    let without = "Frame time (ms)  -- budget 4  thick: over the limit";
    assert_eq!(title(&graphs(&unknown, [ON_TIME_MS; 95])), without);
    assert_ne!(title(&graphs(&unknown, [ON_TIME_MS; 130])), without);
    let unpaced = graphs(&report("mailbox", None), [ON_TIME_MS; 400]);
    assert_eq!(title(&unpaced), without);
    assert_eq!(stroke_heights(&unpaced), [THIN]);
}
