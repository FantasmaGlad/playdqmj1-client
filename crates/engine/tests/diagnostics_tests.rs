use playdqmj1_engine::Session;
use playdqmj1_engine::diagnostics::report::gpu_json;
use playdqmj1_engine::diagnostics::{
    Bucket, CostConditions, CostTable, FrameCost, FrameTimes, GpuReading, HISTORY_BUCKETS, History,
    JsonObject, Metric, OptionCost, Reading, Readings, SETTLE_FRAMES, SETTLE_MS, WINDOW_MS,
    escape_json, measured_ms, sha256_prefix, sha256_prefix_from_hex,
};
use playdqmj1_engine::session::PAUSE_MS;
use playdqmj1_engine::{
    DisplayMode, ModelSummary, QualityPreset, RenderedFrame, RomSummary, SettingChange, Settings,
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
        .null("none")
        .finish();
    assert_eq!(
        json,
        "{\"nan\":null,\"inf\":null,\"ok\":1.50,\"v\":[1.0,null],\"none\":null}"
    );
}

#[test]
fn frame_times_report_the_last_and_the_slowest_frame() -> Result<(), String> {
    let mut times = FrameTimes::default();
    for i in 0..120u16 {
        let ms = if i == 119 { 20.0 } else { 4.166 };
        times.push(ms);
    }
    let stats = times
        .fps_stats()
        .ok_or_else(|| String::from("a filled window must report fps"))?;
    assert!(stats.instant.is_ok_and(|fps| (fps - 50.0).abs() < 0.5));
    assert!((stats.min - 50.0).abs() < 0.5);
    assert!(stats.one_percent_low.is_some_and(|fps| fps <= 241.0));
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
            .is_ok_and(|ms| (ms - 95.0 / 2_999.0).abs() < 0.001)
    );
    Ok(())
}

#[test]
fn exactly_one_slow_frame_in_a_hundred_does_not_lower_the_one_percent_low() {
    let low = |slow: usize| {
        let stats = filled(&[(1_000 - slow, 5.0), (slow, 50.0)]).fps_stats();
        stats.and_then(|stats| stats.one_percent_low)
    };
    assert_eq!(low(10), Some(200.0));
    assert_eq!(low(11), Some(20.0));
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
    assert_eq!(
        times.fps_stats().map(|s| s.instant),
        Some(Err("after_pause"))
    );
    times.pause(600_000.0);
    assert_eq!(times.fps_stats(), None);
    times.push(20.0);
    let stats = times.fps_stats();
    let expected = (50.0, Err("not_enough_frames"));
    assert_eq!(stats.map(|s| (s.min, s.jitter_ms)), Some(expected));
}

#[test]
fn an_empty_window_reports_no_fps() {
    assert_eq!(FrameTimes::default().fps_stats(), None);
}

const NO_GPU: GpuReading = GpuReading {
    ms: Err("pending"),
    sample: 0,
};

const fn gpu(ms: f32, sample: u64) -> GpuReading {
    GpuReading { ms: Ok(ms), sample }
}

