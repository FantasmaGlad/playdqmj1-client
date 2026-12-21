use playdqmj1_engine::Session;
use playdqmj1_engine::diagnostics::report::gpu_json;
use playdqmj1_engine::diagnostics::{
    AudioStats, CostConditions, CostTable, DebugSnapshot, FpsStats, FrameCost, FrameTimes,
    GpuMemoryStats, JsonObject, SETTLE_FRAMES, SETTLE_MS, SurfaceStats, escape_json, sha256_prefix,
    sha256_prefix_from_hex,
};
use playdqmj1_engine::diagnostics::{Bucket, HISTORY_BUCKETS, History, Metric};
use playdqmj1_engine::session::PAUSE_MS;
use playdqmj1_engine::{
    DisplayMode, ModelSummary, QualityPreset, RomSummary, SettingChange, Settings,
};

#[test]
fn escape_json_keeps_control_characters_as_unicode_escapes() {
    assert_eq!(escape_json("a\"b\\c"), "a\\\"b\\\\c");
    assert_eq!(
        escape_json("x\u{1}y\u{1f}z\u{7f}"),
        "x\\u0001y\\u001fz\\u007f"
    );
    assert_eq!(
        escape_json("line\nfeed\ttab\rret"),
        "line\\nfeed\\ttab\\rret"
    );
}

#[test]
fn rom_summary_escapes_rom_supplied_strings() {
    assert_eq!(
        RomSummary {
            region: "eur",
            game_code: String::from("AJ\"P"),
            files: 3,
            sequences: 2,
        }
        .to_json(),
        "{\"region\":\"eur\",\"game_code\":\"AJ\\\"P\",\"files\":3,\"sequences\":2}"
    );
}

#[test]
fn model_report_escapes_nitrofs_paths() {
    assert_eq!(
        ModelSummary {
            label: String::from("data/a\"b\\c.nsbmd"),
            triangles: 12,
            textures: 1,
        }
        .to_json(),
        "{\"model\":\"data/a\\\"b\\\\c.nsbmd\",\"triangles\":12,\"textures\":1}"
    );
}

#[test]
fn gpu_report_escapes_adapter_names() {
    assert_eq!(
        gpu_json("WebGPU", "Vendor \"X\"\u{2}"),
        "{\"backend\":\"WebGPU\",\"adapter\":\"Vendor \\\"X\\\"\\u0002\"}"
    );
}

#[test]
fn sha256_prefix_is_first_four_bytes_in_lowercase_hex() {
    let mut digest = [0u8; 32];
    digest[..5].copy_from_slice(&[0x9c, 0x62, 0x95, 0xeb, 0xff]);
    assert_eq!(sha256_prefix(&digest), "9c6295eb");
}

#[test]
fn sha256_hex_is_validated_before_use() {
    let full = "9C6295EB".to_owned() + &"0".repeat(56);
    assert_eq!(sha256_prefix_from_hex(&full).as_deref(), Some("9c6295eb"));
    for bad in [
        String::new(),
        "9c6295eb".to_owned(),
        "g".repeat(64),
        "0".repeat(63),
        "0".repeat(65),
        "\u{e9}".repeat(32),
    ] {
        assert_eq!(sha256_prefix_from_hex(&bad), None, "{bad}");
    }
}

#[test]
fn json_object_writes_non_finite_numbers_as_null() {
    let json = JsonObject::new()
        .fixed("nan", f32::NAN, 2)
        .fixed("inf", f32::INFINITY, 2)
        .fixed("ok", 1.5, 2)
        .fixed_array("v", &[1.0, f32::NAN], 1)
        .opt_number("none", None::<u32>)
        .finish();
    assert_eq!(
        json,
        "{\"nan\":null,\"inf\":null,\"ok\":1.50,\"v\":[1.0,null],\"none\":null}"
    );
}

