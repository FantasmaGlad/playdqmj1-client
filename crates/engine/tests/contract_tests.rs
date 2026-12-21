use std::path::Path;

use playdqmj1_audio::AudioPlayer;
use playdqmj1_engine::contract::{copy_snapshot_json, setting_changed_json, settings_json};
use playdqmj1_engine::diagnostics::report::gpu_json;
use playdqmj1_engine::{
    DisplayMode, ModelSummary, PlatformReport, QualityPreset, RomSummary, Session, SettingChange,
    SettingKind, Settings, VsyncMode,
};
use serde_json::{Map, Value};

const SCHEMA: &str = include_str!("../../../schema/contract-v0.schema.json");
const ROM: &str = "../../../roms/eur/dqmj1-eur.nds";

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

fn probe_report() -> PlatformReport {
    PlatformReport {
        target: "native",
        cpu_scope: "rom_probe",
        gpu: None,
        surface: None,
        memory_bytes: None,
    }
}

#[test]
fn schema_enums_list_exactly_the_engine_ids() -> Result<(), String> {
    let root = schema()?;
    let ids = |values: Vec<&str>| values.into_iter().map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(
        enum_ids(&root, "display_mode")?,
        ids(DisplayMode::ALL.iter().map(|v| v.id()).collect())
    );
    assert_eq!(
        enum_ids(&root, "quality_preset")?,
        ids(QualityPreset::ALL.iter().map(|v| v.id()).collect())
    );
    assert_eq!(
        enum_ids(&root, "vsync_mode")?,
        ids(VsyncMode::ALL.iter().map(|v| v.id()).collect())
    );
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
                };
                assert_valid("settings", &settings_json(&settings))?;
                for kind in SettingKind::ALL {
                    let change = settings.cycled(kind, true);
                    assert_valid("ui_event", &setting_changed_json(change))?;
                }
            }
        }
    }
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
    assert_valid("debug_snapshot", &snapshot)?;
    assert_valid("ui_event", &copy_snapshot_json(&snapshot))?;
    assert!(assert_valid("debug_snapshot", "{\"version\":\"x\"}").is_err());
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
fn real_eur_rom_session_reports_match_the_schema() -> Result<(), String> {
    let rom_path = Path::new(ROM);
    if !rom_path.exists() {
        return Ok(());
    }
    let bytes = std::fs::read(rom_path).map_err(|e| e.to_string())?;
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
    session.advance(16.7, 1.0);
    let snapshot = session.snapshot(probe_report());
    assert!(snapshot.audio.is_some_and(|a| a.sseq_id.is_some()));
    assert_valid("debug_snapshot", &snapshot.to_json())
}
