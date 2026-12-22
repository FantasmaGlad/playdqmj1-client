use playdqmj1_audio::{AudioPlayer, OutputReport, OutputState};
use playdqmj1_engine::contract::{
    copy_snapshot_json, open_rom_json, setting_changed_json, settings_json,
};
use playdqmj1_engine::diagnostics::report::gpu_json;
use playdqmj1_engine::diagnostics::{
    AudioRates, AudioStats, DebugSnapshot, FpsStats, GpuMemoryStats, GpuReading, GpuReport,
    Measure, ModelStats, Reading, RomStats, SurfaceStats, SynthesisLoad, cause,
};
use playdqmj1_engine::{
    DisplayMode, FrameStats, MasterVolume, ModelSummary, PlatformReport, QualityPreset,
    RenderedFrame, RomSummary, Session, SettingChange, SettingKind, Settings, VsyncMode,
};
use playdqmj1_gfx::{DrawStats, SurfaceCounters, present_mode_id, select_present_mode, wgpu};
use serde_json::{Map, Value};

const SCHEMA: &str = include_str!("../../../schema/contract-v0.schema.json");

fn schema() -> Result<Value, String> {
    serde_json::from_str(SCHEMA).map_err(|e| e.to_string())
}

fn definition<'a>(root: &'a Value, name: &str) -> Result<&'a Value, String> {
    root.pointer(&format!("/$defs/{name}"))
        .ok_or_else(|| format!("schema has no definition {name}"))
}

fn resolve<'a>(root: &'a Value, node: &'a Value) -> Result<&'a Value, String> {
    match node.get("$ref").and_then(Value::as_str) {
        Some(reference) => {
            let pointer = reference
                .strip_prefix('#')
                .ok_or_else(|| format!("external reference {reference}"))?;
            root.pointer(pointer)
                .ok_or_else(|| format!("dangling reference {reference}"))
        }
        None => Ok(node),
    }
}

fn type_matches(expected: &str, value: &Value) -> bool {
    match expected {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "integer" => value.is_u64() || value.is_i64(),
        "number" => value.is_number(),
        _ => false,
    }
}

