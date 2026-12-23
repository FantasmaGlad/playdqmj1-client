use playdqmj1_audio::{OutputReport, OutputState};
use playdqmj1_engine::contract::copy_snapshot_json;
use playdqmj1_engine::diagnostics::{
    AudioRates, AudioStats, DebugSnapshot, FpsStats, GpuMemoryStats, GpuReport, Measure,
    ModelStats, RomStats, SurfaceStats, SynthesisLoad, cause,
};
use playdqmj1_engine::{
    DrawnPicture, FrameRate, PlatformReport, ResolutionReport, Scale, Session, SettingChange,
    Settings, VsyncMode, timing_id,
};
use playdqmj1_gfx::{
    SurfaceCounters, TimingState, backend_id, present_mode_id, select_present_mode, wgpu,
};
use serde_json::Value;

use crate::schema::{assert_valid, schema};
use crate::session::{presented_report, probe_report};

fn measured_platform() -> PlatformReport {
    PlatformReport {
        target: "wasm32",
        cpu_scope: "tick_frame",
        gpu: Some(GpuReport {
            backend: String::from("webgpu"),
            adapter: String::from("GPU \"Test\""),
            gpu_ms: Some(0.75),
            timing: "timestamp_query",
            memory: GpuMemoryStats {
                textures: 3,
                allocated_bytes: 3_686_512,
            },
            counters: SurfaceCounters {
                skipped: 0,
                reconfigured: 1,
            },
        }),
        present_mode: Ok("fifo"),
        unlocked_mode: Ok("mailbox"),
        surface: Some(SurfaceStats {
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
        }),
        refresh_mhz: Some(59_951),
        memory_bytes: Some(33_554_432),
    }
}

fn measured_snapshot(fps: Measure<FpsStats>) -> DebugSnapshot {
    DebugSnapshot {
        version: "0.1.0+abcdef0",
        instance_id: 0,
        frame_index: 120,
        measured_frame: Ok(119),
        frame_pauses: 1,
        rom_region: "eur",
        rom: Ok(RomStats {
            sha256_prefix: Ok(String::from("9c6295eb")),
            files: 2_048,
            indexed_files: 1_024,
            rejected_blobs: Ok(3),
        }),
        fps,
        cpu_ms: Ok(1.25),
        acquire_wait_ms: Ok(14.5),
        present_wait_ms: Ok(0.125),
        picture: Ok(DrawnPicture {
            drawn: (2_560, 1_440),
            samples: 4,
            shown: (1_280, 720),
        }),
        resolution: ResolutionReport {
            scale: Ok(Scale::Double),
            target_ms: Ok(16.68),
            stable: FrameRate::new(480).ok_or(cause::OTHER_LIMIT),
            ..ResolutionReport::default()
        },
        draw_calls: Ok(1),
        triangles: Ok(4_096),
        overlay_triangles: Ok(640),
        ds_frames: 120,
        ds_frames_dropped: 3,
        model: Ok(ModelStats {
            path: String::from("data/model.nsbmd"),
            triangles: 4_096,
            textures: 4,
            camera_target: [1.0, 2.0, 3.0],
            ignored_commands: 5,
            textures_missing: 6,
            textures_failed: 7,
        }),
        settings: Settings::default().with(SettingChange::Vsync(VsyncMode::Unlocked)),
        texture_filter: "linear",
        audio: Ok(AudioStats {
            sseq_id: Ok(1),
            sbnk_id: Ok(1),
            active_channels: 8,
            sample_rate: 48_000,
            output_underruns: Ok(2),
            interpolation: "windowed_sinc",
            pan_law: "equal_power",
            modulation: true,
            rejected_waves: 8,
            rejected_instruments: 9,
            missed_notes: 10,
            missing_waves: 12,
            lost_notes: 13,
            stolen_voices: 14,
            sequence_players: 15,
            stream_players: 4,
        }),
        audio_output: OutputReport {
            load: Ok(SynthesisLoad {
                mean_ppm: 3_100,
                max_ppm: 12_500,
            }),
            latency_us: Ok(21_340),
            ..OutputReport::without_measures(OutputState::Live)
        },
        audio_volume_percent: Ok(85),
        audio_rates: Ok(AudioRates {
            output_bits_per_second: 3_072_000,
            source_bits_per_second: 267_432,
        }),
        audio_rejected_commands: Ok(11),
        platform: measured_platform(),
    }
}

const FULL_FPS: FpsStats = FpsStats {
    mean: Ok(48.0),
    instant: Ok(50.0),
    min: 20.0,
    one_percent_low: Some(40.0),
    point_one_percent_low: Some(30.0),
    median_ms: 16.66,
    jitter_ms: Ok(0.25),
    samples: 1_200,
};

