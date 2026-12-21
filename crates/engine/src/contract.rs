use crate::diagnostics::JsonObject;
use crate::settings::{SettingChange, SettingKind, Settings};

pub const CONTRACT_VERSION: u32 = 0;

pub fn settings_json(settings: &Settings) -> String {
    SettingKind::ALL
        .into_iter()
        .fold(JsonObject::new(), |json, kind| {
            json.string(kind.id(), settings.value_id(kind))
        })
        .finish()
}

pub fn setting_changed_json(change: SettingChange) -> String {
    let (kind, value) = match change {
        SettingChange::Display(mode) => (SettingKind::Display, mode.id()),
        SettingChange::Quality(preset) => (SettingKind::Quality, preset.id()),
        SettingChange::Vsync(mode) => (SettingKind::Vsync, mode.id()),
    };
    JsonObject::new()
        .string("event", "setting_changed")
        .string("setting", kind.id())
        .string("value", value)
        .finish()
}

pub fn copy_snapshot_json(snapshot_json: &str) -> String {
    JsonObject::new()
        .string("event", "copy_snapshot")
        .raw("snapshot", snapshot_json)
        .finish()
}