fn cost_frames(
    costs: &mut CostTable,
    settings: Settings,
    first: u64,
    samples: impl IntoIterator<Item = (f32, GpuReading)>,
) -> u64 {
    let mut frame_index = first;
    for (cpu_ms, gpu) in samples {
        costs.record(
            settings,
            CostConditions::default(),
            FrameCost {
                frame_index,
                dt_ms: 20.0,
                cpu_ms: measured_ms(cpu_ms),
                gpu,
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
    let next = cost_frames(&mut costs, adaptive, 0, vec![(1.0, NO_GPU); SETTLE + 10]);
    let change = [(90.0, NO_GPU)].into_iter();
    let change = change.chain(vec![(40.0, NO_GPU); SETTLE - 1]);
    let next = cost_frames(&mut costs, classic, next, change);
    assert_eq!(costs.get(classic), None);
    cost_frames(&mut costs, classic, next, vec![(9.0, NO_GPU); 10]);
    let measured = |settings: Settings| costs.get(settings).map(|c| (c.frames, c.cpu_ms));
    assert_eq!(measured(adaptive), Some((10, Ok(1.0))));
    assert_eq!(measured(classic), Some((10, Ok(9.0))));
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
            cpu_ms: Ok(1.0),
            gpu: NO_GPU,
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
    let next = cost_frames(
        &mut costs,
        settings,
        0,
        vec![(1.0, gpu(8.0, 1)); SETTLE + 5],
    );
    assert_eq!(costs.get(settings).map(|c| c.gpu_ms), Some(Err("pending")));
    let held = vec![(1.0, gpu(1.0, 2)); 9].into_iter();
    cost_frames(&mut costs, settings, next, held.chain([(1.0, gpu(3.0, 3))]));
    let measured = costs.get(settings).map(|c| (c.gpu_frames, c.gpu_ms));
    assert_eq!(measured, Some((2, Ok(2.0))));
}

fn cost_of_100_frames(reading: impl Fn(u64) -> Reading) -> Option<OptionCost> {
    let mut costs = CostTable::default();
    let samples = (1..=SETTLE as u64 + 100).map(|sample| {
        let ms = reading(sample);
        (ms.unwrap_or(0.0), GpuReading { ms, sample })
    });
    cost_frames(&mut costs, Settings::default(), 0, samples);
    costs.get(Settings::default())
}

fn is_near(reading: Reading, expected: f32) -> bool {
    reading.is_ok_and(|ms| (ms - expected).abs() < 1e-4)
}

#[test]
fn equal_gpu_readings_each_weigh_in_the_mean() {
    let constant = cost_of_100_frames(|_| Ok(0.2));
    let constant = constant.map(|c| (c.gpu_frames, c.gpu_ms));
    assert_eq!(constant, Some((100, Ok(0.2))));
    let rounded = cost_of_100_frames(|n| Ok(if n % 10 == 9 { 1.0 } else { 0.1 }));
    assert!(rounded.is_some_and(|c| is_near(c.gpu_ms, 0.19)));
}

#[test]
fn a_time_is_absent_unless_it_is_finite_and_above_the_clock_resolution() {
    for (ms, expected) in [
        (0.001, Ok(0.001)),
        (12.5, Ok(12.5)),
        (0.000_9, Err("below_clock_resolution")),
        (0.0, Err("below_clock_resolution")),
        (-4.0, Err("below_clock_resolution")),
        (f32::NAN, Err("not_finite")),
        (f32::INFINITY, Err("not_finite")),
        (f32::NEG_INFINITY, Err("not_finite")),
    ] {
        assert_eq!(measured_ms(ms), expected, "{ms}");
    }
}

#[test]
fn a_mean_counts_the_frames_the_clock_did_not_see() {
    let rounded = |n: u64| measured_ms(if n.is_multiple_of(4) { 0.1 } else { 0.0 });
    let cost = cost_of_100_frames(rounded);
    assert!(cost.is_some_and(|c| is_near(c.cpu_ms, 0.025) && is_near(c.gpu_ms, 0.025)));
    let mut history = History::default();
    for frame in 1..=600 {
        history.advance(SECOND / 60);
        history.record(Metric::Gpu, rounded(frame));
    }
    let total = total(&history, Metric::Gpu);
    assert_eq!((total.min, total.max), (0.1, 0.1));
    assert!(total.mean().is_some_and(|ms| (ms - 0.025).abs() < 1e-3));
}

#[test]
fn a_time_the_clock_never_saw_is_absent_in_the_costs_and_the_graphs() {
    let unseen = Err("below_clock_resolution");
    let cost = cost_of_100_frames(|_| unseen);
    let cost = cost.map(|c| (c.frames, c.cpu_ms, c.gpu_frames, c.gpu_ms));
    assert_eq!(cost, Some((100, unseen, 100, unseen)));
    let mut session = Session::new(0);
    for _ in 0..600 {
        session.advance(16.0, 0.0);
        session.record_frame(RenderedFrame {
            gpu: gpu(0.0, 1),
            ..RenderedFrame::default()
        });
    }
    assert_eq!((session.cpu_ms, session.readings.gpu_ms), (unseen, unseen));
    for metric in [Metric::Cpu, Metric::Gpu] {
        let total = total(&session.history, metric);
        assert_eq!((total.count, total.mean()), (0, None), "{metric:?}");
        assert_eq!(session.history.cause(metric), unseen.err());
    }
}

#[test]
fn costs_settle_again_after_a_gap_and_restart_when_conditions_change() {
    let mut costs = CostTable::default();
    let settings = Settings::default();
    let next = cost_frames(&mut costs, settings, 0, vec![(1.0, NO_GPU); SETTLE + 5]);
    cost_frames(&mut costs, settings, next + 9, vec![(50.0, NO_GPU); SETTLE]);
    assert_eq!(costs.get(settings).map(|c| c.cpu_ms), Some(Ok(1.0)));
    let conditions = CostConditions {
        model: Some(4),
        ..CostConditions::default()
    };
    let frame = FrameCost {
        frame_index: 0,
        dt_ms: 20.0,
        cpu_ms: Ok(1.0),
        gpu: NO_GPU,
    };
    costs.record(settings, conditions, frame);
    assert_eq!(costs.get(settings), None);
}

fn columns(history: &History, metric: Metric, group: usize) -> Vec<Bucket> {
    let mut columns = Vec::new();
    history.columns(metric, group, &mut columns);
    columns
}

fn total(history: &History, metric: Metric) -> Bucket {
    history.columns(metric, 1, &mut Vec::new())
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
    columns(history, Metric::Cpu, group)
        .into_iter()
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
            let high = columns(&history, Metric::Cpu, group)
                .iter()
                .filter(|bucket| bucket.max > 49.0)
                .count();
            let spanned = if hz == 60 { 1..=2 } else { 1..=1 };
            assert!(spanned.contains(&high), "{hz} Hz group {group}");
        }
        let total = total(&history, Metric::Cpu);
        assert_eq!((total.min, total.max), (1.0, 50.0));
        assert!(total.mean().is_some_and(|mean| mean < 2.0));
    }
}

#[test]
fn grouped_columns_keep_every_bucket_of_the_window() {
    let history = run(60, 20, |_| 1.0);
    for group in [1, 2, 3, 4, 5, 6] {
        let columns = columns(&history, Metric::Cpu, group);
        assert_eq!(columns.len(), HISTORY_BUCKETS / group);
        let kept: u32 = columns.iter().map(|bucket| bucket.count).sum();
        let missing = total(&history, Metric::Cpu).count - kept;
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
        let total = total(&session.history, metric);
        assert!(total.min > 1.9 && total.max < 17.0, "{total:?}");
        let columns = columns(&session.history, metric, 1);
        let first = columns.iter().position(|b| b.count > 0).unwrap_or(0);
        let holes = columns[first..].iter().filter(|b| b.count == 0).count();
        assert!((178..=180).contains(&holes), "{holes} holes");
    }
}

#[test]
fn a_time_that_is_undefined_infinite_or_negative_spoils_no_statistic() {
    let run = |poison: Option<f32>| {
        let mut session = Session::new(0);
        for _ in 0..600 {
            session.advance(16.0, 1.0);
        }
        if let Some(poison) = poison {
            session.advance(poison, poison);
            assert!(session.cpu_ms.is_err(), "{poison}");
            assert!(
                (0.0..=WINDOW_MS).contains(&session.elapsed_ms()),
                "{poison}"
            );
        }
        for _ in 0..15_000 {
            session.advance(4.0, 1.0);
        }
        session
    };
    let control = run(None);
    for poison in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0e9, 0.0] {
        let session = run(Some(poison));
        let stats = |session: &Session| session.frame_times.fps_stats();
        assert_eq!(stats(&session), stats(&control), "{poison}");
        for metric in [Metric::FramePeriod, Metric::Cpu] {
            let total = |session: &Session| total(&session.history, metric);
            assert_eq!(total(&session), total(&control), "{poison} {metric:?}");
        }
        assert!(session.clock.frames.abs_diff(control.clock.frames) <= 1);
        assert_eq!(session.clock.dropped, 0, "{poison}");
    }
}

