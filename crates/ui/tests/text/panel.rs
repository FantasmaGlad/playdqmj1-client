use playdqmj1_engine::diagnostics::{
    DebugSnapshot, EventLog, GpuReading, History, Metric, SynthesisLoad,
};
use playdqmj1_engine::{FrameStats, Key, PlatformReport, Session};
use playdqmj1_ui::f3_panel::draw_panel;
use playdqmj1_ui::{Charts, ChartsLayout, FontAtlas, FrameTiming, Frontend, Painter};

use crate::reader::text;

pub fn report() -> PlatformReport {
    PlatformReport {
        target: "native",
        cpu_scope: "tick_frame",
        gpu: None,
        surface: None,
        memory_bytes: None,
    }
}

fn panel(snapshot: &DebugSnapshot) -> String {
    let mut painter = Painter::new(FontAtlas::embedded());
    let log = EventLog::default();
    draw_panel(
        &mut painter,
        &mut String::new(),
        snapshot,
        &log,
        (1_280, 720),
    );
    text(painter.quads())
}

#[test]
fn a_time_the_clock_did_not_see_is_never_shown_as_zero() {
    let mut ui = Frontend::new(Session::new(0));
    ui.key_down(Key::F3);
    ui.key_up(Key::F3);
    let timing = FrameTiming {
        dt_ms: 20.0,
        cpu_ms: 0.0,
    };
    for sample in 1..=100 {
        ui.begin_frame(timing, (1_280, 720), report);
        let gpu = GpuReading {
            ms: Ok(0.0),
            sample,
        };
        ui.end_frame(timing, (1_280, 720), FrameStats::default(), gpu);
    }
    let shown = text(ui.overlay());
    let missing = "n/a (below clock resolution)";
    assert!(shown.contains(&format!("CPU {missing} (tick frame)")));
    assert!(shown.contains(&format!("jitter {missing}")), "{shown}");
    let mut snapshot = ui.session.snapshot(report());
    snapshot.gpu_ms = ui.session.readings.gpu_ms;
    snapshot.audio_load = Ok(SynthesisLoad {
        mean_ppm: 0,
        max_ppm: 20,
    });
    snapshot.audio_latency_us = Ok(0);
    let shown = panel(&snapshot);
    for expected in ["GPU", "load", "latency"] {
        let expected = format!("{expected} {missing}");
        assert!(shown.contains(&expected), "{expected} missing from {shown}");
    }
    assert!(shown.contains("peak <0.01%"), "{shown}");
}

#[test]
fn a_time_under_a_hundredth_is_written_as_such() {
    let mut snapshot = Session::new(0).snapshot(report());
    for (ms, expected) in [
        (0.001, "CPU <0.01 ms"),
        (0.009_9, "CPU <0.01 ms"),
        (0.01, "CPU 0.01 ms"),
        (3.456, "CPU 3.46 ms"),
        (128.0, "CPU 128.00 ms"),
    ] {
        snapshot.cpu_ms = Ok(ms);
        let shown = panel(&snapshot);
        assert!(shown.contains(expected), "{expected} missing from {shown}");
    }
}

#[test]
fn a_graph_names_a_time_the_clock_did_not_see() {
    let mut history = History::default();
    for _ in 0..600 {
        history.advance(1_000_000_000 / 60);
        history.record(Metric::FramePeriod, Ok(16.7));
        history.record(Metric::Cpu, Err("below_clock_resolution"));
        history.record(Metric::Gpu, Ok(0.004));
    }
    let mut painter = Painter::new(FontAtlas::embedded());
    let layout = ChartsLayout::for_surface((1_280, 720), 1);
    Charts::default().draw(&mut painter, &history, None, &layout);
    let shown = text(painter.quads());
    assert!(
        shown.contains("CPU n/a (below clock resolution)"),
        "{shown}"
    );
    assert!(shown.contains("GPU <0.01 max <0.01"), "{shown}");
}