pub fn assert_gaps_match_nulls(json: &str) -> Result<usize, String> {
    assert_valid("debug_snapshot", json)?;
    let value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let fields = value.as_object().ok_or("snapshot must be an object")?;
    let nulls: Vec<&str> = fields
        .iter()
        .filter(|(_, value)| value.is_null())
        .map(|(key, _)| key.as_str())
        .collect();
    let gaps = value.get("unavailable").and_then(Value::as_array);
    let mut named: Vec<&str> = gaps
        .into_iter()
        .flatten()
        .filter_map(|gap| gap.get("field").and_then(Value::as_str))
        .collect();
    named.sort_unstable();
    let mut sorted = nulls.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, named, "each null needs exactly one cause");
    Ok(nulls.len())
}

#[test]
fn a_fully_measured_snapshot_matches_the_schema_without_a_gap() -> Result<(), String> {
    let json = measured_snapshot(Ok(FULL_FPS)).to_json();
    assert_eq!(assert_gaps_match_nulls(&json)?, 0);
    assert_valid("ui_event", &copy_snapshot_json(&json))?;
    for expected in [
        "\"rom_region\":\"eur\"",
        "\"measured_frame\":119",
        "\"quality_preset\":\"ultra\"",
        "\"vsync_mode\":\"unlocked\"",
        "\"ds_frames_dropped\":3",
        "\"present_mode\":\"fifo\"",
        "\"refresh_hz\":59.951",
        "\"gpu_adapter\":\"GPU \\\"Test\\\"\"",
        "\"acquire_wait_ms\":14.500",
        "\"present_wait_ms\":0.125",
        "\"gpu_ms\":0.750",
        "\"gpu_timing\":\"timestamp_query\"",
        "\"drawn_width\":2560",
        "\"drawn_height\":1440",
        "\"drawn_samples\":4",
        "\"shown_width\":1280",
        "\"shown_height\":720",
        "\"render_percent\":200",
        "\"stable_fps\":480",
        "\"fps_mean\":48.00",
        "\"auto_target_ms\":16.680",
        "\"render_resolution\":\"auto\"",
        "\"draw_calls\":1",
        "\"gpu_allocated_bytes\":3686512",
        "\"audio_underruns\":2",
        "\"texture_filter\":\"linear\"",
        "\"audio_interpolation\":\"windowed_sinc\"",
        "\"audio_modulation\":true",
        "\"rom_rejected_blobs\":3",
        "\"model_ignored_commands\":5",
        "\"model_textures_missing\":6",
        "\"model_textures_failed\":7",
        "\"audio_rejected_waves\":8",
        "\"audio_rejected_instruments\":9",
        "\"audio_missed_notes\":10",
        "\"audio_rejected_commands\":11",
        "\"audio_missing_waves\":12",
        "\"audio_lost_notes\":13",
        "\"audio_stolen_voices\":14",
        "\"audio_sequence_players\":15",
        "\"audio_stream_players\":4",
        "\"audio_output\":\"live\"",
        "\"audio_volume_percent\":85",
        "\"audio_load_percent\":0.3100",
        "\"audio_load_max_percent\":1.2500",
        "\"audio_latency_ms\":21.340",
        "\"audio_source_kbit_s\":267.4",
        "\"audio_output_kbit_s\":3072.0",
        "\"wasm_memory_bytes\":33554432",
        "\"camera_target\":[1.000,2.000,3.000]",
    ] {
        assert!(json.contains(expected), "{expected} missing from {json}");
    }
    Ok(())
}

#[test]
fn every_scale_and_every_rate_the_engine_holds_fits_the_schema() -> Result<(), String> {
    let check = |scale, rate| {
        let mut snapshot = measured_snapshot(Ok(FULL_FPS));
        snapshot.resolution.scale = Ok(scale);
        snapshot.resolution.stable = FrameRate::new(rate).ok_or(cause::OTHER_LIMIT);
        assert_valid("debug_snapshot", &snapshot.to_json())
    };
    for scale in Scale::ALL {
        check(scale, 60)?;
    }
    for rate in [30, 59, 9_999] {
        check(Scale::Whole, rate)?;
    }
    let json = measured_snapshot(Ok(FULL_FPS)).to_json();
    for (field, value) in [
        ("\"stable_fps\":480", "\"stable_fps\":29"),
        ("\"stable_fps\":480", "\"stable_fps\":10000"),
        ("\"render_percent\":200", "\"render_percent\":125"),
    ] {
        assert!(json.contains(field), "{json}");
        let wrong = json.replace(field, value);
        assert!(assert_valid("debug_snapshot", &wrong).is_err(), "{value}");
    }
    Ok(())
}

