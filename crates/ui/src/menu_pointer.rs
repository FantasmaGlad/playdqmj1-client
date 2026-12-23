use playdqmj1_engine::{Key, SettingChange, SettingKind, Settings};

use crate::menu::{EscMenu, MenuRow, MenuView, ROWS, keeps_console_size};
use crate::menu_layout::{COST_LINES, MenuLayout, STEPS};
use crate::painter::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuTarget {
    Scroll { down: bool },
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

impl EscMenu {
    pub fn first_row(&self, layout: &MenuLayout) -> usize {
        let (selected, last) = (self.index(), ROWS.len() - layout.rows);
        let holds = |first: &usize| (*first..*first + layout.rows).contains(&selected);
        let held = self.first_row.map(|first| first.min(last)).filter(holds);
        held.unwrap_or_else(|| (selected + 2).saturating_sub(layout.rows).min(last))
    }

    pub fn choices(&self, settings: Settings) -> &'static [SettingChange] {
        let MenuRow::Setting(kind) = self.selected() else {
            return &[];
        };
        match kind {
            SettingKind::Display | SettingKind::Quality | SettingKind::Vsync => kind.changes(),
            SettingKind::Resolution if keeps_console_size(settings) => &[],
            SettingKind::Resolution => {
                let first = self.first_choice(kind, settings);
                &kind.changes()[first..first + COST_LINES]
            }
            SettingKind::Format | SettingKind::Limit | SettingKind::Volume => &[],
        }
    }

    fn first_choice(&self, kind: SettingKind, settings: Settings) -> usize {
        let listed = kind.changes();
        let is_chosen = |change: &SettingChange| settings.with(*change) == settings;
        let chosen = listed.iter().position(is_chosen).unwrap_or(0);
        let holds = |first: &usize| (*first..*first + COST_LINES).contains(&chosen);
        let near = chosen.saturating_sub(1).min(listed.len() - COST_LINES);
        self.first_choice.filter(holds).unwrap_or(near)
    }

    pub fn hold(&mut self, settings: Settings, layout: &MenuLayout) {
        self.first_row = Some(self.first_row(layout));
        if self.selected() == MenuRow::Setting(SettingKind::Resolution) {
            self.first_choice = Some(self.first_choice(SettingKind::Resolution, settings));
        }
    }

    pub fn scroll(&mut self, down: bool, layout: &MenuLayout) {
        let (first, page) = (self.first_row(layout), layout.rows - 1);
        let first = if down {
            (first + page).min(ROWS.len() - layout.rows)
        } else {
            first.saturating_sub(page)
        };
        self.first_row = Some(first);
        self.select(self.index().clamp(first, first + page));
    }

    pub fn zones(&self, view: MenuView<'_>, layout: &MenuLayout) -> Vec<Zone> {
        let first = self.first_row(layout);
        let mut zones = Vec::new();
        for (rect, down) in layout.scrolls().into_iter().flatten().zip([false, true]) {
            zones.push((MenuTarget::Scroll { down }, rect));
        }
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
            let options = self.choices(view.settings).iter().enumerate();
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
