use playdqmj1_engine::{Key, SettingChange, SettingKind, Settings};

use crate::menu::{EscMenu, MenuRow, MenuView, ROWS};
use crate::menu_layout::{COST_LINES, MenuLayout, STEPS};
use crate::painter::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuTarget {
    Row(usize),
    Press(usize, Key),
    Choice(SettingChange),
    Step(Key),
    Close,
}

pub type Zone = (MenuTarget, Rect);

const FORMAT_STEPS: [(Key, &str); STEPS] = [
    (Key::Left, "x-1"),
    (Key::Right, "x+1"),
    (Key::Down, "y-1"),
    (Key::Up, "y+1"),
];
const LIMIT_STEPS: [(Key, &str); STEPS] = [
    (Key::Down, "-10"),
    (Key::Left, "-1"),
    (Key::Right, "+1"),
    (Key::Up, "+10"),
];

pub fn steps(row: MenuRow) -> Option<[(Key, &'static str); STEPS]> {
    match row {
        MenuRow::Setting(SettingKind::Format) => Some(FORMAT_STEPS),
        MenuRow::Setting(SettingKind::Limit) => Some(LIMIT_STEPS),
        _ => None,
    }
}

pub fn choices(row: MenuRow, settings: Settings) -> &'static [SettingChange] {
    let MenuRow::Setting(kind) = row else {
        return &[];
    };
    let listed = kind.changes();
    match kind {
        SettingKind::Display | SettingKind::Quality | SettingKind::Vsync => listed,
        SettingKind::Resolution => {
            let is_chosen = |change: &SettingChange| settings.with(*change) == settings;
            let chosen = listed.iter().position(is_chosen).unwrap_or(0);
            let first = chosen.saturating_sub(1).min(listed.len() - COST_LINES);
            &listed[first..first + COST_LINES]
        }
        SettingKind::Format | SettingKind::Limit | SettingKind::Volume => &[],
    }
}

impl EscMenu {
    pub fn zones(&self, view: MenuView<'_>, layout: &MenuLayout) -> Vec<Zone> {
        let first = layout.first_row(self.index());
        let mut zones = Vec::new();
        for (index, row) in ROWS.into_iter().enumerate().skip(first).take(layout.rows) {
            let [label, previous, next] = layout.row_parts(index - first);
            zones.push((MenuTarget::Row(index), label));
            if row == MenuRow::Rom {
                let value = Rect {
                    width: previous.width + next.width,
                    ..previous
                };
                zones.push((MenuTarget::Press(index, Key::Enter), value));
                continue;
            }
            zones.extend([
                (MenuTarget::Press(index, Key::Left), previous),
                (MenuTarget::Press(index, Key::Right), next),
            ]);
        }
        if layout.picks_options() {
            let options = choices(self.selected(), view.settings).iter().enumerate();
            let open = options.filter(|(_, change)| view.gap(**change).is_none());
            zones.extend(open.map(|(index, change)| {
                let line = layout.cost_line() + 1 + index;
                (MenuTarget::Choice(*change), layout.line(line))
            }));
        }
        if let Some(steps) = steps(self.selected()) {
            let keys = steps.map(|(key, _)| MenuTarget::Step(key));
            zones.extend(keys.into_iter().zip(layout.steps()));
        }
        zones.push((MenuTarget::Close, layout.closing()));
        zones
    }

    pub fn aimed(&self, view: MenuView<'_>, layout: &MenuLayout) -> Option<Zone> {
        let pointer = self.pointer?;
        if !layout.grid.panel.contains(pointer) {
            return Some((MenuTarget::Close, Rect::default()));
        }
        let mut zones = self.zones(view, layout).into_iter();
        zones.find(|(_, rect)| rect.contains(pointer))
    }
}