fn measured_snapshot(fps: Option<FpsStats>) -> DebugSnapshot {
    DebugSnapshot {
        version: String::from("0.1.0+abcdef0"),
        target: "wasm32",
        rom_region: String::from("AJRP"),
        rom_sha256_prefix: String::from("9c6295eb"),
        rom_files: 2_048,
        rom_indexed_files: 1_024,
        instance_id: 0,
        frame_index: 120,
        gpu_backend: String::from("BrowserWebGpu"),
        gpu_adapter: String::from("GPU \"Test\""),
        fps,
        cpu_ms: 1.25,
        cpu_scope: "tick_frame call",
        gpu_ms: Some(0.75),
        gpu_timing: "timestamp_query",
        draw_calls: Some(1),
        triangles: Some(4_096),
        overlay_triangles: Some(640),
        ds_frames: 120,
        ds_frames_dropped: 3,
        surface_skipped: 0,
        surface_reconfigured: 1,
        gpu_memory: Some(GpuMemoryStats {
            textures: 3,
            allocated_bytes: 3_686_512,
        }),
        model_path: String::from("data/model.nsbmd"),
        model_triangles: 4_096,
        model_textures: 4,
        surface: Some(SurfaceStats {
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
        }),
        display_mode: "adaptive",
        quality_preset: "ultra",
        vsync_mode: "unlocked",
        texture_filter: "linear",
        audio: Some(AudioStats {
            sseq_id: Some(1),
            sbnk_id: Some(1),
            active_channels: 8,
            sample_rate: 48_000,
            output_underruns: Some(2),
            interpolation: "cubic4",
            pan_law: "equal_power",
            modulation: true,
        }),
        camera_target: Some([1.0, 2.0, 3.0]),
        wasm_memory_bytes: Some(33_554_432),
    }
}

#[test]
fn frame_times_and_snapshot_json_are_valid() -> Result<(), String> {
    let mut times = FrameTimes::default();
    for i in 0..120u16 {
        let ms = if i == 119 { 20.0 } else { 4.166 };
        times.push(ms);
    }
    let stats = times
        .fps_stats()
        .ok_or_else(|| String::from("a filled window must report fps"))?;
    assert!(stats.instant.is_some_and(|fps| (fps - 50.0).abs() < 0.5));
    assert!((stats.min - 50.0).abs() < 0.5);
    assert!(stats.one_percent_low.is_some_and(|fps| fps <= 241.0));

    let json = measured_snapshot(Some(stats)).to_json();
    assert!(json.starts_with('{'));
    assert!(json.ends_with('}'));
    for expected in [
        "\"rom_region\":\"AJRP\"",
        "\"quality_preset\":\"ultra\"",
        "\"vsync_mode\":\"unlocked\"",
        "\"ds_frames_dropped\":3",
        "\"gpu_adapter\":\"GPU \\\"Test\\\"\"",
        "\"gpu_ms\":0.750",
        "\"gpu_timing\":\"timestamp_query\"",
        "\"draw_calls\":1",
        "\"gpu_allocated_bytes\":3686512",
        "\"audio_underruns\":2",
        "\"texture_filter\":\"linear\"",
        "\"audio_interpolation\":\"cubic4\"",
        "\"audio_modulation\":true",
        "\"wasm_memory_bytes\":33554432",
        "\"camera_target\":[1.000,2.000,3.000]",
    ] {
        assert!(json.contains(expected), "{expected} missing from {json}");
    }
    Ok(())
}

fn filled(groups: &[(usize, f32)]) -> FrameTimes {
    let mut times = FrameTimes::default();
    for &(count, ms) in groups {
        for _ in 0..count {
            times.push(ms);
        }
    }
    times
}

#[test]
fn tail_lows_are_ranks_of_the_window_and_not_its_worst_frame() -> Result<(), String> {
    let times = filled(&[(2_955, 5.0), (40, 25.0), (4, 50.0), (1, 100.0)]);
    let stats = times
        .fps_stats()
        .ok_or_else(|| String::from("filled window"))?;
    assert_eq!(stats.samples, 3_000);
    assert!((stats.min - 10.0).abs() < 0.01);
    assert!(
        stats
            .point_one_percent_low
            .is_some_and(|fps| (fps - 20.0).abs() < 0.01)
    );
    assert!(
        stats
            .one_percent_low
            .is_some_and(|fps| (fps - 40.0).abs() < 0.01)
    );
    assert!((stats.median_ms - 5.0).abs() < 0.001);
    assert!(
        stats
            .jitter_ms
            .is_some_and(|ms| (ms - 95.0 / 2_999.0).abs() < 0.001)
    );
    Ok(())
}

