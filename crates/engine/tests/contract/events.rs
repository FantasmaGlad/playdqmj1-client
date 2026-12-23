use serde_json::Value;

use playdqmj1_engine::contract::{
    PointerTarget, open_rom_json, setting_changed_json, settings_json,
};
use playdqmj1_engine::diagnostics::report::gpu_json;
use playdqmj1_engine::{
    DisplayMode, FrameLimit, MasterVolume, ModelSummary, PictureFormat, QualityPreset, Resolution,
    RomSummary, Scale, SettingChange, SettingKind, Settings, VsyncMode,
};

use crate::pattern::matches;
use crate::schema::{assert_valid, definition, enum_ids, schema};

#[test]
fn schema_enums_list_exactly_the_engine_ids() -> Result<(), String> {
    let root = schema()?;
    let listed = SettingKind::ALL.into_iter();
    for kind in listed.filter(|kind| ![SettingKind::Format, SettingKind::Limit].contains(kind)) {
        let engine: Vec<String> = kind
            .changes()
            .iter()
            .map(|c| c.value_id().to_string())
            .collect();
        assert_eq!(enum_ids(&root, kind.id())?, engine, "{}", kind.id());
    }
    let targets = PointerTarget::ALL.map(PointerTarget::id);
    assert_eq!(enum_ids(&root, "pointer_target")?, targets);
    Ok(())
}

#[test]
fn every_setting_combination_and_change_event_matches_the_schema() -> Result<(), String> {
    for display in DisplayMode::ALL {
        for quality in QualityPreset::ALL {
            for vsync in VsyncMode::ALL {
                let settings = Settings {
                    display,
                    format: PictureFormat::Window,
                    quality,
                    resolution: Resolution::Fixed(Scale::TwoThirds),
                    vsync,
                    limit: FrameLimit::DsNative,
                    volume: MasterVolume::MUTE,
                };
                assert_valid("settings", &settings_json(&settings))?;
            }
        }
    }
    let widest = PictureFormat::from_id("99:25").ok_or("99:25")?;
    assert_valid(
        "ui_event",
        &setting_changed_json(SettingChange::Format(widest)),
    )?;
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
fn a_changed_value_must_belong_to_its_setting() -> Result<(), String> {
    let event = |setting: &str, value: &str| {
        format!("{{\"event\":\"setting_changed\",\"setting\":\"{setting}\",\"value\":\"{value}\"}}")
    };
    assert_valid("ui_event", &event("display_mode", "adaptive"))?;
    for (setting, value) in [
        ("display_mode", "ultra"),
        ("quality_preset", "auto"),
        ("render_resolution", "125"),
        ("render_resolution", "100%"),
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
fn the_schema_accepts_the_formats_and_the_limits_that_the_engine_accepts() -> Result<(), String> {
    let root = schema()?;
    let pattern = |name| {
        let pattern = definition(&root, name)?.get("pattern");
        let pattern = pattern.and_then(Value::as_str);
        pattern.ok_or_else(|| format!("{name} has no pattern"))
    };
    let (format, limit) = (pattern("picture_format")?, pattern("frame_limit")?);
    let ratios = (0..=100).flat_map(|w| (0..=100).map(move |h| format!("{w}:{h}")));
    let names = ["auto", "window", "Auto", "04:3", "4:03", "4", ":", ""];
    for id in ratios.chain(names.map(String::from)) {
        let is_known = PictureFormat::from_id(&id).is_some();
        assert_eq!(matches(format, &id), is_known, "{id}");
    }
    let rates = (0..=10_001).map(|rate| rate.to_string());
    let names = ["ds", "stable", "unlimited", "Stable", "060", "+60", ""];
    for id in rates.chain(names.map(String::from)) {
        let is_known = FrameLimit::from_id(&id).is_some();
        assert_eq!(matches(limit, &id), is_known, "{id}");
    }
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
