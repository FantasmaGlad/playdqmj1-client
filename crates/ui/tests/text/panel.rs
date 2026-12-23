use playdqmj1_engine::diagnostics::{
    AudioRates, AudioStats, DebugSnapshot, EventLog, FpsStats, GpuMemoryStats, GpuReport, History,
    Metric, ModelStats, OutputReport, OutputState, RomStats, SurfaceStats, SynthesisLoad,
};
use playdqmj1_engine::{FrameRate, Key, PlatformReport, RenderedFrame, Scale, Session};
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
fn every_measure_is_printed_under_its_own_name() {
    let mut snapshot = Session::new(0).snapshot(report());
    snapshot.fps = Ok(FpsStats {
        mean: Ok(60.0),
        instant: Ok(613.0),
        min: 21.0,
        one_percent_low: Some(43.0),
        point_one_percent_low: Some(32.0),
        median_ms: 16.6,
        jitter_ms: Ok(0.25),
        samples: 1_200,
    });
    snapshot.cpu_ms = Ok(1.25);
    (snapshot.ds_frames, snapshot.ds_frames_dropped) = (1_000, 7);
    snapshot.resolution.scale = Ok(Scale::ThreeQuarters);
    snapshot.resolution.target_ms = Ok(16.68);
    snapshot.resolution.stable = FrameRate::new(480).ok_or("other_limit");
    snapshot.draw_calls = Ok(12);
    snapshot.triangles = Ok(345);
    snapshot.overlay_triangles = Ok(678);
    snapshot.platform.surface = Some(SurfaceStats {
        width: 1_280,
        height: 720,
        dpi_scale: 1.5,
    });
    if let Some(gpu) = snapshot.platform.gpu.as_mut() {
        gpu.gpu_ms = Some(0.5);
        gpu.memory = GpuMemoryStats {
            textures: 9,
            allocated_bytes: 3 << 20,
        };
        gpu.counters = SurfaceCounters {
            skipped: 2,
            reconfigured: 3,
        };
    }
    snapshot.audio_volume_percent = Ok(85);
    snapshot.audio_output = OutputReport {
        load: Ok(SynthesisLoad {
            mean_ppm: 3_100,
            max_ppm: 12_500,
        }),
        latency_us: Ok(21_340),
        ..OutputReport::without_measures(OutputState::Live)
    };
    snapshot.audio_rates = Ok(AudioRates {
        output_bits_per_second: 3_072_000,
        source_bits_per_second: 267_432,
    });
    let shown = panel(&snapshot).replace('\n', " ");
    for expected in [
        "FPS 60 | min 21 | 1% 43 | 0.1% 32 | jitter 0.25 ms | 1200 frames",
        "CPU 1.25 ms (tick frame) |",
        "| GPU 0.50 ms",
        "DS frames 1000 | dropped 7",
        "render auto (75%)",
        "stable 480",
        "auto target 16.68 ms",
        "GPU vulkan | Test GPU",
        "Draws 12 | tris 345 | overlay tris 678",
        "Surface 1280x720 @1.50 |",
        "| skipped 2",
        "reconfigured 3",
        "Memory GPU 3.00 MiB | textures 9 | module n/a (native target)",
        "Audio live | volume 85%",
        "source 267 kbit/s",
        "output 3072 kbit/s",
        "load 0.31%",
        "peak 1.25%",
        "latency 21.34 ms",
    ] {
        assert!(shown.contains(expected), "{expected} missing from {shown}");
    }
}

#[test]
fn the_players_and_the_losses_of_the_sound_driver_are_printed() {
    let mut snapshot = Session::new(0).snapshot(report());
    snapshot.audio = Ok(AudioStats {
        sseq_id: Ok(53),
        sbnk_id: Ok(20),
        active_channels: 14,
        sample_rate: 48_000,
        output_underruns: Ok(0),
        interpolation: "windowed_sinc",
        pan_law: "linear",
        modulation: true,
        rejected_waves: 1,
        rejected_instruments: 2,
        missed_notes: 3,
        missing_waves: 4,
        lost_notes: 5,
        stolen_voices: 6,
        sequence_players: 7,
        stream_players: 2,
    });
    let shown = panel(&snapshot).replace('\n', " ");
    for expected in [
        "Seq 53 | bank 20 | 14 ch",
        "7 sequences",
        "2 streams",
        "missing waves 4",
        "lost notes 5",
        "stolen voices 6",
    ] {
        assert!(shown.contains(expected), "{expected} missing from {shown}");
    }
}