#[test]
fn tail_lows_need_enough_frames_to_hold_a_rank() {
    let low = |count: usize| {
        let stats = filled(&[(count, 10.0)]).fps_stats();
        stats.map(|s| (s.one_percent_low, s.point_one_percent_low))
    };
    assert_eq!(low(99), Some((None, None)));
    assert_eq!(low(999), Some((Some(100.0), None)));
    assert_eq!(low(1_000), Some((Some(100.0), Some(100.0))));
}

#[test]
fn frame_statistics_cover_the_same_time_at_every_rate() {
    for (ms, frames_per_second) in [(16.0, 62), (4.0, 250), (1.0, 1_000)] {
        let mut times = filled(&[(1, 200.0)]);
        for _ in 0..20 * frames_per_second {
            times.push(ms);
        }
        let min = |times: &FrameTimes| times.fps_stats().map(|s| s.min);
        assert_eq!(min(&times), Some(5.0), "{ms} ms after 20 s");
        for _ in 0..11 * frames_per_second {
            times.push(ms);
        }
        assert_eq!(min(&times), Some(1000.0 / ms), "{ms} ms after 31 s");
    }
}

#[test]
fn a_long_pause_empties_the_statistics() {
    let mut times = filled(&[(100, 10.0)]);
    times.pause(2_000.0);
    assert_eq!(times.fps_stats().and_then(|s| s.instant), None);
    times.pause(600_000.0);
    assert_eq!(times.fps_stats(), None);
    times.push(20.0);
    let stats = times.fps_stats();
    assert_eq!(stats.map(|s| (s.min, s.jitter_ms)), Some((50.0, None)));
}

#[test]
fn an_empty_window_reports_no_fps() {
    assert_eq!(FrameTimes::default().fps_stats(), None);
}

#[test]
fn missing_measurements_serialize_as_null_with_their_cause() {
    let mut snap = measured_snapshot(None);
    snap.gpu_ms = None;
    snap.gpu_timing = "unsupported";
    snap.draw_calls = None;
    snap.triangles = None;
    snap.gpu_memory = None;
    snap.surface = None;
    if let Some(audio) = snap.audio.as_mut() {
        audio.output_underruns = None;
    }
    snap.wasm_memory_bytes = None;
    snap.camera_target = None;
    let json = snap.to_json();
    for expected in [
        "\"fps_instant\":null",
        "\"gpu_ms\":null",
        "\"gpu_timing\":\"unsupported\"",
        "\"draw_calls\":null",
        "\"triangles\":null",
        "\"gpu_allocated_bytes\":null",
        "\"width\":null",
        "\"audio_underruns\":null",
        "\"wasm_memory_bytes\":null",
        "\"camera_target\":null",
    ] {
        assert!(json.contains(expected), "{expected} missing from {json}");
    }
    for removed in [
        "rng_seed",
        "rng_calls",
        "battle_turn",
        "league",
        "replay_active",
        "net_rtt_ms",
        "heap_mib",
        "opfs_cached_assets",
        "control_bridge",
    ] {
        assert!(!json.contains(removed), "{removed} has no producer");
    }
}

#[test]
fn unreported_audio_serializes_every_audio_field_as_null() {
    let mut snap = measured_snapshot(None);
    snap.audio = None;
    let json = snap.to_json();
    for key in [
        "audio_sseq_id",
        "audio_sbnk_id",
        "audio_active_channels",
        "audio_sample_rate",
        "audio_underruns",
        "audio_interpolation",
        "audio_pan_law",
        "audio_modulation",
    ] {
        let expected = format!("\"{key}\":null");
        assert!(json.contains(&expected), "{expected} missing from {json}");
    }
}

fn cost_frames(
    costs: &mut CostTable,
    settings: Settings,
    first: u64,
    samples: impl IntoIterator<Item = (f32, Option<f32>)>,
) -> u64 {
    let mut frame_index = first;
    for (cpu_ms, gpu_ms) in samples {
        costs.record(
            settings,
            CostConditions::default(),
            FrameCost {
                frame_index,
                dt_ms: 20.0,
                cpu_ms,
                gpu_ms,
            },
        );
        frame_index += 1;
    }
    frame_index
}

const SETTLE: usize = SETTLE_FRAMES as usize;

