use crate::diagnostics::JsonObject;
use crate::settings::{SettingChange, SettingKind, Settings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerTarget {
    Game,
    MenuWord,
    Menu,
}

impl PointerTarget {
    pub const ALL: [Self; 3] = [Self::Game, Self::MenuWord, Self::Menu];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::MenuWord => "menu_word",
            Self::Menu => "menu",
        }
    }
}

pub fn settings_json(settings: &Settings) -> String {
    SettingKind::ALL
        .into_iter()
        .fold(JsonObject::new(), |json, kind| {
            json.string(kind.id(), &settings.value_id(kind).to_string())
        })
        .finish()
}

pub fn setting_changed_json(change: SettingChange) -> String {
    JsonObject::new()
        .string("event", "setting_changed")
        .string("setting", change.kind().id())
        .string("value", &change.value_id().to_string())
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
