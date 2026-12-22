use core::fmt;

use playdqmj1_engine::{Key, Resolution, SettingChange, SettingKind, Settings, ValueId};

use crate::menu::{MenuRow, MenuView};
use crate::text_flow::first_line;

const NONE: &str = "n/a (no rom)";

#[derive(Debug, Clone, Copy)]
pub enum RowValue<'a> {
    Setting(ValueId),
    Tail(&'static str, &'a str),
}

impl fmt::Display for RowValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setting(value) => value.fmt(f),
            Self::Tail(gap, tail) => write!(f, "{gap}{tail}"),
        }
    }
}

pub fn row_text(row: MenuRow, view: MenuView<'_>, columns: usize) -> (&'static str, RowValue<'_>) {
    match row {
        MenuRow::Setting(SettingKind::Resolution)
            if view.settings.resolution == Resolution::Auto
                && let Ok(scale) = view.resolution.scale =>
        {
            let label = SettingKind::Resolution.label();
            (label, RowValue::Tail("Auto ", scale.label()))
        }
        MenuRow::Setting(kind) => {
            let value = clipped(view.settings.value_label(kind), columns);
            (kind.label(), RowValue::Setting(value))
        }
        MenuRow::Rom => ("ROM", clipped_tail(view.rom.unwrap_or(NONE), columns)),
        MenuRow::Model => ("Model", clipped_tail(view.model.unwrap_or(NONE), columns)),
        MenuRow::Music => ("Music", clipped_tail(view.music.unwrap_or(NONE), columns)),
    }
}

pub fn clipped(value: ValueId, columns: usize) -> ValueId {
    match value {
        ValueId::Name(name) => ValueId::Name(first_line(name, columns)),
        ValueId::Ratio(_) | ValueId::Rate(_) => value,
    }
}

pub fn reshape(key: Key, settings: Settings) -> Option<SettingChange> {
    let (width, height) = match key {
        Key::Left => (-1, 0),
        Key::Right => (1, 0),
        Key::Up => (0, 1),
        Key::Down => (0, -1),
        _ => return None,
    };
    settings.reshaped(width, height)
}

pub fn adjust(key: Key, settings: Settings) -> Option<SettingChange> {
    let change = match key {
        Key::Left => -1,
        Key::Right => 1,
        Key::Up => 10,
        Key::Down => -10,
        _ => return None,
    };
    settings.limit.stepped(change).map(SettingChange::Limit)
}

fn clipped_tail(text: &str, columns: usize) -> RowValue<'_> {
    const GAP: &str = "..";
    let count = text.chars().count();
    if count <= columns {
        return RowValue::Tail("", text);
    }
    let skipped = count - columns.saturating_sub(GAP.len());
    let start = text
        .char_indices()
        .nth(skipped)
        .map_or(text.len(), |(index, _)| index);
    RowValue::Tail(GAP, &text[start..])
}