#[test]
fn a_cost_belongs_to_one_whole_configuration_after_it_settled() {
    let mut costs = CostTable::default();
    let adaptive = Settings::default();
    let classic = adaptive.with(SettingChange::Display(DisplayMode::ClassicDs));
    let next = cost_frames(&mut costs, adaptive, 0, vec![(1.0, None); SETTLE + 10]);
    let change = [(90.0, None)].into_iter();
    let change = change.chain(vec![(40.0, None); SETTLE - 1]);
    let next = cost_frames(&mut costs, classic, next, change);
    assert_eq!(costs.get(classic), None);
    cost_frames(&mut costs, classic, next, vec![(9.0, None); 10]);
    let measured = |settings: Settings| costs.get(settings).map(|c| (c.frames, c.cpu_ms));
    assert_eq!(measured(adaptive), Some((10, 1.0)));
    assert_eq!(measured(classic), Some((10, 9.0)));
    let high = adaptive.with(SettingChange::Quality(QualityPreset::High));
    assert_eq!(measured(high), None);
}

#[test]
fn settling_lasts_half_a_second_even_at_high_frame_rates() {
    let mut costs = CostTable::default();
    let settings = Settings::default();
    let mut elapsed_ms = 0.0;
    for frame_index in 0..1_000 {
        let frame = FrameCost {
            frame_index,
            dt_ms: 1.0,
            cpu_ms: 1.0,
            gpu_ms: None,
        };
        costs.record(settings, CostConditions::default(), frame);
        if costs.get(settings).is_some() {
            break;
        }
        elapsed_ms += 1.0;
    }
    assert!(
        (SETTLE_MS..SETTLE_MS + 3.0).contains(&elapsed_ms),
        "{elapsed_ms}"
    );
}

#[test]
fn a_held_gpu_reading_is_averaged_once() {
    let mut costs = CostTable::default();
    let settings = Settings::default();
    let next = cost_frames(&mut costs, settings, 0, vec![(1.0, Some(8.0)); SETTLE + 5]);
    assert_eq!(costs.get(settings).and_then(|c| c.gpu_ms), None);
    let held = vec![(1.0, Some(1.0)); 9].into_iter();
    cost_frames(&mut costs, settings, next, held.chain([(1.0, Some(3.0))]));
    let gpu = costs.get(settings).map(|c| (c.gpu_frames, c.gpu_ms));
    assert_eq!(gpu, Some((2, Some(2.0))));
}

#[test]
fn costs_settle_again_after_a_gap_and_restart_when_conditions_change() {
    let mut costs = CostTable::default();
    let settings = Settings::default();
    let next = cost_frames(&mut costs, settings, 0, vec![(1.0, None); SETTLE + 5]);
    cost_frames(&mut costs, settings, next + 9, vec![(50.0, None); SETTLE]);
    assert_eq!(costs.get(settings).map(|c| c.cpu_ms), Some(1.0));
    let conditions = CostConditions {
        model: Some(4),
        ..CostConditions::default()
    };
    let frame = FrameCost {
        frame_index: 0,
        dt_ms: 20.0,
        cpu_ms: 1.0,
        gpu_ms: None,
    };
    costs.record(settings, conditions, frame);
    assert_eq!(costs.get(settings), None);
}

const SECOND: u64 = 1_000_000_000;

fn run(hz: u64, seconds: u64, value: impl Fn(u64) -> f32) -> History {
    let mut history = History::default();
    let mut previous = 0;
    for frame in 1..=hz * seconds {
        let now = frame * SECOND / hz;
        history.advance(now - previous);
        previous = now;
        history.record(Metric::Cpu, Ok(value(now)));
    }
    history
}

fn peaks(history: &History, group: usize) -> Vec<Option<f32>> {
    history
        .columns(Metric::Cpu, group)
        .map(|bucket| (bucket.count > 0).then_some(bucket.max))
        .collect()
}

#[test]
fn one_signal_draws_the_same_columns_at_every_refresh_rate() {
    let staircase = |now: u64| ((now.saturating_sub(1)) / (SECOND / 2)) as f32;
    let reference = peaks(&run(60, 12, staircase), 1);
    assert_eq!(reference.len(), HISTORY_BUCKETS);
    assert!(reference.iter().all(Option::is_some));
    for hz in [30, 50, 75, 144, 240, 1_000] {
        let columns = peaks(&run(hz, 12, staircase), 1);
        assert!(columns.iter().all(Option::is_some), "{hz} Hz has a hole");
        for (index, column) in columns.iter().enumerate() {
            let near = index.saturating_sub(1)..=(index + 1).min(HISTORY_BUCKETS - 1);
            assert!(reference[near].contains(column), "{hz} Hz column {index}");
        }
    }
}

