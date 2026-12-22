use playdqmj1_engine::contract::{open_rom_json, setting_changed_json, settings_json};
use playdqmj1_engine::diagnostics::report::gpu_json;
use playdqmj1_engine::{
    DisplayMode, FrameLimit, MasterVolume, ModelSummary, PictureFormat, QualityPreset, Resolution,
    RomSummary, Scale, SettingChange, SettingKind, Settings, VsyncMode,
};

use crate::schema::{assert_valid, enum_ids, schema};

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