#[test]
fn the_first_frame_and_missing_readings_are_not_drawn() {
    let mut session = Session::new(0);
    session.advance(0.0, 0.0);
    session.advance(PAUSE_MS, 0.0);
    assert_eq!(total(&session.history, Metric::FramePeriod).count, 0);
    session.readings.gpu_ms = Err("unsupported");
    session.readings.audio_load_percent = Ok(f32::NAN);
    session.readings.audio_rate_kbit_s = Ok(192.0);
    session.advance(10.0, 1.0);
    let history = &session.history;
    assert_eq!(total(history, Metric::Gpu).mean(), None);
    assert_eq!(history.cause(Metric::Gpu), Some("unsupported"));
    assert_eq!(total(history, Metric::AudioLoad).mean(), None);
    assert!(history.cause(Metric::AudioLoad).is_some());
    assert_eq!(total(history, Metric::AudioRate).mean(), Some(192.0));
    assert_eq!(history.cause(Metric::AudioRate), None);
    assert_eq!(total(history, Metric::FramePeriod).mean(), Some(10.0));
}

#[test]
fn each_reading_fills_its_own_series() {
    let mut session = Session::new(0);
    session.advance(16.0, 1.0);
    session.readings = Readings {
        gpu_ms: Ok(0.5),
        audio_load_percent: Ok(3.0),
        audio_rate_kbit_s: Ok(192.0),
        module_memory_mib: Ok(33.0),
        gpu_memory_mib: Ok(12.0),
        refresh_hz: Ok(50.0),
    };
    session.advance(20.0, 2.0);
    for (metric, expected) in [
        (Metric::FramePeriod, 20.0),
        (Metric::Cpu, 2.0),
        (Metric::Gpu, 0.5),
        (Metric::AudioLoad, 3.0),
        (Metric::AudioRate, 192.0),
        (Metric::ModuleMemory, 33.0),
        (Metric::GpuMemory, 12.0),
        (Metric::DroppedFrames, 0.0),
        (Metric::MissedRefreshes, 0.0),
    ] {
        let mean = total(&session.history, metric).mean();
        assert_eq!(mean, Some(expected), "{metric:?}");
    }
}

#[test]
fn dropped_ds_frames_are_summed_once() {
    let mut session = Session::new(0);
    session.advance(16.0, 1.0);
    session.advance(500.0, 1.0);
    session.advance(16.0, 1.0);
    let dropped = session.clock.dropped;
    assert!(dropped > 20);
    let total = total(&session.history, Metric::DroppedFrames);
    assert!((total.sum - dropped as f32).abs() < f32::EPSILON);
}