#[test]
fn a_single_slow_frame_stays_the_peak_of_its_column() {
    for hz in [60, 240, 1_000] {
        let spike = 9 * SECOND;
        let history = run(hz, 10, |now| if now == spike { 50.0 } else { 1.0 });
        for group in [1, 2, 3, 7] {
            let high = history
                .columns(Metric::Cpu, group)
                .filter(|bucket| bucket.max > 49.0)
                .collect::<Vec<Bucket>>();
            let spanned = if hz == 60 { 1..=2 } else { 1..=1 };
            assert!(spanned.contains(&high.len()), "{hz} Hz group {group}");
        }
        let total = history.total(Metric::Cpu);
        assert_eq!((total.min, total.max), (1.0, 50.0));
        assert!(total.mean().is_some_and(|mean| mean < 2.0));
    }
}

#[test]
fn grouped_columns_keep_every_bucket_of_the_window() {
    let history = run(60, 20, |_| 1.0);
    for group in [1, 2, 3, 4, 5, 6] {
        let columns: Vec<Bucket> = history.columns(Metric::Cpu, group).collect();
        assert_eq!(columns.len(), HISTORY_BUCKETS / group);
        let kept: u32 = columns.iter().map(|bucket| bucket.count).sum();
        let missing = history.total(Metric::Cpu).count - kept;
        let outside = group as u64 - 1 - history.head() % group as u64;
        assert!(
            u64::from(missing).abs_diff(outside) <= 1,
            "group {group} lost {missing} of {outside}"
        );
    }
}

#[test]
fn a_pause_is_a_hole_and_never_a_value() {
    let mut session = Session::new(0);
    session.advance(16.0, 1.0);
    for _ in 0..240 {
        session.advance(1000.0 / 60.0, 2.0);
    }
    let dropped = session.clock.dropped;
    session.advance(3_000.0, 700.0);
    for _ in 0..60 {
        session.advance(1000.0 / 60.0, 2.0);
    }
    assert_eq!(session.pauses, 1);
    assert_eq!(session.clock.dropped, dropped);
    for metric in [Metric::FramePeriod, Metric::Cpu] {
        let total = session.history.total(metric);
        assert!(total.min > 1.9 && total.max < 17.0, "{total:?}");
        let columns: Vec<Bucket> = session.history.columns(metric, 1).collect();
        let first = columns.iter().position(|b| b.count > 0).unwrap_or(0);
        let holes = columns[first..].iter().filter(|b| b.count == 0).count();
        assert!((178..=180).contains(&holes), "{holes} holes");
    }
}

#[test]
fn the_first_frame_and_missing_readings_are_not_drawn() {
    let mut session = Session::new(0);
    session.advance(0.0, 0.0);
    session.advance(PAUSE_MS, 0.0);
    assert_eq!(session.history.total(Metric::FramePeriod).count, 0);
    session.readings.gpu_ms = Err("unsupported");
    session.readings.audio_load_percent = Ok(f32::NAN);
    session.readings.audio_rate_kbit_s = Ok(192.0);
    session.advance(10.0, 1.0);
    let history = &session.history;
    assert_eq!(history.total(Metric::Gpu).mean(), None);
    assert_eq!(history.cause(Metric::Gpu), Some("unsupported"));
    assert_eq!(history.total(Metric::AudioLoad).mean(), None);
    assert!(history.cause(Metric::AudioLoad).is_some());
    assert_eq!(history.total(Metric::AudioRate).mean(), Some(192.0));
    assert_eq!(history.cause(Metric::AudioRate), None);
    assert_eq!(history.total(Metric::FramePeriod).mean(), Some(10.0));
}

#[test]
fn dropped_ds_frames_are_summed_once() {
    let mut session = Session::new(0);
    session.advance(16.0, 1.0);
    session.advance(500.0, 1.0);
    session.advance(16.0, 1.0);
    let dropped = session.clock.dropped;
    assert!(dropped > 20);
    let total = session.history.total(Metric::DroppedFrames);
    assert!((total.sum - dropped as f32).abs() < f32::EPSILON);
}
