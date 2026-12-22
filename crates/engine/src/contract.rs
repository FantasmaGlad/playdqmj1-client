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
    JsonObject::new()
        .string("event", "setting_changed")
        .string("setting", change.kind().id())
        .string("value", change.value_id())
        .finish()
}

pub fn open_rom_json() -> String {
    JsonObject::new().string("event", "open_rom").finish()
}

pub fn copy_snapshot_json(snapshot_json: &str) -> String {
    JsonObject::new()
        .string("event", "copy_snapshot")
        .raw("snapshot", snapshot_json)
        .finish()
}