fn check_type(node: &Value, value: &Value, path: &str) -> Result<(), String> {
    let Some(kind) = node.get("type") else {
        return Ok(());
    };
    let allowed: Vec<&str> = match kind {
        Value::String(one) => vec![one.as_str()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        _ => return Err(format!("{path}: malformed type")),
    };
    if allowed.iter().any(|t| type_matches(t, value)) {
        Ok(())
    } else {
        Err(format!("{path}: {value} is not {allowed:?}"))
    }
}

fn check_scalar(node: &Value, value: &Value, path: &str) -> Result<(), String> {
    if let Some(options) = node.get("enum").and_then(Value::as_array)
        && !options.contains(value)
    {
        return Err(format!("{path}: {value} not in {options:?}"));
    }
    if let (Some(min), Some(number)) = (node.get("minimum").and_then(Value::as_f64), value.as_f64())
        && number < min
    {
        return Err(format!("{path}: {number} below {min}"));
    }
    if let (Some(pattern), Some(text)) =
        (node.get("pattern").and_then(Value::as_str), value.as_str())
        && !hex_prefix_pattern_matches(pattern, text)
    {
        return Err(format!("{path}: {text} does not match {pattern}"));
    }
    Ok(())
}

fn hex_prefix_pattern_matches(pattern: &str, text: &str) -> bool {
    assert_eq!(pattern, "^([0-9a-f]{8}|pending)?$", "unsupported pattern");
    text.is_empty()
        || text == "pending"
        || (text.len() == 8
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

fn check_object(
    root: &Value,
    node: &Value,
    object: &Map<String, Value>,
    path: &str,
) -> Result<(), String> {
    let properties = node.get("properties").and_then(Value::as_object);
    for required in node
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let key = required.as_str().ok_or("malformed required")?;
        if !object.contains_key(key) {
            return Err(format!("{path}: missing {key}"));
        }
    }
    for (key, child) in object {
        match properties.and_then(|p| p.get(key)) {
            Some(child_schema) => validate(root, child_schema, child, &format!("{path}.{key}"))?,
            None if node.get("additionalProperties") == Some(&Value::Bool(false)) => {
                return Err(format!("{path}: unexpected {key}"));
            }
            None => {}
        }
    }
    Ok(())
}

fn check_array(root: &Value, node: &Value, items: &[Value], path: &str) -> Result<(), String> {
    let len = items.len() as u64;
    if node
        .get("minItems")
        .and_then(Value::as_u64)
        .is_some_and(|min| len < min)
        || node
            .get("maxItems")
            .and_then(Value::as_u64)
            .is_some_and(|max| len > max)
    {
        return Err(format!("{path}: {len} items out of bounds"));
    }
    if let Some(item_schema) = node.get("items") {
        for (i, item) in items.iter().enumerate() {
            validate(root, item_schema, item, &format!("{path}[{i}]"))?;
        }
    }
    Ok(())
}

const CHECKED_KEYWORDS: [&str; 12] = [
    "$ref",
    "type",
    "enum",
    "pattern",
    "minimum",
    "items",
    "minItems",
    "maxItems",
    "properties",
    "required",
    "additionalProperties",
    "oneOf",
];

fn check_keywords(node: &Value, path: &str) -> Result<(), String> {
    let Some(keywords) = node.as_object() else {
        return Err(format!("{path}: a schema node must be an object"));
    };
    for (keyword, value) in keywords {
        if !CHECKED_KEYWORDS.contains(&keyword.as_str()) {
            return Err(format!("{path}: keyword {keyword} is not checked"));
        }
        let children: Vec<(&str, &Value)> = match (keyword.as_str(), value) {
            ("$ref", _) if keywords.len() > 1 => {
                return Err(format!("{path}: keywords beside $ref are not checked"));
            }
            ("additionalProperties", Value::Bool(false)) => Vec::new(),
            ("additionalProperties", _) => {
                return Err(format!("{path}: only closed objects are checked"));
            }
            ("properties", Value::Object(map)) => {
                map.iter().map(|(k, v)| (k.as_str(), v)).collect()
            }
            ("oneOf", Value::Array(all)) => all.iter().map(|v| ("oneOf", v)).collect(),
            ("items", item) => vec![("items", item)],
            _ => Vec::new(),
        };
        for (name, child) in children {
            check_keywords(child, &format!("{path}/{name}"))?;
        }
    }
    Ok(())
}

#[test]
fn every_schema_keyword_is_enforced_by_these_tests() -> Result<(), String> {
    let root = schema()?;
    let definitions = root.get("$defs").and_then(Value::as_object);
    for (name, node) in definitions.ok_or("schema has no definitions")? {
        check_keywords(node, name)?;
    }
    for unknown in ["{\"maximum\":3}", "{\"items\":{\"format\":\"date\"}}"] {
        let node: Value = serde_json::from_str(unknown).map_err(|e| e.to_string())?;
        assert!(check_keywords(&node, "node").is_err(), "{unknown}");
    }
    Ok(())
}

fn validate(root: &Value, node: &Value, value: &Value, path: &str) -> Result<(), String> {
    let node = resolve(root, node)?;
    if let Some(branches) = node.get("oneOf").and_then(Value::as_array) {
        let matches = branches
            .iter()
            .filter(|branch| validate(root, branch, value, path).is_ok())
            .count();
        return if matches == 1 {
            Ok(())
        } else {
            Err(format!("{path}: {matches} oneOf branches match"))
        };
    }
    check_type(node, value, path)?;
    check_scalar(node, value, path)?;
    match value {
        Value::Object(object) => check_object(root, node, object, path),
        Value::Array(items) => check_array(root, node, items, path),
        _ => Ok(()),
    }
}

fn assert_valid(name: &str, json: &str) -> Result<(), String> {
    let root = schema()?;
    let value: Value = serde_json::from_str(json).map_err(|e| format!("{e}: {json}"))?;
    validate(&root, definition(&root, name)?, &value, name)
}

fn enum_ids(root: &Value, name: &str) -> Result<Vec<String>, String> {
    let options = definition(root, name)?
        .get("enum")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{name} has no enum"))?;
    Ok(options
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect())
}

const fn probe_report() -> PlatformReport {
    PlatformReport::new("native", "rom_probe")
}

#[test]
fn schema_enums_list_exactly_the_engine_ids() -> Result<(), String> {
    let root = schema()?;
    for kind in SettingKind::ALL {
        let engine: Vec<&str> = kind.changes().iter().map(|c| c.value_id()).collect();
        assert_eq!(enum_ids(&root, kind.id())?, engine, "{}", kind.id());
    }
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
    let root = schema()?;
    let modes = root.pointer("/$defs/debug_snapshot/properties/present_mode/enum");
    let modes = modes.and_then(Value::as_array).ok_or("no mode list")?;
    let listed: Vec<Option<&str>> = modes.iter().map(Value::as_str).collect();
    let expected = [Some("fifo"), Some("immediate"), Some("mailbox"), None];
    assert_eq!(listed, expected);
    Ok(())
}

#[test]
fn every_setting_combination_and_change_event_matches_the_schema() -> Result<(), String> {
    for display in DisplayMode::ALL {
        for quality in QualityPreset::ALL {
            for vsync in VsyncMode::ALL {
                let settings = Settings {
                    display,
                    quality,
                    vsync,
                    volume: MasterVolume::MUTE,
                };
                assert_valid("settings", &settings_json(&settings))?;
            }
        }
    }
    for change in SettingKind::ALL.iter().flat_map(|kind| kind.changes()) {
        assert_valid("ui_event", &setting_changed_json(*change))?;
        let settings = Settings::default().with(*change);
        assert_valid("settings", &settings_json(&settings))?;
    }
    assert_valid("ui_event", &open_rom_json())?;
    assert_eq!(open_rom_json(), "{\"event\":\"open_rom\"}");
    let event = setting_changed_json(SettingChange::Display(DisplayMode::DualWindow));
    assert_eq!(
        event,
        "{\"event\":\"setting_changed\",\"setting\":\"display_mode\",\"value\":\"dual_window\"}"
    );
    Ok(())
}

#[test]
fn unloaded_session_snapshot_and_copy_event_match_the_schema() -> Result<(), String> {
    let mut session = Session::new(0);
    session.advance(16.0, 0.5);
    let snapshot = session.snapshot(probe_report()).to_json();
    assert!(assert_gaps_match_nulls(&snapshot)? > 0);
    assert_valid("ui_event", &copy_snapshot_json(&snapshot))?;
    assert!(assert_valid("debug_snapshot", "{\"version\":\"x\"}").is_err());
    Ok(())
}

fn measured_platform() -> PlatformReport {
    PlatformReport {
        target: "wasm32",
        cpu_scope: "tick_frame",
        gpu: Some(GpuReport {
            backend: String::from("BrowserWebGpu"),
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
            sha256_prefix: String::from("9c6295eb"),
            files: 2_048,
            indexed_files: 1_024,
            rejected_blobs: Ok(3),
        }),
        fps,
        cpu_ms: Ok(1.25),
        acquire_wait_ms: Ok(14.5),
        present_wait_ms: Ok(0.125),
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
            interpolation: "cubic4",
            pan_law: "equal_power",
            modulation: true,
            rejected_waves: 8,
            rejected_instruments: 9,
            missed_notes: 10,
            missing_waves: 12,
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
    instant: Ok(50.0),
    min: 20.0,
    one_percent_low: Some(40.0),
    point_one_percent_low: Some(30.0),
    median_ms: 16.66,
    jitter_ms: Ok(0.25),
    samples: 1_200,
};

fn assert_gaps_match_nulls(json: &str) -> Result<usize, String> {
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
        "\"draw_calls\":1",
        "\"gpu_allocated_bytes\":3686512",
        "\"audio_underruns\":2",
        "\"texture_filter\":\"linear\"",
        "\"audio_interpolation\":\"cubic4\"",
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
fn missing_measurements_serialize_as_null_with_their_cause() -> Result<(), String> {
    let mut snap = measured_snapshot(Err(cause::NO_FRAME));
    if let Some(gpu) = snap.platform.gpu.as_mut() {
        (gpu.gpu_ms, gpu.timing) = (None, cause::UNSUPPORTED);
    }
    snap.draw_calls = Err(cause::NO_MODEL);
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

fn presented_report() -> PlatformReport {
    PlatformReport {
        target: "wasm32",
        cpu_scope: "tick_frame",
        gpu: Some(GpuReport {
            backend: String::from("BrowserWebGpu"),
            adapter: String::new(),
            gpu_ms: None,
            timing: "pending",
            memory: GpuMemoryStats::default(),
            counters: SurfaceCounters::default(),
        }),
        present_mode: Ok("fifo"),
        surface: Some(SurfaceStats {
            width: 1280,
            height: 720,
            dpi_scale: 1.0,
        }),
        refresh_mhz: None,
        memory_bytes: Some(1 << 20),
    }
}

#[test]
fn one_snapshot_groups_the_measures_of_one_frame() -> Result<(), String> {
    let mut session = Session::new(0);
    let stats = |draw_calls| FrameStats {
        scene: Some(DrawStats {
            draw_calls,
            triangles: draw_calls * 10,
        }),
        overlay_triangles: Some(draw_calls),
    };
    let frame = |draw_calls, ms: Reading, acquire_ms| RenderedFrame {
        stats: stats(draw_calls),
        gpu: GpuReading { ms, sample: 0 },
        acquire_ms: Ok(acquire_ms),
    };
    session.advance(0.0, 0.0);
    let first = session.snapshot(presented_report());
    assert_eq!(first.cpu_ms, Err(cause::NO_FRAME));
    assert_eq!(first.draw_calls, Err(cause::NO_FRAME));
    assert_eq!(first.acquire_wait_ms, Err(cause::NO_FRAME));
    session.record_frame(frame(1, Err(cause::PENDING), 7.0));
    session.advance(16.0, 1.5);
    session.record_frame(frame(2, Ok(0.5), 9.0));
    let second = session.snapshot(presented_report());
    assert_eq!(second.frame_index, 2);
    assert_eq!(second.measured_frame, Ok(1));
    assert_eq!((second.cpu_ms, second.draw_calls), (Ok(1.5), Ok(1)));
    assert_eq!(second.acquire_wait_ms, Ok(7.0));
    let gpu = &second.platform;
    assert_eq!(gpu.gpu_ms(), Err(cause::PENDING));
    assert_eq!(
        gpu.gpu().and_then(GpuReport::adapter),
        Err(cause::NOT_EXPOSED)
    );
    assert_eq!(second.model, Err(cause::NO_MODEL));
    assert_eq!(second.rom, Err(cause::NO_ROM));
    assert_gaps_match_nulls(&second.to_json())?;
    Ok(())
}

#[test]
fn a_changed_value_must_belong_to_its_setting() -> Result<(), String> {
    let event = |setting: &str, value: &str| {
        format!("{{\"event\":\"setting_changed\",\"setting\":\"{setting}\",\"value\":\"{value}\"}}")
    };
    assert_valid("ui_event", &event("display_mode", "adaptive"))?;
    for (setting, value) in [
        ("display_mode", "ultra"),
        ("quality_preset", "auto"),
        ("vsync_mode", "adaptive"),
        ("master_volume", "7"),
        ("gamma", "100"),
    ] {
        assert!(
            assert_valid("ui_event", &event(setting, value)).is_err(),
            "{setting} {value}"
        );
    }
    Ok(())
}

#[test]
fn schema_lists_exactly_the_snapshot_causes() -> Result<(), String> {
    let root = schema()?;
    let causes = root.pointer("/$defs/unavailable_field/properties/cause/enum");
    let listed: Vec<&str> = causes
        .and_then(Value::as_array)
        .ok_or("no cause list")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(listed, cause::snapshot().collect::<Vec<&str>>());
    Ok(())
}

#[test]
fn summaries_match_the_schema() -> Result<(), String> {
    let rom = RomSummary {
        region: "eur",
        game_code: String::from("AJRP"),
        files: 1,
        sequences: 2,
    };
    assert_valid("rom_summary", &rom.to_json())?;
    let model = ModelSummary {
        label: String::from("m000b"),
        triangles: 10,
        textures: 1,
    };
    assert_valid("model_summary", &model.to_json())?;
    assert_valid("gpu_summary", &gpu_json("vulkan", "Test \"GPU\""))
}

#[test]
#[ignore = "requires a EUR ROM in PLAYDQMJ1_ROM_EUR"]
fn real_eur_rom_session_reports_match_the_schema() -> Result<(), String> {
    let rom_path = std::env::var_os("PLAYDQMJ1_ROM_EUR")
        .ok_or_else(|| "PLAYDQMJ1_ROM_EUR is not set".to_owned())?;
    let bytes = std::fs::read(&rom_path).map_err(|e| format!("{}: {e}", rom_path.display()))?;
    let mut session = Session::new(0);
    let summary = session
        .load_rom(Box::new(bytes))
        .map_err(|e| e.to_string())?;
    assert_valid("rom_summary", &summary.to_json())?;
    assert_eq!(summary.region, "eur");
    assert!(!session.is_rom_ready());
    assert_valid(
        "debug_snapshot",
        &session.snapshot(probe_report()).to_json(),
    )?;
    assert!(session.finish_loading());
    assert_eq!(session.models().len(), 1_069);
    assert_eq!(session.model_index(), Some(0));
    let model = session.select_model(1).map_err(|e| e.to_string())?;
    assert_valid("model_summary", &model.to_json())?;
    let mut player = AudioPlayer::new(48_000);
    for command in session.drain_audio_commands() {
        player.apply(command);
    }
    let mut pcm = vec![0.0f32; 2_048];
    player.render(&mut pcm);
    let report = player.report();
    assert_eq!(report.rejected_commands, 0);
    session.report_audio(report, Some(0));
    let counters = session.snapshot(probe_report());
    assert!(counters.rom.is_ok_and(|rom| rom.rejected_blobs.is_ok()));
    assert_eq!(counters.audio_rejected_commands, Ok(0));
    session.advance(16.7, 1.0);
    let snapshot = session.snapshot(probe_report());
    assert!(snapshot.audio.is_ok_and(|a| a.sseq_id.is_ok()));
    assert_gaps_match_nulls(&snapshot.to_json())?;
    assert_gaps_match_nulls(&session.snapshot(presented_report()).to_json())?;
    Ok(())
}