#[test]
fn missing_measurements_serialize_as_null_with_their_cause() -> Result<(), String> {
    let mut snap = measured_snapshot(Err(cause::NO_FRAME));
    if let Some(gpu) = snap.platform.gpu.as_mut() {
        (gpu.gpu_ms, gpu.timing) = (None, cause::UNSUPPORTED);
    }
    snap.draw_calls = Err(cause::NO_MODEL);
    snap.resolution.scale = Err(cause::CONSOLE_PICTURE);
    snap.resolution.stable = Err(cause::FOLLOWS_SCREEN);
    snap.resolution.target_ms = Err(cause::FIXED_RESOLUTION);
    snap.triangles = Err(cause::NO_MODEL);
    snap.platform.surface = None;
    if let Ok(audio) = snap.audio.as_mut() {
        audio.output_underruns = Err(cause::NOT_REPORTED);
    }
    snap.platform.target = "native";
    snap.platform.memory_bytes = None;
    snap.model = Err(cause::NO_MODEL);
    snap.cpu_ms = Ok(f32::NAN);
    let json = snap.to_json();
    assert_gaps_match_nulls(&json)?;
    for expected in [
        "\"fps_instant\":null",
        "\"gpu_ms\":null",
        "\"gpu_timing\":\"unsupported\"",
        "\"draw_calls\":null",
        "\"triangles\":null",
        "\"width\":null",
        "\"audio_underruns\":null",
        "\"wasm_memory_bytes\":null",
        "\"camera_target\":null",
        "{\"field\":\"gpu_ms\",\"cause\":\"unsupported\"}",
        "{\"field\":\"stable_fps\",\"cause\":\"follows_screen\"}",
        "\"fps_mean\":null",
        "{\"field\":\"render_percent\",\"cause\":\"console_picture\"}",
        "{\"field\":\"auto_target_ms\",\"cause\":\"fixed_resolution\"}",
        "{\"field\":\"cpu_ms\",\"cause\":\"not_finite\"}",
        "{\"field\":\"wasm_memory_bytes\",\"cause\":\"native_target\"}",
    ] {
        assert!(json.contains(expected), "{expected} missing from {json}");
    }
    snap.platform = probe_report();
    let without_gpu = snap.to_json();
    assert_gaps_match_nulls(&without_gpu)?;
    for expected in [
        "\"gpu_allocated_bytes\":null",
        "\"present_mode\":null",
        "{\"field\":\"gpu_ms\",\"cause\":\"no_surface\"}",
    ] {
        assert!(without_gpu.contains(expected), "{expected}: {without_gpu}");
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
    Ok(())
}

#[test]
fn a_time_below_the_clock_resolution_is_null_with_its_cause_and_never_zero() -> Result<(), String> {
    let mut session = Session::new(0);
    for _ in 0..10 {
        session.advance(16.0, 0.0);
    }
    let mut report = presented_report();
    if let Some(gpu) = report.gpu.as_mut() {
        (gpu.gpu_ms, gpu.timing) = (Some(0.0), "timestamp_query");
    }
    let mut snapshot = session.snapshot(report);
    snapshot.audio_output = OutputReport {
        load: Ok(SynthesisLoad {
            mean_ppm: 0,
            max_ppm: 1,
        }),
        latency_us: Ok(0),
        ..snapshot.audio_output
    };
    let json = snapshot.to_json();
    assert_gaps_match_nulls(&json)?;
    for field in [
        "cpu_ms",
        "gpu_ms",
        "frame_jitter_ms",
        "audio_load_percent",
        "audio_latency_ms",
    ] {
        let gap = format!("{{\"field\":\"{field}\",\"cause\":\"below_clock_resolution\"}}");
        assert!(json.contains(&gap), "{gap} missing from {json}");
    }
    assert!(json.contains("\"audio_load_max_percent\":0.0001"));
    Ok(())
}

#[test]
fn a_refresh_rate_the_system_left_unspecified_is_absent() -> Result<(), String> {
    let mut snapshot = measured_snapshot(Ok(FULL_FPS));
    for (mhz, expected) in [
        (Some(143_998), Ok(143.998)),
        (Some(1_001), Ok(1.001)),
        (Some(1_000), Err(cause::NOT_REPORTED)),
        (Some(0), Err(cause::NOT_REPORTED)),
        (None, Err(cause::NOT_EXPOSED)),
    ] {
        snapshot.platform.refresh_mhz = mhz;
        assert_eq!(snapshot.platform.refresh_hz(), expected, "{mhz:?}");
        let gaps = assert_gaps_match_nulls(&snapshot.to_json())?;
        assert_eq!(gaps, usize::from(expected.is_err()), "{mhz:?}");
    }
    Ok(())
}

#[test]
fn unreported_audio_serializes_every_audio_field_as_null() -> Result<(), String> {
    let mut snap = measured_snapshot(Ok(FULL_FPS));
    snap.audio = Err(cause::NO_AUDIO_REPORT);
    snap.audio_volume_percent = Err(cause::NO_AUDIO_REPORT);
    snap.audio_output = OutputReport::default();
    snap.audio_rates = Err(cause::NO_AUDIO_REPORT);
    let json = snap.to_json();
    assert_gaps_match_nulls(&json)?;
    for key in [
        "audio_sseq_id",
        "audio_sbnk_id",
        "audio_active_channels",
        "audio_sample_rate",
        "audio_underruns",
        "audio_interpolation",
        "audio_pan_law",
        "audio_modulation",
        "audio_missing_waves",
        "audio_lost_notes",
        "audio_stolen_voices",
        "audio_sequence_players",
        "audio_stream_players",
        "audio_volume_percent",
        "audio_load_percent",
        "audio_load_max_percent",
        "audio_latency_ms",
        "audio_source_kbit_s",
        "audio_output_kbit_s",
    ] {
        let expected = format!("\"{key}\":null");
        assert!(json.contains(&expected), "{expected} missing from {json}");
    }
    Ok(())
}

#[test]
fn schema_lists_exactly_the_snapshot_causes() -> Result<(), String> {
    let causes = listed("/$defs/unavailable_field/properties/cause/enum")?;
    let every: Vec<&str> = cause::snapshot().collect();
    assert_eq!(causes, ids(&every));
    Ok(())
}

fn listed(pointer: &str) -> Result<Vec<Option<String>>, String> {
    let root = schema()?;
    let values = root.pointer(pointer).and_then(Value::as_array);
    let values = values.ok_or_else(|| format!("no list at {pointer}"))?;
    let ids = values.iter().map(|value| value.as_str().map(str::to_owned));
    Ok(ids.collect())
}

fn ids(expected: &[&str]) -> Vec<Option<String>> {
    let ids = expected.iter().map(|id| Some((*id).to_owned()));
    ids.collect()
}

#[test]
fn the_schema_lists_every_gpu_backend_and_every_timing_state() -> Result<(), String> {
    use wgpu::Backend::{BrowserWebGpu, Dx12, Gl, Metal, Noop, Vulkan};
    let backends = [BrowserWebGpu, Vulkan, Metal, Dx12, Gl, Noop].map(backend_id);
    let mut every = vec!["webgpu", "webgl2"];
    every.extend(&backends[1..]);
    assert_eq!(backends[0], every[0]);
    assert_eq!(
        listed("/$defs/gpu_summary/properties/backend/enum")?,
        ids(&every)
    );
    let mut nullable = ids(&every);
    nullable.push(None);
    let snapshot = "/$defs/debug_snapshot/properties";
    assert_eq!(listed(&format!("{snapshot}/gpu_backend/enum"))?, nullable);
    let states = [
        TimingState::Measured,
        TimingState::Pending,
        TimingState::Unsupported,
        TimingState::Failed,
    ]
    .map(timing_id);
    let mut every = states.to_vec();
    every.push(cause::NO_SURFACE);
    assert_eq!(listed(&format!("{snapshot}/gpu_timing/enum"))?, ids(&every));
    Ok(())
}

#[test]
fn a_failed_gpu_measure_is_null_with_the_cause_failed() -> Result<(), String> {
    let mut snapshot = measured_snapshot(Ok(FULL_FPS));
    if let Some(gpu) = snapshot.platform.gpu.as_mut() {
        (gpu.gpu_ms, gpu.timing) = (None, timing_id(TimingState::Failed));
    }
    let json = snapshot.to_json();
    assert_eq!(assert_gaps_match_nulls(&json)?, 1);
    assert!(json.contains("\"gpu_timing\":\"failed\""), "{json}");
    assert!(json.contains("{\"field\":\"gpu_ms\",\"cause\":\"failed\"}"));
    Ok(())
}

#[test]
fn the_schema_lists_every_present_mode_a_surface_can_select() -> Result<(), String> {
    use wgpu::PresentMode::{Fifo, Immediate, Mailbox};
    let caps = |present_modes: &[wgpu::PresentMode]| wgpu::SurfaceCapabilities {
        present_modes: present_modes.to_vec(),
        ..wgpu::SurfaceCapabilities::default()
    };
    let every = caps(&[Fifo, Immediate, Mailbox]);
    let selected = [
        select_present_mode(&every, false),
        select_present_mode(&every, true),
        select_present_mode(&caps(&[Fifo, Mailbox]), true),
        select_present_mode(&caps(&[Fifo]), true),
    ]
    .map(present_mode_id);
    assert_eq!(selected, ["fifo", "immediate", "mailbox", "fifo"]);
    let mut nullable = ids(&selected[..3]);
    nullable.push(None);
    let modes = listed("/$defs/debug_snapshot/properties/present_mode/enum")?;
    assert_eq!(modes, nullable);
    Ok(())
}