#[test]
fn the_panel_rounds_the_rates_of_the_snapshot() {
    let mut snapshot = Session::new(0).snapshot(report());
    for (bits, reported, shown) in [
        (267_432, "267.4", "source 267 kbit/s"),
        (267_600, "267.6", "source 268 kbit/s"),
        (900, "0.9", "source 1 kbit/s"),
    ] {
        snapshot.audio_rates = Ok(AudioRates {
            output_bits_per_second: 3_072_000,
            source_bits_per_second: bits,
        });
        let json = snapshot.to_json();
        let field = format!("\"audio_source_kbit_s\":{reported}");
        assert!(json.contains(&field), "{field} missing from {json}");
        let panel = panel(&snapshot).replace('\n', " ");
        assert!(panel.contains(shown), "{shown} missing from {panel}");
    }
}

#[test]
fn an_absent_value_has_no_unit() {
    let mut without_report = Session::new(0).snapshot(PlatformReport::new("native", "tick_frame"));
    let with_report = Session::new(0).snapshot(report());
    without_report.audio_output = OutputReport::without_measures(OutputState::Closed);
    for snapshot in [without_report, with_report] {
        let shown = panel(&snapshot);
        let items = shown.split(['|', '\n']).filter(|item| item.contains("n/a"));
        let items: Vec<&str> = items.map(str::trim).collect();
        assert!(items.len() > 10, "{shown}");
        for item in items {
            assert!(item.ends_with(')'), "{item}");
        }
    }
}

