use playdqmj1_engine::diagnostics::{
    DebugSnapshot, EventLog, GpuMemoryStats, GpuReading, GpuReport, History, Metric, OutputReport,
    SynthesisLoad,
};
use playdqmj1_engine::{Key, PlatformReport, RenderedFrame, Session};
use playdqmj1_gfx::SurfaceCounters;
use playdqmj1_ui::f3_panel::draw_panel;
use playdqmj1_ui::{Charts, ChartsLayout, FontAtlas, FrameTiming, Frontend, Painter};

use crate::reader::text;

fn report() -> PlatformReport {
    PlatformReport {
        gpu: Some(GpuReport {
            backend: String::from("vulkan"),
            adapter: String::from("Test GPU"),
            gpu_ms: Some(0.0),
            timing: "timestamp_query",
            memory: GpuMemoryStats::default(),
            counters: SurfaceCounters::default(),
        }),
        ..PlatformReport::new("native", "tick_frame")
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
        acquire_ms: Some(0.0),
    };
    for sample in 1..=100 {
        ui.begin_frame(timing, (1_280, 720), report);
        let frame = RenderedFrame {
            gpu: GpuReading {
                ms: Ok(0.0),
                sample,
            },
            acquire_ms: Ok(0.0),
            ..RenderedFrame::default()
        };
        ui.end_frame(timing, (1_280, 720), frame);
    }
    let shown = text(ui.overlay());
    let missing = "n/a (below clock resolution)";
    assert!(shown.contains(&format!("CPU {missing} (tick frame)")));
    assert!(shown.contains(&format!("jitter {missing}")), "{shown}");
    let mut snapshot = ui.session.snapshot(report());
    snapshot.audio_output = OutputReport {
        load: Ok(SynthesisLoad {
            mean_ppm: 0,
            max_ppm: 20,
        }),
        latency_us: Ok(0),
        ..snapshot.audio_output
    };
    let shown = panel(&snapshot);
    for expected in ["acquire", "GPU", "load", "latency"] {
        let expected = format!("{expected} {missing}");
        assert!(shown.contains(&expected), "{expected} missing from {shown}");
    }
    assert!(shown.contains("peak <0.01%"), "{shown}");
}

#[test]
fn the_panel_shows_what_a_frame_waited_for_and_the_present_mode() {
    let mut snapshot = Session::new(0).snapshot(report());
    let shown = panel(&snapshot);
    assert!(shown.contains("| acquire n/a (no frame) |"), "{shown}");
    assert!(shown.contains("| present n/a (no frame) |"), "{shown}");
    assert!(shown.contains("| mode n/a (no surface) |"), "{shown}");
    assert!(shown.contains("| refresh n/a (not exposed) |"), "{shown}");
    snapshot.acquire_wait_ms = Ok(14.5);
    snapshot.present_wait_ms = Ok(0.25);
    snapshot.platform.present_mode = Ok("mailbox");
    snapshot.platform.refresh_mhz = Some(59_951);
    let shown = panel(&snapshot);
    assert!(shown.contains("| acquire 14.50 ms | present 0.25 ms |"));
    assert!(
        shown.contains("| mode mailbox | refresh 59.95 Hz |"),
        "{shown}"
    );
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