#[test]
fn the_open_panel_is_written_again_every_two_hundred_milliseconds() {
    let mut ui = Frontend::new(Session::new(0));
    ui.key_down(Key::F3);
    ui.key_up(Key::F3);
    let mut refreshes = |dt_ms: f32| {
        let timing = FrameTiming {
            dt_ms,
            cpu_ms: 1.0,
            acquire_ms: None,
        };
        let mut asked = false;
        ui.begin_frame(timing, (1_280, 720), || {
            asked = true;
            report()
        });
        asked
    };
    let frames = [50.0; 9].map(&mut refreshes);
    let expected = [true, false, false, false, true, false, false, false, true];
    assert_eq!(frames, expected);
    assert!(!refreshes(f32::NAN));
    let frames = [50.0; 5].map(&mut refreshes);
    assert_eq!(frames, [false, false, false, true, false]);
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
    for _ in 0..100 {
        ui.begin_frame(timing, (1_280, 720), report);
        let frame = RenderedFrame {
            gpu_ms: Ok(0.0),
            acquire_ms: Ok(0.0),
            ..RenderedFrame::default()
        };
        ui.end_frame((1_280, 720), frame);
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
fn the_panel_names_its_own_shortcuts_before_any_measure() {
    let shown = panel(&Session::new(0).snapshot(report()));
    let expected = "F3+P graphs | F3+C copy as JSON | F3+D clear the log";
    let second = shown.lines().nth(1).unwrap_or_default();
    assert_eq!(second, expected, "{shown}");
}

#[test]
fn a_digest_not_yet_computed_is_missing_and_not_a_value() {
    let mut snapshot = Session::new(0).snapshot(report());
    let mut rom = RomStats {
        sha256_prefix: Err("pending"),
        files: 3_845,
        indexed_files: 12,
        rejected_blobs: Err("pending"),
    };
    snapshot.rom = Ok(rom.clone());
    let expected = "| sha256 n/a (pending) | 3845 files | indexed 12";
    assert!(panel(&snapshot).contains(expected));
    rom.sha256_prefix = Ok(String::from("9c6295eb"));
    snapshot.rom = Ok(rom);
    assert!(panel(&snapshot).contains("| sha256 9c6295eb |"));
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

fn full() -> DebugSnapshot {
    let mut snapshot = Session::new(0).snapshot(report());
    snapshot.fps = Ok(FpsStats {
        mean: Ok(9_999.0),
        instant: Ok(9_999.0),
        min: 9_999.0,
        one_percent_low: None,
        point_one_percent_low: None,
        median_ms: 16.6,
        jitter_ms: Err("below_clock_resolution"),
        samples: 1_000,
    });
    snapshot.platform.gpu = Some(GpuReport {
        backend: String::from("vulkan"),
        adapter: String::from("AMD Radeon 780M Graphics (RADV PHOENIX)"),
        gpu_ms: None,
        timing: "timestamp_query",
        memory: GpuMemoryStats {
            textures: 999,
            allocated_bytes: 999 << 20,
        },
        counters: SurfaceCounters::default(),
    });
    snapshot.platform.surface = Some(SurfaceStats {
        width: 3_840,
        height: 2_160,
        dpi_scale: 1.25,
    });
    snapshot.rom = Ok(RomStats {
        sha256_prefix: Ok(String::from("9c6295eb")),
        files: 3_845,
        indexed_files: 1_069,
        rejected_blobs: Ok(0),
    });
    snapshot.model = Ok(ModelStats {
        path: String::from("data/Field/map/i002/i002a.nsbmd"),
        triangles: 1_900,
        textures: 24,
        camera_target: [0.0; 3],
        textures_missing: 0,
        textures_failed: 0,
        ignored_commands: 0,
    });
    snapshot.audio = Ok(AudioStats {
        sseq_id: Ok(53),
        sbnk_id: Ok(20),
        active_channels: 14,
        sample_rate: 48_000,
        output_underruns: Ok(0),
        interpolation: "windowed_sinc",
        pan_law: "linear",
        modulation: true,
        rejected_waves: 0,
        rejected_instruments: 0,
        missed_notes: 0,
        missing_waves: 0,
        lost_notes: 0,
        stolen_voices: 0,
        sequence_players: 7,
        stream_players: 2,
    });
    snapshot
}

const WINDOWS: [((u32, u32), i32, usize); 9] = [
    ((320, 240), 1, 0),
    ((640, 480), 1, 1),
    ((800, 600), 1, 3),
    ((1_280, 720), 1, 5),
    ((1_366, 768), 1, 5),
    ((1_920, 1_080), 2, 5),
    ((2_560, 1_440), 2, 5),
    ((3_440, 1_440), 2, 5),
    ((3_840, 2_160), 4, 5),
];

fn shown_in((size, scale): ((u32, u32), i32), log: &EventLog) -> (ChartsLayout, String) {
    let layout = ChartsLayout::for_surface(size, scale);
    let mut painter = Painter::new(FontAtlas::embedded());
    painter.scale = scale;
    let space = (layout.width, layout.top);
    draw_panel(&mut painter, &mut String::new(), &full(), log, space);
    for quad in painter.quads() {
        let [_, y, _, height] = quad.rect.map(i32::from);
        assert!(y >= 0 && y + height <= layout.top, "{size:?} {quad:?}");
    }
    (layout, text(painter.quads()))
}

#[test]
fn the_log_and_the_losses_are_read_above_the_graphs_in_every_window() {
    let mut log = EventLog::default();
    for index in 0..9 {
        log.push(format!("event {index}"));
    }
    let failure = "settings.conf not saved: no room left on the disk of this machine, \
                   and the folder is /home/player/.config/playdqmj1";
    log.push(failure);
    for (size, scale, graphs) in WINDOWS {
        let (layout, shown) = shown_in((size, scale), &log);
        assert_eq!(layout.charts().len(), graphs, "{size:?}");
        let whole = shown.replace('\n', " ");
        for expected in ["F3+P graphs", "Refused blobs 0", "stolen voices 0", failure] {
            assert!(whole.contains(expected), "{size:?} {expected}: {shown}");
        }
        assert!(!whole.contains("event 4"), "{size:?} {shown}");
        let is_cut = whole.contains("more lines in a larger window");
        assert_eq!(is_cut, size.0 == 320, "{size:?} {shown}");
        assert_eq!(whole.contains("Seq 53"), !is_cut, "{size:?} {shown}");
    }
}

#[test]
fn the_panel_ends_in_the_narrowest_windows_and_an_empty_one_has_none() {
    let mut log = EventLog::default();
    log.push("audio thread stopped");
    for width in [0, 1, 19, 20, 27] {
        let mut painter = Painter::new(FontAtlas::embedded());
        let space = (width, 240);
        draw_panel(&mut painter, &mut String::new(), &full(), &log, space);
        assert_ne!(painter.quads().len(), 0, "{width}");
    }
    let mut ui = Frontend::new(Session::new(0));
    ui.session.log.push("audio thread stopped");
    ui.flags.visible = true;
    ui.key_down(Key::Escape);
    let timing = FrameTiming {
        dt_ms: 20.0,
        cpu_ms: 1.0,
        acquire_ms: None,
    };
    for (size, is_drawn) in [
        ((1, 1), true),
        ((0, 240), false),
        ((19, 1), true),
        ((320, 0), false),
        ((1, 19), true),
        ((0, 0), false),
        ((19, 240), true),
    ] {
        ui.begin_frame(timing, size, report);
        assert_eq!(ui.overlay().is_empty(), !is_drawn, "{size:?}");
    }
}

#[test]
fn a_panel_cut_short_counts_the_lines_it_leaves_out() {
    let lines = |height| {
        let mut painter = Painter::new(FontAtlas::embedded());
        let space = (320, height);
        let log = EventLog::default();
        draw_panel(&mut painter, &mut String::new(), &full(), &log, space);
        let shown = text(painter.quads());
        let cut = shown.lines().position(|line| line.contains("more lines"));
        let cut = cut.and_then(|at| {
            let number = shown.lines().nth(at)?.split(' ').next()?;
            Some((at, number.parse::<usize>().ok()?))
        });
        (shown.lines().count(), cut)
    };
    let (whole, none) = lines(2_000);
    assert_eq!(none, None);
    let (kept, cut) = lines(240);
    let events = kept - 1 - cut.map_or(0, |(at, _)| at);
    let left_out = cut.map(|(at, number)| at + number + events);
    assert_eq!(left_out, Some(whole));
}

#[test]
fn a_message_longer_than_the_log_keeps_its_first_lines() {
    let mut log = EventLog::default();
    log.push("older");
    log.push(format!("newer {}", "word ".repeat(400)));
    let (_, shown) = shown_in(((1_920, 1_080), 2), &log);
    assert!(shown.contains("\nnewer word word"), "{shown}");
    assert!(!shown.contains("older"), "{shown}");
}

#[test]
fn a_refused_file_is_explained_with_the_panel_and_the_menu_open() {
    let refusal = "not a regular file (/home/player/game.nds)";
    for (size, ..) in WINDOWS {
        let mut ui = Frontend::new(Session::new(0));
        ui.takes_drops = false;
        ui.refuse_rom(refusal);
        ui.key_down(Key::F3);
        ui.key_up(Key::F3);
        let timing = FrameTiming {
            dt_ms: 20.0,
            cpu_ms: 1.0,
            acquire_ms: None,
        };
        let shown = |ui: &mut Frontend| {
            ui.begin_frame(timing, size, report);
            text(ui.overlay()).replace('\n', " ")
        };
        let home = shown(&mut ui);
        assert!(home.matches(refusal).count() >= 1, "{size:?} {home}");
        assert!(!home.contains("drop the file"), "{size:?} {home}");
        ui.key_down(Key::Escape);
        assert!(ui.menu.open);
        shown(&mut ui);
        let above = ui.overlay().iter().rposition(|quad| quad.texels[2] == 0);
        let menu = text(&ui.overlay()[above.unwrap_or(0)..]);
        assert!(menu.contains("> Display"), "{size:?} {menu}");
    }
}
